//! Komutların ve tıklamaların yaptığı işler.

use super::editor_view::{self, Scroll};
use super::overlay::{Ask, Item, Kind, Overlay, Picker};
use super::viewer::{Source, Viewer};
use super::*;
use crate::document::{SaveError, io_text};
use crate::lsp::{Ask as Req2, Event, Pos};
use crate::markdown::{self, Target};
use crate::text::{Caret, Indent, Motion, indent, words};
use crate::{f, s};
use std::sync::atomic::Ordering;

/// Metin alanlarında (editör ve giriş kutuları) ortak düzenleme komutları.
pub fn edit_command(b: &mut Buffer, c: Command, page: usize, pair: bool, single: bool) -> bool {
    use Command as C;
    let mv = |b: &mut Buffer, m, e| {
        b.move_carets(m, e);
        true
    };
    match c {
        C::Left => mv(b, Motion::Left, false),
        C::Right => mv(b, Motion::Right, false),
        C::WordLeft => mv(b, Motion::WordLeft, false),
        C::WordRight => mv(b, Motion::WordRight, false),
        C::LineStart => mv(b, Motion::LineStart, false),
        C::LineEnd => mv(b, Motion::LineEnd, false),
        C::DocStart => mv(b, Motion::DocStart, false),
        C::DocEnd => mv(b, Motion::DocEnd, false),
        C::SelLeft => mv(b, Motion::Left, true),
        C::SelRight => mv(b, Motion::Right, true),
        C::SelWordLeft => mv(b, Motion::WordLeft, true),
        C::SelWordRight => mv(b, Motion::WordRight, true),
        C::SelLineStart => mv(b, Motion::LineStart, true),
        C::SelLineEnd => mv(b, Motion::LineEnd, true),
        C::SelDocStart => mv(b, Motion::DocStart, true),
        C::SelDocEnd => mv(b, Motion::DocEnd, true),
        C::SelectAll => {
            b.select_all();
            true
        }
        C::Undo => {
            b.undo();
            true
        }
        C::Redo => {
            b.redo();
            true
        }
        C::Backspace => {
            if pair {
                b.backspace_pair()
            } else {
                b.backspace()
            }
            true
        }
        C::Delete => {
            b.delete();
            true
        }
        C::DeleteWordLeft => {
            b.delete_word_left();
            true
        }
        C::DeleteWordRight => {
            b.delete_word_right();
            true
        }
        _ if single => false,
        C::Up => mv(b, Motion::Up, false),
        C::Down => mv(b, Motion::Down, false),
        C::PageUp => mv(b, Motion::PageUp(page), false),
        C::PageDown => mv(b, Motion::PageDown(page), false),
        C::SelUp => mv(b, Motion::Up, true),
        C::SelDown => mv(b, Motion::Down, true),
        C::SelPageUp => mv(b, Motion::PageUp(page), true),
        C::SelPageDown => mv(b, Motion::PageDown(page), true),
        C::Newline => {
            b.newline();
            true
        }
        C::Indent => {
            b.indent();
            true
        }
        C::Dedent => {
            b.dedent();
            true
        }
        C::DuplicateLine => {
            b.duplicate_lines();
            true
        }
        C::MoveLineUp => {
            b.move_lines(false);
            true
        }
        C::MoveLineDown => {
            b.move_lines(true);
            true
        }
        C::CaretNextMatch => {
            b.add_next_match();
            true
        }
        C::CaretUp => {
            b.add_caret_vertical(false);
            true
        }
        C::CaretDown => {
            b.add_caret_vertical(true);
            true
        }
        _ => false,
    }
}

/// Uzantının satır yorumu işareti.
fn comment_token(ext: &str) -> &'static str {
    match ext {
        "py" | "sh" | "bash" | "fish" | "zsh" | "rb" | "toml" | "yaml" | "yml" | "gd" | "r"
        | "nix" | "pl" | "ex" | "exs" | "jl" | "conf" | "cmake" | "makefile" | "dockerfile"
        | "gitignore" | "env" | "tf" | "graphql" => "#",
        "lua" | "sql" | "hs" | "elm" | "ada" => "--",
        "clj" | "lisp" | "el" | "asm" | "s" | "ini" => ";",
        "wat" => ";;",
        "tex" | "erl" | "m" => "%",
        "vim" => "\"",
        _ => "//",
    }
}

impl App {
    /// Sayfa tuşlarının atladığı satır sayısı.
    pub fn page(&self) -> usize {
        (self.panes[self.pane].geom.text.height as usize).saturating_sub(2).max(1)
    }

    /// Komutu çalıştırır; düzenleme komutları editöre gider.
    pub fn run(&mut self, c: Command) {
        use Command as C;
        if self.hex_command(c) {
            return;
        }
        match c {
            C::OpenHex => {
                let image = match self.tab() {
                    Some(Tab::Image(p, _)) => Some(p.clone()),
                    _ => None,
                };
                if let Some(p) = self.current_path().or(image).filter(|p| p.is_file()) {
                    self.open_hex(p);
                }
            }
            C::Save => {
                if let Some(id) = self.current() {
                    self.save(id, false);
                }
            }
            C::SaveAs => {
                if let Some(id) = self.current() {
                    self.ask_save_as(id, false);
                }
            }
            C::SaveAll => {
                let ids: Vec<u64> = self
                    .docs
                    .iter()
                    .filter(|d| d.d.is_dirty() && d.d.path.is_some())
                    .map(|d| d.d.id)
                    .collect();
                let n = ids.iter().filter(|i| self.save(**i, false)).count();
                self.say(Level::Good, f!("{n} dosya kaydedildi", "{n} files saved"; n));
            }
            C::Open => self.prompt(
                s!("Dosya aç", "Open file"),
                "",
                Ask::OpenPath,
                s!(
                    "Proje köküne göre veya tam yol. Dosya yoksa oluşturulur.",
                    "Relative to the project or a full path. Created if missing."
                ),
            ),
            C::FindFile => self.open_finder(""),
            C::Palette => self.open_finder(">"),
            C::NewTab => self.new_tab(),
            C::CloseTab => {
                let p = &self.panes[self.pane];
                if p.tabs.is_empty() {
                    self.ask_quit()
                } else {
                    self.close_tab(self.pane, p.active)
                }
            }
            C::Quit => self.ask_quit(),
            C::Help => self.help(),
            C::Run => self.run_button(),
            C::RunPick => self.run_choose_again(),
            C::Manage => self.manage_menu(),
            C::AddTheme => self.prompt(
                s!("Yeni temanın adı", "Name of the new theme"),
                "",
                Ask::ThemeName,
                s!(
                    "Açık temanın kopyası oluşturulup düzenlemeye açılır",
                    "A copy of the current theme is created and opened for editing"
                ),
            ),
            C::AddLanguage => self.prompt(
                s!("Dilin veya aracın adı", "Name of the language or tool"),
                "",
                Ask::PackName,
                s!(
                    "Örnek bir paket dosyası oluşturulup açılır",
                    "An example pack file is created and opened"
                ),
            ),
            C::OpenConfig => {
                let p = crate::config::config_path();
                if !p.exists()
                    && let Err(e) = crate::config::write_atomic(
                        &p,
                        (if crate::lang::en() {
                            crate::config::TEMPLATE_EN
                        } else {
                            crate::config::TEMPLATE
                        })
                        .as_bytes(),
                    )
                {
                    return self.say(
                        Level::Bad,
                        f!(
                            "Ayar dosyası oluşturulamadı: {}",
                            "Could not create the settings file: {}",
                            io_text(&e)
                        ),
                    );
                }
                self.open(&p, None);
            }
            C::ToggleTheme => self.theme_menu(),
            C::Language => self.language_menu(),
            C::Minimap => {
                self.minimap = !self.minimap;
                let on = self.minimap;
                self.state.update(|s| s.minimap = Some(on));
            }
            C::Menu => self.open_menu(0),
            C::AddWorkspace => {
                let dir = if self.empty {
                    crate::config::home()
                } else {
                    self.root.parent().unwrap_or(&self.root).to_path_buf()
                };
                self.browse(&dir, true);
            }
            C::CloseWorkspace => self.ask_close(),
            C::OpenSession => self.session_menu(),
            C::SaveSession if self.empty => {
                self.say(Level::Info, s!("Önce bir çalışma alanı aç", "Open a workspace first"))
            }
            C::SaveSession => {
                let name = self.session.clone().unwrap_or_else(|| shell::name(&self.root));
                self.prompt(
                    s!("Oturumun adı", "Session name"),
                    &name,
                    Ask::SessionName,
                    s!(
                        "Açık çalışma alanları ve sekmeler bu adla saklanır",
                        "Open workspaces and tabs are kept under this name"
                    ),
                )
            }
            C::NextWorkspace => self.request = Some(SpaceReq::Next),
            C::OpenExternal => {
                let image =
                    if let Some(Tab::Image(p, _)) = self.tab() { Some(p.clone()) } else { None };
                if let Some(p) = image.or_else(|| self.current_path()) {
                    self.open_external(&p);
                }
            }
            C::Copy => {
                let s = self.field().map(|b| b.selected_text());
                match s {
                    Some(Some(s)) => self.copy(&s),
                    Some(None) => {}
                    None => {
                        if let Some(d) = self.current_doc() {
                            let b = &d.d.buffer;
                            // Seçim yoksa satır kopyalanır.
                            let s = b
                                .selected_text()
                                .unwrap_or_else(|| b.line(b.line_col(b.primary().head).0) + "\n");
                            self.copy(&s);
                        }
                    }
                }
            }
            C::Cut => {
                if let Some(b) = self.field() {
                    if let Some(s) = b.selected_text() {
                        b.delete();
                        self.copy(&s);
                    }
                } else if let Some(d) = self.editable() {
                    let s = match d.d.buffer.selected_text() {
                        Some(s) => {
                            d.d.buffer.delete();
                            s
                        }
                        None => d.d.buffer.cut_lines(),
                    };
                    self.copy(&s);
                    self.edited();
                }
            }
            C::CutLine => {
                if let Some(d) = self.editable() {
                    let s = d.d.buffer.cut_lines();
                    self.copy(&s);
                    self.edited();
                }
            }
            C::Paste => {
                let s = self.clip.get();
                self.paste(&s);
            }
            C::ToggleComment => {
                let ext =
                    self.current_path().map(|p| crate::document::ext_of(&p)).unwrap_or_default();
                let own = self.pack_for(&ext).and_then(|p| p.comment.clone());
                // Assembly'de yorum işareti işlemciye bağlıdır.
                let arch = self.asm_seen().first().map(|a| a.comment.clone());
                let own = own.or(arch);
                let token = own.unwrap_or_else(|| comment_token(&ext).into());
                if let Some(d) = self.editable() {
                    d.d.buffer.toggle_comment(&token);
                    self.edited();
                }
            }
            C::Restructure => self.restructure(),
            C::IndentSettings => self.indent_menu(),
            C::Escape => self.escape(),
            C::Find => self.open_find(false),
            C::Replace => self.open_find(true),
            C::FindNext => self.find_step(true),
            C::FindPrev => self.find_step(false),
            C::ProjectSearch => {
                if let Some(s) = self
                    .current_doc()
                    .and_then(|d| d.d.buffer.selected_text())
                    .filter(|s| !s.contains('\n'))
                {
                    self.search.query = Buffer::from_text(&s);
                    self.start_search();
                }
                self.show_panel(Panel::Search);
                self.search_focus = true;
                self.search.field = 0;
                self.search.query.select_all();
            }
            C::GotoLine => self.prompt(
                s!("Satıra git", "Go to line"),
                "",
                Ask::Line,
                s!("Satır veya satır:sütun", "Line or line:column"),
            ),
            C::FullMenu => {
                let on = !self.full_menu();
                self.state.update(|s| s.full_menu = Some(on));
            }
            C::VimMode => {
                let on = !self.vim_on();
                self.state.update(|s| s.vim = Some(on));
                self.vim = Default::default();
            }
            C::NextPane => {
                self.pane = (self.pane + 1) % self.panes.len();
                self.focus = Focus::Editor;
                self.sync_find();
            }
            C::Split => self.toggle_split(),
            C::PrevTab | C::NextTab => {
                if self.focus == Focus::Terminal && self.terms.len() > 1 {
                    let n = self.terms.len();
                    self.term = (self.term + if c == C::NextTab { 1 } else { n - 1 }) % n;
                    return;
                }
                let p = &mut self.panes[self.pane];
                let n = p.tabs.len();
                if n > 0 {
                    p.active = (p.active + if c == C::NextTab { 1 } else { n - 1 }) % n;
                    p.follow = true;
                    self.focus = Focus::Editor;
                    self.completion = None;
                    self.sync_find();
                }
            }
            C::TabLeft | C::TabRight => {
                let (k, i) = (self.pane, self.panes[self.pane].active);
                let to = if c == C::TabLeft { i.checked_sub(1) } else { Some(i + 2) };
                if let Some(to) = to {
                    self.move_tab((k, i), (k, to));
                }
            }
            C::TabAcross => {
                let (k, i) = (self.pane, self.panes[self.pane].active);
                if self.panes.len() > 1 {
                    let to = 1 - k;
                    self.move_tab((k, i), (to, self.panes[to].tabs.len()));
                } else if self.panes[k].tabs.len() > 1 {
                    self.panes.push(Pane::default());
                    self.move_tab((k, i), (1, 0));
                }
            }
            C::Sidebar => {
                let on = !self.side();
                self.set_side(on);
                self.focus = if on { Focus::Sidebar } else { Focus::Editor };
            }
            C::FocusNext => {
                self.focus = match self.focus {
                    Focus::Editor if self.side() => Focus::Sidebar,
                    Focus::Editor | Focus::Sidebar if self.term_open => Focus::Terminal,
                    _ => Focus::Editor,
                }
            }
            C::ToggleWrap => {
                if let Some(d) = self.current_doc() {
                    d.d.wrap = !d.d.wrap;
                    let on = d.d.wrap;
                    self.panes[self.pane].follow = true;
                    self.say(
                        Level::Info,
                        if on {
                            s!("Satır kaydırma açık", "Line wrap on")
                        } else {
                            s!("Satır kaydırma kapalı", "Line wrap off")
                        },
                    );
                }
            }
            C::ToggleHidden => {
                let on = !self.tree.show_hidden;
                self.tree.show_hidden = on;
                self.state.update(|s| s.show_hidden = on);
                self.tree.refresh();
            }
            C::CollapseAll => {
                self.tree.collapse();
                let l = self.lists.entry(Panel::Files).or_default();
                (l.sel, l.scroll) = (0, 0);
            }
            C::ShowFiles => self.show_panel(Panel::Files),
            C::ShowSearch => self.run(C::ProjectSearch),
            C::ShowGit => self.show_panel(Panel::Git),
            C::ShowGraph => self.show_panel(Panel::Graph),
            C::ShowChanges => self.show_panel(Panel::Changes),
            C::ShowOutline => self.show_panel(Panel::Outline),
            C::ShowProblems => self.show_panel(Panel::Problems),
            C::PythonEnv => self.python_menu(),
            C::Debug => self.debug_button(),
            C::Breakpoint => self.breakpoint_here(),
            C::DebugContinue => self.debug_continue(),
            C::DebugStop => self.debug_stop(),
            C::MachineCode => self.code_open(),
            C::AsmArch => self.asm_menu(),
            C::Server => self.server_menu(),
            C::Tools => self.tools_menu(),
            C::Notes => self.notes_open(),
            C::AllNotes => self.notes_list(),
            C::SerialMonitor => self.serial_menu(),
            C::StepOver => self.debug_step("next"),
            C::StepIn => self.debug_step("stepIn"),
            C::StepOut => self.debug_step("stepOut"),
            C::ShowDebug => self.show_panel(Panel::Debug),
            C::Terminal => {
                if self.term_open && (self.focus == Focus::Terminal || self.terms.is_empty()) {
                    self.term_open = false;
                    self.focus = Focus::Editor;
                } else {
                    self.open_terminal();
                }
            }
            C::NewTerminal => self.new_terminal(None),
            C::CloseTerminal => self.act(Act::TermClose(self.term)),
            C::Preview => self.toggle_preview(),
            C::ToggleTask => {
                if let Some(d) = self.editable() {
                    let line = d.d.buffer.line_col(d.d.buffer.primary().head).0;
                    self.toggle_task(line);
                }
            }
            C::AlignTable => self.align_table(),
            C::GotoDefinition => self.goto_definition(),
            C::GoBack => {
                if let Some((p, pos)) = self.back.pop()
                    && self.open(&p, None)
                    && let Some(d) = self.current_doc()
                {
                    d.d.buffer.set_caret(pos, false);
                }
            }
            C::References => {
                if !self.lsp_ask(Req2::References, serde_json::Value::Null)
                    && let Some(w) = self.word()
                {
                    self.search_for(&w);
                }
            }
            C::Rename => match self.word() {
                Some(w) if self.lsp_has(Req2::Rename) => self.prompt(
                    s!("Yeniden adlandır", "Rename"),
                    &w,
                    Ask::RenameSymbol,
                    s!("Projedeki bütün kullanımlar değişir", "Changes every use in the project"),
                ),
                Some(_) => self.say(
                    Level::Info,
                    s!(
                        "Yeniden adlandırma için bu dilin sunucusu çalışmalı",
                        "Rename needs a running language server"
                    ),
                ),
                None => {}
            },
            C::Hover => {
                if !self.debug_hover() && !self.lsp_ask(Req2::Hover, serde_json::Value::Null) {
                    self.say(
                        Level::Info,
                        s!(
                            "Açıklama için bu dilin sunucusu çalışmalı",
                            "Hover info needs a running language server"
                        ),
                    );
                }
            }
            C::Complete => self.complete(true),
            C::NextProblem => {
                if let Some(d) = self.current_doc() {
                    let l = d.d.buffer.line_col(d.d.buffer.primary().head).0;
                    let mut v: Vec<_> =
                        d.diags.iter().map(|x| (x.start, x.message.clone())).collect();
                    v.sort();
                    if let Some((p, m)) = v.iter().find(|x| x.0.line > l).or(v.first()).cloned() {
                        let c = lsp::from_utf16(&d.d.buffer.line(p.line), p.utf16);
                        let at = d.d.buffer.pos_at(p.line, c);
                        d.d.buffer.set_caret(at, false);
                        self.panes[self.pane].follow = true;
                        self.say(Level::Bad, m);
                    } else {
                        self.say(
                            Level::Good,
                            s!("Bu dosyada sorun yok", "No problems in this file"),
                        );
                    }
                }
            }
            C::CopyContext | C::SendContext => {
                let f = self.graph_file();
                match f {
                    Some(f) => self.context(&f, c == C::SendContext),
                    None => self.say(
                        Level::Info,
                        s!("Önce projeden bir dosya aç", "Open a file from the project first"),
                    ),
                }
            }
            C::Commit => {
                self.show_panel(Panel::Git);
                self.commit_focus = true;
            }
            C::SwitchBranch => self.branch_menu(),
            C::GitPull => self.remote("pull"),
            C::GitPush => self.remote("push"),
            C::GitFetch => self.remote("fetch"),
            C::DiffFile => {
                if let (Some(p), Some(g)) = (self.current_path(), &self.git) {
                    let r = project::rel(&g.top, &p);
                    self.act(Act::GitDiff(r, false));
                }
            }
            C::NextChange | C::PrevChange => {
                if let Some(d) = self.current_doc() {
                    let l = d.d.buffer.line_col(d.d.buffer.primary().head).0;
                    // Git farkları ve AI işaretleri birlikte gezilir.
                    let mut v: Vec<usize> = d
                        .hunks
                        .iter()
                        .map(|h| h.new.start)
                        .chain(d.d.marks.iter().map(|m| m.start))
                        .collect();
                    v.sort();
                    v.dedup();
                    let t = if c == C::NextChange {
                        v.iter().find(|x| **x > l).or(v.first())
                    } else {
                        v.iter().rev().find(|x| **x < l).or(v.last())
                    };
                    if let Some(&t) = t {
                        let p = d.d.buffer.pos_at(t, 0);
                        d.d.buffer.set_caret(p, false);
                        self.panes[self.pane].follow = true;
                    }
                }
            }
            c => self.edit(c),
        }
    }

    /// Editöre giden düzenleme ve imleç komutları.
    fn edit(&mut self, c: Command) {
        use Command as C;
        let page = self.page();
        let pair = self.cfg.auto_pair;
        let width = self.panes[self.pane].geom.text.width as usize;
        if self.view_command(c) {
            return;
        }
        let moves =
            matches!(c.title_en().0, "Cursor" | "Select" | "Multi-cursor") || c == C::SelectAll;
        let Some(d) = (if moves { self.current_doc() } else { self.editable() }) else { return };
        let md = matches!(d.d.ext().as_str(), "md" | "markdown");
        let vertical = match c {
            C::Up => Some((false, false)),
            C::Down => Some((true, false)),
            C::SelUp => Some((false, true)),
            C::SelDown => Some((true, true)),
            _ => None,
        };
        if let Some((down, extend)) = vertical.filter(|_| d.d.wrap && width > 0) {
            editor_view::visual_move(&mut d.d.buffer, width, down, extend);
        } else if c == C::Newline && md && self.list_newline() {
        } else if let Some(d) = self.current_doc() {
            edit_command(&mut d.d.buffer, c, page, pair, false);
        }
        self.edited();
        if moves {
            self.completion = None;
        } else if matches!(c, C::Backspace | C::Delete) && self.completion.is_some() {
            self.refilter_completion();
        } else {
            self.completion = None;
        }
    }

    /// Metin değişince imleci görünür tutar ve bağlı görünümleri yeniler.
    pub fn edited(&mut self) {
        self.panes[self.pane].follow = true;
        self.after_edit();
        self.sync_find();
    }

    /// Açık belge; salt okunursa kullanıcıya söyler ve `None` döner.
    pub fn editable(&mut self) -> Option<&mut Doc> {
        if self.current_doc()?.d.read_only {
            self.say(Level::Bad, s!("Dosya salt okunur açık", "This file is open read-only"));
            return None;
        }
        self.current_doc()
    }

    /// Markdown listesinde Enter: yeni madde açar ya da boş maddeyi bitirir.
    fn list_newline(&mut self) -> bool {
        let Some(d) = self.current_doc() else { return false };
        let b = &mut d.d.buffer;
        if b.carets().len() > 1 || b.has_selection() {
            return false;
        }
        let (l, col) = b.line_col(b.primary().head);
        match markdown::continue_list(&b.line(l), col) {
            Some(markdown::Continue::Prefix(p)) => {
                b.insert(&format!("\n{p}"));
                true
            }
            Some(markdown::Continue::Clear(n)) => {
                let s = b.pos_at(l, 0);
                b.replace_range(s..s + n, "");
                true
            }
            None => false,
        }
    }

    /// Yazılan karakteri ekler; gerekirse parantezi kapatır.
    pub fn type_char(&mut self, ch: char) {
        let pair = self.cfg.auto_pair;
        let Some(d) = self.editable() else { return };
        let md = matches!(d.d.ext().as_str(), "md" | "markdown" | "txt" | "");
        // Düz yazıda kesme işareti ve tırnak çiftlenmez.
        d.d.buffer.type_char(ch, pair && !(md && matches!(ch, '\'' | '"')));
        self.edited();
        self.after_type(ch);
    }

    /// Yazdıktan sonra tamamlama listesini açar, süzer ya da kapatır.
    fn after_type(&mut self, ch: char) {
        if self.completion.is_some() {
            if words::is_word(ch) || ch == '/' || ch == ' ' && self.in_wiki().is_some() {
                self.refilter_completion();
            } else {
                self.completion = None;
            }
            if self.completion.is_some() {
                return;
            }
        }
        if ch == '[' && self.in_wiki().is_some() {
            return self.complete(false);
        }
        let Some(c) = self.client() else { return };
        if !c.ready {
            return;
        }
        if c.triggers().contains(ch) {
            return self.complete(false);
        }
        if words::is_word(ch)
            && let Some(d) = self.current_doc()
        {
            let h = d.d.buffer.primary().head;
            let (a, _) = words::word_at(d.d.buffer.rope(), h);
            if h - a == 2 {
                self.complete(false);
            }
        }
    }

    // ---- giriş kutuları ----

    /// Klavyenin gittiği tek satırlık alan.
    pub fn field(&mut self) -> Option<&mut Buffer> {
        match &mut self.overlay {
            Some(Overlay::Pick(p)) => return Some(&mut p.query),
            Some(Overlay::Prompt(p)) => return Some(&mut p.input),
            Some(Overlay::Confirm(_) | Overlay::Note(_)) => return None,
            None => {}
        }
        match self.focus {
            Focus::Editor => self
                .find
                .as_mut()
                .filter(|f| f.focus)
                .map(|f| if f.field == 0 { &mut f.query } else { &mut f.replace }),
            Focus::Sidebar if self.panel == Panel::Search && self.search_focus => {
                Some(if self.search.field == 0 {
                    &mut self.search.query
                } else {
                    &mut self.search.replace
                })
            }
            Focus::Sidebar if self.panel == Panel::Git && self.commit_focus => {
                Some(&mut self.commit)
            }
            _ => None,
        }
    }

    /// Giriş alanındaki metin değişince sonuçları yeniler.
    pub fn field_changed(&mut self) {
        if self.overlay.is_some() {
            return self.refilter();
        }
        match self.focus {
            Focus::Editor => {
                if let Some(f) = &mut self.find {
                    f.at = (0, 0);
                }
                self.sync_find();
                self.jump_to_hit();
            }
            Focus::Sidebar if self.panel == Panel::Search && self.search.field == 0 => {
                self.start_search()
            }
            _ => {}
        }
    }

    /// Panodaki metni odaktaki alana yapıştırır.
    pub fn paste(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let multi = self.focus == Focus::Sidebar && self.commit_focus && self.overlay.is_none();
        if let Some(b) = self.field() {
            let s = if multi {
                s.replace('\r', "")
            } else {
                s.lines().next().unwrap_or("").to_string()
            };
            b.insert(&s);
            return self.field_changed();
        }
        if self.overlay.is_some() {
            return;
        }
        if self.focus == Focus::Terminal
            && let Some(t) = self.terms.get_mut(self.term)
        {
            if s.trim_end().contains('\n') && !t.accepts_multiline() {
                let n = s.lines().count();
                self.confirm(
                    f!("Terminaldeki program toplu yapıştırmayı desteklemiyor.\n{n} satır tek tek çalıştırılacak.", "The program in the terminal does not support bracketed paste.\n{n} lines will run one by one."; n),
                    vec![(s!("Vazgeç", "Cancel"), Act::None), (s!("Yapıştır", "Paste"), Act::PasteTerm(s.into()))],
                );
            } else {
                t.paste(s);
            }
            return;
        }
        if self.focus == Focus::Editor
            && let Some(d) = self.editable()
        {
            d.d.buffer.paste(s);
            self.edited();
        }
    }

    /// Esc: en üstteki açık şeyi kapatır, yoksa seçimi kaldırır.
    fn escape(&mut self) {
        if self.completion.take().is_some()
            || self.hover.take().is_some()
            || self.overlay.take().is_some()
        {
            return;
        }
        if self.focus == Focus::Sidebar {
            if self.search_focus || self.commit_focus {
                (self.search_focus, self.commit_focus) = (false, false);
            } else {
                self.focus = Focus::Editor;
            }
            return;
        }
        if self.find.take().is_some() {
            return;
        }
        if let Some(d) = self.current_doc() {
            d.d.buffer.single_caret();
        }
    }

    // ---- kaydetme ve kapatma ----

    /// Belgeyi kaydeder; yolu yoksa ya da diskte değiştiyse sorar.
    pub fn save(&mut self, id: u64, force: bool) -> bool {
        let auto = self.cfg.format_on_save;
        let Some(d) = self.doc_mut(id) else { return false };
        if auto {
            let ext = d.d.ext();
            if indent::brace_language(&ext) {
                let keep = d.d.buffer.carets().to_vec();
                d.d.buffer.single_caret();
                let (l, c) = d.d.buffer.line_col(d.d.buffer.primary().head);
                if d.d.buffer.restructure(true) {
                    let p = d.d.buffer.pos_at(l, c);
                    d.d.buffer.set_caret(p, false);
                } else {
                    d.d.buffer.set_carets(keep);
                }
            }
        }
        let r = d.d.save(force);
        let text = d.d.buffer.text();
        let (name, path) = (d.d.name(), d.d.path.clone());
        match r {
            Ok(()) => {
                d.d.marks.clear();
                if let Some(p) = path {
                    self.mark_own(&p);
                    self.breakpoints_saved(&p);
                    for c in self.lsp.values_mut() {
                        c.saved(&p, &text);
                    }
                    if App::is_config(&p) {
                        self.reload_config();
                    } else {
                        self.say(Level::Good, f!("{name} kaydedildi", "{name} saved"; name));
                    }
                }
                self.after_edit();
                self.refresh_git();
                return true;
            }
            Err(SaveError::NoPath) => self.ask_save_as(id, false),
            Err(SaveError::Conflict) => self.say(Level::Bad, f!("{name} bu sırada dışarıdan değişti. Üstteki çubuktan seç.", "{name} changed on disk meanwhile. Choose from the bar above."; name)),
            Err(SaveError::Unmappable(e)) => self.confirm(
                f!("{name} içinde {e} ile yazılamayan karakter var.\nDosya UTF-8 olarak kaydedilsin mi?", "{name} has characters that {e} cannot store.\nSave the file as UTF-8?"; name, e),
                vec![(s!("UTF-8 kaydet", "Save as UTF-8"), Act::SaveUtf8(id)), (s!("Vazgeç", "Cancel"), Act::None)],
            ),
            Err(SaveError::ReadOnly) => self.say(Level::Bad, f!("{name}: kodlama tam çözülemediği için kaydedilmedi. \"Farklı kaydet\" kullanılabilir.", "{name}: not saved because its encoding could not be read exactly. Use \"Save as\" instead."; name)),
            Err(SaveError::Io(e)) => self.say(Level::Bad, f!("{name} kaydedilemedi: {}", "Could not save {name}: {}", io_text(&e); name)),
        }
        false
    }

    /// Kaydedilecek yolu sorar; `close` ise kaydettikten sonra belge kapanır.
    fn ask_save_as(&mut self, id: u64, close: bool) {
        let v =
            self.doc(id).and_then(|d| d.d.path.as_ref()).map(|p| self.rel(p)).unwrap_or_default();
        self.prompt(
            s!("Farklı kaydet", "Save as"),
            &v,
            Ask::SaveAs(id, close),
            s!("Proje köküne göre veya tam yol", "Relative to the project or a full path"),
        );
    }

    /// Sekmeyi kapatır; kaydedilmemiş değişiklik varsa sorar.
    pub fn close_tab(&mut self, pane: usize, i: usize) {
        let Some(t) = self.panes.get(pane).and_then(|p| p.tabs.get(i)) else { return };
        if let Tab::Hex(h) = t
            && h.f.dirty() > 0
        {
            let name = shell::name(&h.f.path);
            (self.pane, self.panes[pane].active) = (pane, i);
            return self.confirm(
                f!("{name} kaydedilmedi.", "{name} is not saved."; name),
                vec![
                    (s!("Kaydet", "Save"), Act::HexClose(true)),
                    (s!("Kaydetmeden kapat", "Close without saving"), Act::HexClose(false)),
                    (s!("Vazgeç", "Cancel"), Act::None),
                ],
            );
        }
        if let Tab::Doc { id, .. } = t {
            let id = *id;
            let others = self
                .panes
                .iter()
                .flat_map(|p| &p.tabs)
                .filter(|t| matches!(t, Tab::Doc { id: i, .. } if *i == id))
                .count()
                > 1;
            if !others {
                let Some(d) = self.doc(id) else { return };
                if d.d.is_dirty() {
                    let name = d.d.name();
                    self.confirm(
                        f!("{name} kaydedilmedi.", "{name} is not saved."; name),
                        vec![
                            (s!("Kaydet", "Save"), Act::SaveThenClose(id)),
                            (
                                s!("Kaydetmeden kapat", "Close without saving"),
                                Act::CloseDocs(vec![id]),
                            ),
                            (s!("Vazgeç", "Cancel"), Act::None),
                        ],
                    );
                    return;
                }
                return self.remove_doc(id);
            }
        }
        let p = &mut self.panes[pane];
        p.tabs.remove(i);
        if p.active > i || p.active >= p.tabs.len() {
            p.active = p.active.saturating_sub(1);
        }
        self.tidy_panes();
    }

    /// Kaydedilmemiş dosya ya da çalışan süreç varsa sorarak çıkar.
    pub fn ask_quit(&mut self) {
        let mut v = self.dirty_names();
        v.extend(self.other_dirty.iter().cloned());
        let runs = usize::from(self.is_running()) + self.other_runs;
        if v.is_empty() && runs == 0 {
            self.quit = true;
            return;
        }
        if v.is_empty() {
            return self.confirm(
                s!(
                    "▶ ile başlatılan program hâlâ çalışıyor. Çıkarsan o da kapanır.",
                    "The program started with ▶ is still running. Quitting closes it too."
                ),
                vec![
                    (s!("Vazgeç", "Cancel"), Act::None),
                    (s!("Kapat ve çık", "Close it and quit"), Act::ForceQuit),
                ],
            );
        }
        self.confirm(
            f!(
                "Kaydedilmemiş {} dosya var:\n{}",
                "{} unsaved files:\n{}",
                v.len(),
                v.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
            ),
            vec![
                (s!("Kaydet ve çık", "Save and quit"), Act::SaveAllQuit),
                (s!("Kaydetmeden çık", "Quit without saving"), Act::ForceQuit),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Paneli açar ve odağı ona verir.
    pub fn show_panel(&mut self, p: Panel) {
        self.panel = p;
        self.space_sel = None;
        self.set_side(true);
        self.focus = Focus::Sidebar;
        (self.search_focus, self.commit_focus) = (false, false);
        if p == Panel::Git {
            self.refresh_git();
        }
    }

    // ---- bölmeler ----

    /// Editörü ikiye böler ya da iki bölmeyi birleştirir.
    fn toggle_split(&mut self) {
        if self.panes.len() > 1 {
            let tail = self.panes.pop().unwrap();
            let first = &mut self.panes[0];
            for t in tail.tabs {
                let dup = matches!(&t, Tab::Doc { id, .. } if first.tabs.iter().any(|x| matches!(x, Tab::Doc { id: i, .. } if i == id)));
                if !dup {
                    first.tabs.push(t);
                }
            }
            self.pane = 0;
            self.tidy_panes();
        } else if let Some(id) = self.current() {
            self.panes.push(Pane {
                tabs: vec![Tab::Doc { id, scroll: Scroll::default() }],
                follow: true,
                ..Default::default()
            });
            self.pane = 1;
        }
    }

    /// Sekmeyi `to` sırasının önüne taşır; kaydırma yeri sekmeyle gider.
    pub fn move_tab(&mut self, from: (usize, usize), to: (usize, usize)) {
        let ((a, i), (b, mut j)) = (from, to);
        if b >= self.panes.len() || self.panes.get(a).is_none_or(|p| i >= p.tabs.len()) {
            return;
        }
        let p = &mut self.panes[a];
        let t = p.tabs.remove(i);
        if a == b {
            j = if j > i { j - 1 } else { j }.min(p.tabs.len());
            p.tabs.insert(j, t);
            p.active = j;
        } else {
            if p.active > i || p.active >= p.tabs.len() {
                p.active = p.active.saturating_sub(1);
            }
            let q = &mut self.panes[b];
            // Dosya orada zaten açıksa ikinci sekme oluşmaz.
            let same = |x: &Tab| matches!((x, &t), (Tab::Doc { id: m, .. }, Tab::Doc { id: n, .. }) if m == n);
            q.active = match q.tabs.iter().position(same) {
                Some(k) => k,
                None => {
                    j = j.min(q.tabs.len());
                    q.tabs.insert(j, t);
                    j
                }
            };
            self.pane = b;
        }
        self.focus = Focus::Editor;
        self.tidy_panes();
        self.sync_find();
    }

    /// Açık dosyanın önizleme sekmesini açar ya da kapatır.
    fn toggle_preview(&mut self) {
        let find = |a: &App| {
            a.panes.iter().enumerate().find_map(|(k, p)| {
                Some((k, p.tabs.iter().position(|t| matches!(t, Tab::Preview { .. }))?))
            })
        };
        if let Some((k, i)) = find(self) {
            let keep = self.pane;
            self.panes[k].tabs.remove(i);
            let p = &mut self.panes[k];
            p.active = p.active.min(p.tabs.len().saturating_sub(1));
            self.tidy_panes();
            self.pane = keep.min(self.panes.len() - 1);
            return;
        }
        let Some(id) = self.current() else { return };
        if self.doc(id).is_none_or(|d| crate::preview::kind(&d.d.ext()).is_none()) {
            return self.say(
                Level::Info,
                s!(
                    "Önizleme Markdown, HTML, CSV, JSON ve görseller içindir",
                    "Preview works for Markdown, HTML, CSV, JSON and images"
                ),
            );
        }
        let tab = Tab::Preview { id, scroll: 0 };
        if self.vertical() && !self.layout.as_ref().is_some_and(|l| l.fits_two()) {
            return self.push_tab(tab);
        }
        let other = 1 - self.pane.min(1);
        if self.panes.len() > 1 {
            let p = &mut self.panes[other];
            p.tabs.push(tab);
            p.active = p.tabs.len() - 1;
        } else {
            self.panes.push(Pane { tabs: vec![tab], ..Default::default() });
        }
    }

    // ---- metin işleri ----

    /// Seçimin, seçim yoksa dosyanın girintisini yeniden kurar.
    fn restructure(&mut self) {
        let Some(d) = self.editable() else { return };
        let ext = d.d.ext();
        let sel = d.d.buffer.has_selection();
        let ind = d.d.buffer.indent;
        if !sel && self.lsp_has(Req2::Format) {
            let o = serde_json::json!({"tabSize": ind.width, "insertSpaces": !ind.tabs});
            self.lsp_ask(Req2::Format, o);
            return;
        }
        let braces = indent::brace_language(&ext);
        let done = self.current_doc().is_some_and(|d| d.d.buffer.restructure(braces));
        self.edited();
        match done {
            true => self.say(Level::Good, s!("Yapı düzeltildi", "Structure fixed")),
            false if braces => self.say(
                Level::Info,
                s!(
                    "Yapı zaten düzgün ya da parantezler dengeli değil; metne dokunulmadı",
                    "Already tidy, or the brackets do not balance; nothing changed"
                ),
            ),
            false => self
                .say(Level::Info, s!("Girintiler zaten eşit", "Indentation is already consistent")),
        }
    }

    /// Girinti türü ve genişliği listesi.
    fn indent_menu(&mut self) {
        let Some(d) = self.current_doc() else { return };
        let cur = d.d.buffer.indent;
        let mut items = Vec::new();
        for conv in [false, true] {
            for (tabs, w) in
                [(false, 2), (false, 3), (false, 4), (false, 8), (true, 2), (true, 4), (true, 8)]
            {
                let i = Indent { tabs, width: w };
                let n = if tabs {
                    f!("Sekme, {w} genişlik", "Tabs, width {w}"; w)
                } else {
                    f!("{w} boşluk", "{w} spaces"; w)
                };
                let label = if conv { f!("Dönüştür: {n}", "Convert: {n}"; n) } else { n };
                items.push(Item::new(
                    label,
                    if i == cur && !conv { s!("şu anki", "current") } else { "" },
                    Act::SetIndent(i, conv),
                ));
            }
        }
        self.overlay = Some(Overlay::Pick(Picker::list(
            s!("Bu dosyanın girintisi", "Indentation of this file"),
            items,
        )));
    }

    /// Satırdaki görev kutusunu işaretler ya da boşaltır.
    pub fn toggle_task(&mut self, line: usize) {
        let Some(id) = self.current() else { return };
        let Some(d) = self.doc_mut(id).filter(|d| !d.d.read_only) else { return };
        let b = &mut d.d.buffer;
        if let Some((c, ch)) = markdown::toggle_task(&b.line(line)) {
            let p = b.pos_at(line, c);
            b.replace_many(vec![(p..p + 1, ch.to_string())]);
            self.after_edit();
        }
    }

    /// İmlecin bulunduğu Markdown tablosunu hizalar.
    fn align_table(&mut self) {
        let Some(d) = self.editable() else { return };
        let b = &mut d.d.buffer;
        let l = b.line_col(b.primary().head).0;
        let is = |i: usize| b.line(i).trim_start().starts_with('|');
        if !is(l) {
            return self.say(
                Level::Info,
                s!("İmleci bir tablonun içine getir", "Put the cursor inside a table"),
            );
        }
        let a = (0..=l).rev().take_while(|i| is(*i)).last().unwrap_or(l);
        let z = (l..b.len_lines()).take_while(|i| is(*i)).last().unwrap_or(l);
        let old: Vec<String> = (a..=z).map(|i| b.line(i)).collect();
        match markdown::align_table(&old) {
            Some(new) => {
                let r = b.pos_at(a, 0)..b.pos_at(z, usize::MAX >> 1);
                b.replace_many(vec![(r, new.join("\n"))]);
                self.edited();
            }
            None => self.say(
                Level::Info,
                s!(
                    "Tablonun ikinci satırı ayraç olmalı: |---|---|",
                    "The second table line must be a separator: |---|---|"
                ),
            ),
        }
    }

    // ---- bulma ----

    /// Dosyada arama alanını açar; seçili metin aranacak metin olur.
    fn open_find(&mut self, replace: bool) {
        self.focus = Focus::Editor;
        let Some(d) = self.current_doc() else { return };
        let sel = d.d.buffer.selected_text().filter(|s| !s.contains('\n'));
        let mut f = self.find.take().unwrap_or_else(|| Find {
            query: Buffer::from_text(""),
            replace: Buffer::from_text(""),
            with_replace: false,
            focus: true,
            field: 0,
            q: project::Query::default(),
            hits: Vec::new(),
            error: false,
            at: (0, 0),
        });
        if let Some(s) = sel {
            f.query = Buffer::from_text(&s);
        }
        f.query.select_all();
        f.with_replace |= replace;
        f.field = 0;
        f.focus = true;
        f.at = (0, 0);
        self.find = Some(f);
        self.sync_find();
    }

    /// Belge veya sorgu değiştiyse sonuçları yeniler.
    pub fn sync_find(&mut self) {
        let Some(mut f) = self.find.take() else { return };
        if let Some(d) = self.current_doc() {
            let at = (d.d.id, d.d.buffer.version());
            if f.at != at {
                f.at = at;
                f.q.text = f.query.text();
                f.hits.clear();
                f.error = false;
                if !f.q.text.is_empty() {
                    match f.q.compile() {
                        Ok(re) => {
                            let text = d.d.buffer.text();
                            let r = d.d.buffer.rope();
                            f.hits = re
                                .find_iter(&text)
                                .filter(|m| !m.is_empty())
                                .take(20_000)
                                .map(|m| r.byte_to_char(m.start())..r.byte_to_char(m.end()))
                                .collect();
                        }
                        Err(_) => f.error = true,
                    }
                }
            }
        }
        self.find = Some(f);
    }

    /// Yazarken imleçten sonraki ilk sonuca gider.
    fn jump_to_hit(&mut self) {
        let Some(f) = &self.find else { return };
        let hits = f.hits.clone();
        if let Some(d) = self.current_doc() {
            let from = d.d.buffer.primary().range().start;
            if let Some(h) = hits.iter().find(|h| h.start >= from).or(hits.first()) {
                d.d.buffer.select(h.clone());
                self.panes[self.pane].follow = true;
            }
        }
    }

    /// Sonraki ya da önceki sonuca gider.
    pub fn find_step(&mut self, next: bool) {
        if self.find.is_none() {
            return self.open_find(false);
        }
        self.sync_find();
        let hits = self.find.as_ref().map(|f| f.hits.clone()).unwrap_or_default();
        let Some(d) = self.current_doc() else { return };
        let r = d.d.buffer.primary().range();
        let h = if next {
            hits.iter().find(|h| h.start >= r.end && **h != r).or(hits.first())
        } else {
            hits.iter().rev().find(|h| h.end <= r.start).or(hits.last())
        };
        if let Some(h) = h {
            d.d.buffer.select(h.clone());
            self.panes[self.pane].follow = true;
        }
    }

    /// Bulunan metnin yerine yazılacak metin; düzenli ifadede gruplar açılır.
    fn replacement(q: &project::Query, with: &str, text: &str) -> String {
        match q.compile() {
            Ok(re) if q.regex => re.replace(text, with).into_owned(),
            _ => with.to_string(),
        }
    }

    /// Seçili sonucu değiştirip sonrakine geçer.
    pub fn replace_one(&mut self) {
        let Some(f) = &self.find else { return };
        let (hits, q, with) = (f.hits.clone(), f.q.clone(), f.replace.text());
        let Some(d) = self.editable() else { return };
        let r = d.d.buffer.primary().range();
        if hits.contains(&r) {
            let new = Self::replacement(&q, &with, &d.d.buffer.rope().slice(r.clone()).to_string());
            d.d.buffer.replace_range(r, &new);
            self.edited();
        }
        self.find_step(true);
    }

    /// Dosyadaki bütün sonuçları tek adımda değiştirir.
    pub fn replace_all(&mut self) {
        let Some(f) = &self.find else { return };
        let (hits, q, with) = (f.hits.clone(), f.q.clone(), f.replace.text());
        let Some(d) = self.editable() else { return };
        let n = hits.len();
        let edits = hits
            .into_iter()
            .map(|r| {
                let new =
                    Self::replacement(&q, &with, &d.d.buffer.rope().slice(r.clone()).to_string());
                (r, new)
            })
            .collect();
        d.d.buffer.replace_many(edits);
        self.edited();
        self.say(Level::Good, f!("{n} yer değiştirildi", "{n} replaced"; n));
    }

    // ---- projede arama ----

    /// Proje aramasını baştan başlatır.
    pub fn start_search(&mut self) {
        let s = &mut self.search;
        s.q.text = s.query.text();
        s.hits.clear();
        s.error = false;
        s.done = true;
        s.current = s.generation.load(Ordering::SeqCst) + 1;
        if s.q.text.chars().count() < 2 {
            s.generation.fetch_add(1, Ordering::SeqCst);
            return;
        }
        if s.q.compile().is_err() {
            s.error = true;
            s.generation.fetch_add(1, Ordering::SeqCst);
            return;
        }
        s.done = false;
        project::search(
            self.root.clone(),
            self.files.clone(),
            s.q.clone(),
            s.generation.clone(),
            self.tx.clone(),
        );
    }

    /// Sözcüğü projede arar ve Arama panelini açar.
    fn search_for(&mut self, w: &str) {
        self.search.query = Buffer::from_text(w);
        self.search.q.case = true;
        self.start_search();
        self.show_panel(Panel::Search);
    }

    /// Projedeki bütün sonuçları değiştirir.
    fn project_replace(&mut self) {
        let Ok(re) = self.search.q.compile() else { return };
        let with = self.search.replace.text();
        let regex = self.search.q.regex;
        let mut files: Vec<String> = self.search.hits.iter().map(|h| h.path.clone()).collect();
        files.dedup();
        let (mut n, mut failed) = (0, Vec::new());
        for f in files {
            let p = self.root.join(&f);
            let id = self.docs.iter().find(|d| d.d.path.as_deref() == Some(&p)).map(|d| d.d.id);
            let apply = |b: &mut Buffer| {
                let text = b.text();
                let edits: Vec<_> = re
                    .find_iter(&text)
                    .filter(|m| !m.is_empty())
                    .map(|m| {
                        let new = if regex {
                            re.replace(m.as_str(), with.as_str()).into_owned()
                        } else {
                            with.clone()
                        };
                        (b.rope().byte_to_char(m.start())..b.rope().byte_to_char(m.end()), new)
                    })
                    .collect();
                let k = edits.len();
                b.replace_many(edits);
                k
            };
            if let Some(d) = id.and_then(|i| self.doc_mut(i)) {
                // Açık dosyada değişiklik kaydedilmeden durur; geri alınabilir.
                n += apply(&mut d.d.buffer);
            } else {
                match Document::open(0, &p, &self.cfg) {
                    Ok(mut d) if !d.read_only => {
                        n += apply(&mut d.buffer);
                        self.mark_own(&p);
                        if d.save(false).is_err() {
                            failed.push(f);
                        }
                    }
                    _ => failed.push(f),
                }
            }
        }
        self.after_edit();
        self.start_search();
        self.refresh_git();
        if failed.is_empty() {
            self.say(Level::Good, f!("{n} yer değiştirildi", "{n} replaced"; n));
        } else {
            self.say(
                Level::Bad,
                f!(
                    "{n} yer değiştirildi, {} dosya yazılamadı: {}",
                    "{n} replaced, {} files could not be written: {}",
                    failed.len(),
                    failed.join(", "); n),
            );
        }
    }

    // ---- terminal ----

    /// Terminal panelini açar; terminal yoksa bir tane başlatır.
    pub fn open_terminal(&mut self) {
        if self.terms.is_empty() {
            self.new_terminal(None);
        } else {
            self.term_open = true;
            self.focus = Focus::Terminal;
        }
        self.drawer = false;
    }

    /// Yeni terminal açar; `cmd` verilirse içinde çalıştırır.
    pub fn new_terminal(&mut self, cmd: Option<&str>) {
        if cmd.is_none() && self.python_offer_terminal() {
            return;
        }
        let shell = self.cfg.shell.clone().unwrap_or_else(terminal::default_shell);
        let id = self.id();
        let size = if self.term_area.width > 0 {
            (self.term_area.height, self.term_area.width)
        } else {
            (10, 80)
        };
        // Klasörsüz pencerede terminal, açık dosyanın yanında başlar.
        let dir = self
            .current_path()
            .filter(|_| self.empty)
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.root.clone());
        match Terminal::spawn(id, &shell, &[], &dir, &self.python_vars(), size, self.tx.clone()) {
            Ok(mut t) => {
                t.set_colors(self.theme.fg, self.theme.deep);
                if let Some(c) = cmd {
                    t.write(format!("{c}\r").into_bytes());
                }
                self.terms.push(t);
                self.term = self.terms.len() - 1;
                self.term_open = true;
                self.focus = Focus::Terminal;
            }
            Err(e) => self.say(
                Level::Bad,
                f!(
                    "Terminal açılamadı ({shell}): {e}",
                    "Could not open the terminal ({shell}): {e}"; shell, e),
            ),
        }
    }

    // ---- git ----

    /// Git işini arka planda yapar, bitince sonucu bildirir.
    fn git_op(
        &mut self,
        busy: &'static str,
        ok: impl Fn(&str) -> String + Send + 'static,
        f: impl FnOnce(&Path, &Status) -> Result<String, String> + Send + 'static,
    ) {
        let Some(g) = self.git.clone() else {
            return self.say(
                Level::Bad,
                s!("Burası bir Git deposu değil", "This is not a Git repository"),
            );
        };
        if self.git_busy.is_some() {
            return self.say(
                Level::Info,
                s!("Önceki Git işlemi sürüyor", "The previous Git action is still running"),
            );
        }
        self.git_busy = Some(busy);
        self.job(
            move || f(&g.top, &g),
            move |a, r| {
                a.git_busy = None;
                match r {
                    Ok(s) => {
                        let m = ok(&s);
                        if !m.is_empty() {
                            a.say(Level::Good, m);
                        }
                    }
                    Err(e) => a.say(Level::Bad, format!("Git: {e}")),
                }
                a.refresh_git();
                a.refresh_viewers();
            },
        );
    }

    /// Fetch, pull ya da push çalıştırır.
    fn remote(&mut self, op: &'static str) {
        let Some(g) = self.git.clone() else {
            return self.say(
                Level::Bad,
                s!("Burası bir Git deposu değil", "This is not a Git repository"),
            );
        };
        if self.git_busy.is_some() {
            return;
        }
        self.git_busy = Some(op);
        self.mark_quiet();
        self.job(
            move || git::remote(&g.top, op, &g),
            move |a, r| {
                a.git_busy = None;
                a.mark_quiet();
                match r {
                    Ok(_) => a.say(Level::Good, f!("{op} tamamlandı", "{op} finished"; op)),
                    Err(e) if git::needs_auth(&e) => a.confirm(
                        f!("git {op} kimlik bilgisi istiyor.\nKomut terminalde çalıştırılsın mı? Parolayı orada sen yazarsın.", "git {op} asks for credentials.\nRun it in the terminal? You type the password there."; op),
                        vec![(s!("Terminalde çalıştır", "Run in terminal"), Act::RunInTerminal(format!("git {op}"))), (s!("Vazgeç", "Cancel"), Act::None)],
                    ),
                    Err(e) => a.say(Level::Bad, format!("git {op}: {e}")),
                }
                a.refresh_git();
            },
        );
    }

    /// Paneldeki mesajla commit atar; mesaj boşsa alana odaklanır.
    pub fn commit_now(&mut self) {
        let m = self.commit.text();
        if m.trim().is_empty() {
            self.commit_focus = true;
            return self
                .say(Level::Info, s!("Önce commit mesajı yaz", "Write a commit message first"));
        }
        let Some(g) = &self.git else { return };
        if !g.entries.iter().any(|e| e.staged()) {
            return self.say(
                Level::Info,
                s!(
                    "Hazırlanan dosya yok. Değişenlerin yanındaki + ile ekle.",
                    "Nothing staged. Use the + next to a changed file."
                ),
            );
        }
        self.git_busy = Some("commit");
        let top = g.top.clone();
        self.job(
            move || git::commit(&top, &m),
            |a, r| {
                a.git_busy = None;
                match r {
                    Ok(s) => {
                        a.commit = Buffer::from_text("");
                        a.commit_focus = false;
                        a.say(Level::Good, format!("Commit: {s}"));
                    }
                    // Mesaj kutuda kalır; kanca hatasından sonra yeniden yazılmaz.
                    Err(e) => a.say(Level::Bad, f!("Commit olmadı: {e}", "Commit failed: {e}"; e)),
                }
                a.refresh_git();
            },
        );
    }

    /// Dal değiştirme ve oluşturma listesi.
    fn branch_menu(&mut self) {
        let Some(g) = self.git.clone() else {
            return self.say(
                Level::Bad,
                s!("Burası bir Git deposu değil", "This is not a Git repository"),
            );
        };
        self.job(
            move || (git::branches(&g.top), g.branch),
            |a, (r, cur)| match r {
                Ok(v) => {
                    let items = v
                        .into_iter()
                        .map(|b| {
                            Item::new(
                                b.clone(),
                                if b == cur { s!("şu anki", "current") } else { "" },
                                Act::Branch(b, false),
                            )
                        })
                        .collect();
                    let mut p = Picker::list(
                        s!("Dal seç veya yeni ad yaz", "Pick a branch or type a new name"),
                        items,
                    );
                    p.kind = Kind::Branches;
                    a.overlay = Some(Overlay::Pick(p));
                    a.refilter();
                }
                Err(e) => a.say(Level::Bad, e),
            },
        );
    }

    /// Görünümü sekmede açar; aynı dosyanın farkı açıksa onu yeniler.
    fn show_viewer(&mut self, v: Viewer) {
        self.drawer = false;
        for (k, p) in self.panes.iter_mut().enumerate() {
            for (i, t) in p.tabs.iter_mut().enumerate() {
                let same = |o: &Viewer| match (&o.commit, &v.commit) {
                    (Some(a), Some(b)) => a.0.id == b.0.id,
                    (None, None) => o.title == v.title,
                    _ => false,
                };
                if let Tab::View(o) = t
                    && same(o)
                {
                    let (scroll, sel) = (o.scroll, o.sel.min(v.lines.len() - 1));
                    **o = v;
                    if o.commit.is_none() {
                        (o.scroll, o.sel) = (scroll, sel);
                    }
                    p.active = i;
                    self.pane = k;
                    return;
                }
            }
        }
        self.push_tab(Tab::View(Box::new(v)));
        self.focus = Focus::Editor;
    }

    /// Dosyanın farkını hesaplayıp gösterir.
    fn open_diff(&mut self, path: PathBuf, source: Source, show: bool) {
        let top = self.git.as_ref().map(|g| g.top.clone());
        let r = top.as_ref().map(|t| project::rel(t, &path)).unwrap_or_default();
        let snap = self.snaps.get(&path).cloned();
        let mine = self
            .docs
            .iter()
            .find(|d| d.d.path.as_deref() == Some(&path))
            .map(|d| d.d.buffer.text());
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let title = match source {
            Source::Staged => f!("{name} (hazır)", "{name} (staged)"; name),
            Source::Change => f!("{name} (değişim)", "{name} (changes)"; name),
            Source::Disk => format!("{name} (disk)"),
            _ => f!("{name} (fark)", "{name} (diff)"; name),
        };
        let (t, src, p) = (self.theme, source.clone(), path.clone());
        self.job(
            move || {
                let disk = || {
                    Document::open(0, &p, &Config::default())
                        .map(|d| d.buffer.text())
                        .unwrap_or_default()
                };
                let norm =
                    |s: Option<String>| Arc::new(s.unwrap_or_default().replace("\r\n", "\n"));
                let top = top.as_deref();
                let (old, new) = match src {
                    Source::Staged => (
                        norm(top.and_then(|t| git::head_text(t, &r))),
                        norm(top.and_then(|t| git::index_text(t, &r))),
                    ),
                    Source::Change => (
                        snap.unwrap_or_else(|| norm(top.and_then(|t| git::head_text(t, &r)))),
                        Arc::new(disk()),
                    ),
                    Source::Disk => (Arc::new(mine.unwrap_or_default()), Arc::new(disk())),
                    _ => (norm(top.and_then(|t| git::index_text(t, &r))), Arc::new(disk())),
                };
                Viewer::diff(title, p, src, old, new, &t)
            },
            move |a, v| {
                let open = a
                    .panes
                    .iter()
                    .flat_map(|p| &p.tabs)
                    .any(|t| matches!(t, Tab::View(o) if o.title == v.title));
                if show || open {
                    a.show_viewer(v);
                }
            },
        );
    }

    /// Commit sayfasında dosyanın farkını aynı sekmede açar ya da listeye döner.
    fn commit_file(&mut self, i: Option<usize>) {
        let t = self.theme;
        let p = &mut self.panes[self.pane];
        let Some(Tab::View(v)) = p.tabs.get_mut(p.active) else { return };
        let Some((c, open)) = v.commit.clone() else { return };
        let back = if open.is_none() { (v.scroll, v.sel) } else { v.back };
        let Some(i) = i else {
            let mut n = Viewer::commit(c, &t);
            (n.scroll, n.sel) = back;
            **v = n;
            return;
        };
        let (Some(f), Some(top)) =
            (c.files.get(i).cloned(), self.git.as_ref().map(|g| g.top.clone()))
        else {
            return;
        };
        // Hızlı ileri geri basışlarda son istenen dosya geçerlidir.
        if open.is_some() {
            v.commit = Some((c.clone(), Some(i)));
        }
        v.wanted = Some(i);
        let id = c.id.clone();
        self.job(
            move || {
                let name = f.path.rsplit('/').next().unwrap_or(&f.path);
                let title = format!("{name} @ {}", c.short);
                let path = top.join(&f.path);
                let mut v = if f.count.is_none() {
                    let s = s!(
                        "\n İkili dosya, satır farkı yok.",
                        "\n Binary file, no line differences."
                    );
                    let mut v = Viewer::text(title, s, &t);
                    v.path = Some(path);
                    v
                } else {
                    let (a, b) = git::commit_texts(&top, &c, &f);
                    Viewer::diff(title, path, Source::Commit, Arc::new(a), Arc::new(b), &t)
                };
                (v.commit, v.back, v.wanted) = (Some((c, Some(i))), back, Some(i));
                v
            },
            move |a, v| {
                // Sekme bu sırada kapandıysa, listeye dönüldüyse ya da başka dosya istendiyse sonuç atılır.
                let tab = a.panes.iter_mut().flat_map(|p| &mut p.tabs).find_map(|t| match t {
                    Tab::View(o)
                        if o.commit
                            .as_ref()
                            .is_some_and(|c| c.0.id == id && o.wanted == Some(i)) =>
                    {
                        Some(o)
                    }
                    _ => None,
                });
                if let Some(o) = tab {
                    **o = v;
                }
            },
        );
    }

    /// Açık fark sekmelerini yeniden hesaplar.
    fn refresh_viewers(&mut self) {
        let v: Vec<(PathBuf, Source)> = self
            .panes
            .iter()
            .flat_map(|p| &p.tabs)
            .filter_map(|t| match t {
                Tab::View(v) if v.commit.is_none() => Some((v.path.clone()?, v.source.clone())),
                _ => None,
            })
            .collect();
        for (p, s) in v {
            self.open_diff(p, s, false);
        }
    }

    /// Etkin sekme fark ya da metin görünümüyse o.
    fn viewer(&self) -> Option<&Viewer> {
        if let Some(Tab::View(v)) = self.tab() { Some(v) } else { None }
    }

    /// Farkın tek parçasını hazırlar; hazırlanmış görünümde parçayı geri çıkarır.
    fn hunk_stage(&mut self, i: usize) {
        let Some(v) = self.viewer() else { return };
        let (Some(h), Some(p)) = (v.hunks.get(i).cloned(), v.path.clone()) else { return };
        let (old, new, staged) = (v.old.clone(), v.new.clone(), v.source == Source::Staged);
        let content = if staged {
            git::apply_hunk(&new, &old, &Hunk { old: h.new, new: h.old })
        } else {
            git::apply_hunk(&old, &new, &h)
        };
        self.git_op(
            s!("hazırlama", "staging"),
            |_| String::new(),
            move |top, _| {
                git::stage_text(top, &project::rel(top, &p), &content).map(|()| String::new())
            },
        );
    }

    /// Farkın tek parçasını dosyada eski haline döndürür.
    fn hunk_revert(&mut self, i: usize) {
        let Some(v) = self.viewer() else { return };
        let (Some(h), Some(p)) = (v.hunks.get(i).cloned(), v.path.clone()) else { return };
        let (old, new) = (v.old.clone(), v.new.clone());
        let source = v.source.clone();
        if old.contains('\u{fffd}') {
            return self.say(
                Level::Bad,
                s!(
                    "Eski sürümün kodlaması çözülemedi, parça geri alınamıyor",
                    "The old version could not be decoded, so this hunk cannot be reverted"
                ),
            );
        }
        let text = git::apply_hunk(&new, &old, &Hunk { old: h.new, new: h.old });
        let id = self.docs.iter().find(|d| d.d.path.as_deref() == Some(&p)).map(|d| d.d.id);
        if let Some(id) = id {
            let d = self.doc_mut(id).unwrap();
            if d.d.is_dirty() {
                return self.say(
                    Level::Info,
                    s!(
                        "Önce dosyadaki kaydedilmemiş değişiklikleri kaydet",
                        "Save your unsaved edits in this file first"
                    ),
                );
            }
            if d.d.buffer.text() != *new {
                self.say(
                    Level::Info,
                    s!(
                        "Dosya bu arada değişti, fark yenilendi",
                        "The file changed meanwhile, diff refreshed"
                    ),
                );
                return self.open_diff(p, source, false);
            }
            d.d.buffer.reload(&text);
            d.d.buffer.mark_unsaved();
            self.after_edit();
            if !self.save(id, false) {
                return;
            }
        } else {
            let Ok(mut d) = Document::open(0, &p, &self.cfg) else { return };
            if d.buffer.text() != *new {
                self.say(
                    Level::Info,
                    s!(
                        "Dosya bu arada değişti, fark yenilendi",
                        "The file changed meanwhile, diff refreshed"
                    ),
                );
                return self.open_diff(p, source, false);
            }
            d.buffer.reload(&text);
            d.buffer.mark_unsaved();
            self.mark_own(&p);
            match d.save(false) {
                Ok(()) => {}
                Err(SaveError::Io(e)) => {
                    return self.say(
                        Level::Bad,
                        f!("Geri alınamadı: {}", "Could not revert: {}", io_text(&e)),
                    );
                }
                Err(_) => {
                    return self.say(
                        Level::Bad,
                        s!(
                            "Geri alınamadı: dosya değişti ya da kodlaması uygun değil",
                            "Could not revert: the file changed or its encoding does not fit"
                        ),
                    );
                }
            }
        }
        self.say(Level::Good, s!("Parça geri alındı", "Hunk reverted"));
        self.refresh_git();
        self.open_diff(p, source, false);
    }

    // ---- graf ----

    /// Grafın merkezindeki dosya; seçilmemişse açık dosya.
    pub fn graph_file(&self) -> Option<String> {
        self.graph_center.clone().or_else(|| {
            self.current_path().filter(|p| p.starts_with(&self.root)).map(|p| self.rel(&p))
        })
    }

    /// Dosyanın AI bağlamını hazırlar; `send` ise terminale yapıştırır, değilse kopyalar.
    fn context(&mut self, file: &str, send: bool) {
        let again = file.to_string();
        if !self.need_graph(move |a| a.context(&again, send)) {
            return;
        }
        let s = self.graph.context(file, self.cfg.context_limit);
        let n = graph::tokens(&s);
        if !send {
            self.copy(&s);
            return self.say(
                Level::Good,
                f!(
                    "Bağlam kopyalandı: {file}, yaklaşık {n} token",
                    "Context copied: {file}, about {n} tokens"; file, n),
            );
        }
        if self.terms.is_empty() {
            self.copy(&s);
            self.open_terminal();
            return self.say(Level::Info, f!("Terminal açıldı. AI aracını başlat, sonra yeniden gönder. Bağlam panoda (~{n} token).", "Terminal opened. Start your AI tool, then send again. Context is on the clipboard (~{n} tokens)."; n));
        }
        let t = &mut self.terms[self.term];
        if !t.accepts_multiline() {
            self.copy(&s);
            return self.say(Level::Info, f!("Terminaldeki program toplu yapıştırmayı desteklemiyor. Bağlam panoda (~{n} token).", "The terminal program does not support bracketed paste. Context is on the clipboard (~{n} tokens)."; n));
        }
        t.paste(&s);
        self.term_open = true;
        self.focus = Focus::Terminal;
        self.say(
            Level::Good,
            f!(
                "Bağlam yapıştırıldı: {file}, yaklaşık {n} token",
                "Context pasted: {file}, about {n} tokens"; file, n),
        );
    }

    // ---- gezinme ----

    /// İmlecin altındaki sözcük.
    pub fn word(&mut self) -> Option<String> {
        let d = self.current_doc()?;
        let (a, b) = words::word_at(d.d.buffer.rope(), d.d.buffer.primary().head);
        (a != b).then(|| d.d.buffer.rope().slice(a..b).to_string())
    }

    /// Bulunulan yeri "geri dön" için saklar.
    pub fn remember(&mut self) {
        if let Some(d) = self.current_doc()
            && let Some(p) = d.d.path.clone()
        {
            let h = d.d.buffer.primary().head;
            self.back.push((p, h));
            if self.back.len() > 100 {
                self.back.remove(0);
            }
        }
    }

    /// Tanıma gider: önce bağlantı, sonra dil sunucusu, yoksa tahmin.
    pub fn goto_definition(&mut self) {
        let Some(d) = self.current_doc() else { return };
        let (l, c) = d.d.buffer.line_col(d.d.buffer.primary().head);
        if matches!(d.d.ext().as_str(), "md" | "markdown")
            && let Some(t) = markdown::link_at(&d.d.buffer.line(l), c)
        {
            return self.follow_link(&t);
        }
        if self.mod_definition(l, c) || self.lsp_ask(Req2::Definition, serde_json::Value::Null) {
            return;
        }
        self.guess_definition();
    }

    /// Mod ayarındaki sınıf ya da dosya adına gider: giriş noktası, mixin, erişim açma satırı.
    fn mod_definition(&mut self, line: usize, col: usize) -> bool {
        let Some(p) = self.current_path().filter(|p| crate::mods::is_config(p)) else {
            return false;
        };
        let Some(d) = self.current_doc() else { return false };
        let (text, row) = (d.d.buffer.text(), d.d.buffer.line(line));
        let class = match crate::mods::target(&p, &text, &row, col) {
            Some(crate::mods::Target::File(f)) => {
                self.remember();
                self.open(&f, None);
                return true;
            }
            Some(crate::mods::Target::Class(c)) => c,
            None => return false,
        };
        let root = crate::mods::root(&p, &self.root).unwrap_or_else(|| self.root.clone());
        if let Some(f) = crate::mods::class_file(&root, &class) {
            self.remember();
            self.open(&f, None);
            return true;
        }
        // Minecraft'ın ve kütüphanelerin sınıflarını Java sunucusu bilir.
        let near = |c: &&mut lsp::Client| c.name == "jdtls" && c.loaded && p.starts_with(&c.root);
        match self.lsp.values_mut().find(near) {
            Some(c) => c.ask_class(&class),
            None => self.say(
                Level::Info,
                f!("{class} bu projede yok; kütüphanede aramak için önce bir Java dosyası aç", "{class} is not in this project; open a Java file first to search the libraries"; class),
            ),
        }
        true
    }

    /// Sunucu yoksa graftaki tanımlardan bulur.
    fn guess_definition(&mut self) {
        let Some(w) = self.word() else { return };
        if !self.need_graph(App::guess_definition) {
            return;
        }
        let v: Vec<(String, usize, String)> = self
            .graph
            .facts
            .iter()
            .flat_map(|(f, x)| {
                x.symbols
                    .iter()
                    .filter(|s| *s.name == *w)
                    .map(move |s| (f.clone(), s.line as usize, s.sig.to_string()))
            })
            .collect();
        match v.as_slice() {
            [] => self.say(
                Level::Info,
                f!("\"{w}\" için tanım bulunamadı", "No definition found for \"{w}\""; w),
            ),
            [(f, l, _)] => {
                self.remember();
                let p = self.root.join(f);
                self.open(&p, Some((*l, 0)));
            }
            many => {
                let items = many
                    .iter()
                    .map(|(f, l, s)| {
                        Item::new(
                            format!("{f}:{}", l + 1),
                            s.clone(),
                            Act::Open(self.root.join(f), Some((*l, 0))),
                        )
                    })
                    .collect();
                self.overlay = Some(Overlay::Pick(Picker::list(
                    &f!("{w} tanımları", "Definitions of {w}"; w),
                    items,
                )));
            }
        }
    }

    /// Bağlantının gösterdiği dosyayı, başlığı ya da adresi açar.
    pub fn follow_link(&mut self, t: &Target) {
        if let Target::Url(u) = t {
            return self.open_url(u);
        }
        let from = self.current_path().map(|p| self.rel(&p)).unwrap_or_default();
        let (file, heading) = match t {
            Target::Wiki { file, heading } | Target::Path { file, heading } => (file, heading),
            Target::Url(_) => return,
        };
        let hit = markdown::resolve(t, &from, &self.files)
            .map(|f| self.root.join(f))
            .or_else(|| if file.is_empty() { self.current_path() } else { None });
        match hit {
            Some(p) => {
                self.remember();
                if self.open(&p, None)
                    && let Some(h) = heading
                    && let Some(d) = self.current_doc()
                {
                    let text = d.d.buffer.text();
                    let anchor =
                        [format!("id=\"{h}\""), format!("id='{h}'"), format!("name=\"{h}\"")];
                    match markdown::heading_line(&text, h)
                        .or_else(|| text.lines().position(|l| anchor.iter().any(|a| l.contains(a))))
                    {
                        Some(l) => {
                            let at = d.d.buffer.pos_at(l, 0);
                            d.d.buffer.set_caret(at, false);
                        }
                        None => self.say(
                            Level::Info,
                            f!("\"{h}\" başlığı bulunamadı", "Heading \"{h}\" not found"; h),
                        ),
                    }
                }
            }
            None => {
                // Olmayan not, bağlantının bulunduğu klasörde oluşturulur.
                let name = if file.rsplit('/').next().is_some_and(|n| n.contains('.')) {
                    file.clone()
                } else {
                    format!("{file}.md")
                };
                let dir =
                    self.root.join(&from).parent().map_or(self.root.clone(), Path::to_path_buf);
                self.confirm(
                    f!("{name} yok. Oluşturulsun mu?", "{name} does not exist. Create it?"; name),
                    vec![
                        (s!("Oluştur", "Create"), Act::Open(dir.join(name), None)),
                        (s!("Vazgeç", "Cancel"), Act::None),
                    ],
                );
            }
        }
    }

    /// Adresi tarayıcıda açar; yalnızca bilinen türlere izin verir.
    pub fn open_url(&mut self, u: &str) {
        if !u.starts_with("http://") && !u.starts_with("https://") && !u.starts_with("mailto:") {
            return self.say(
                Level::Info,
                f!("Bu adres türü açılmıyor: {u}", "This kind of address cannot be opened: {u}"; u),
            );
        }
        let r = launch(std::ffi::OsStr::new(u));
        match r {
            Ok(()) => {
                self.say(
                    Level::Info,
                    f!("Tarayıcıda açılıyor: {u}", "Opening in the browser: {u}"; u),
                );
            }
            Err(_) => {
                self.copy(u);
                self.say(
                    Level::Info,
                    f!(
                        "Tarayıcı açılamadı, adres kopyalandı: {u}",
                        "Could not open a browser, address copied: {u}"; u),
                );
            }
        }
    }

    // ---- dil sunucusu ----

    /// Dosyanın sunucusu: (anahtar, dil, komut, proje kökü).
    pub fn lsp_key(&self, p: &Path) -> Option<(String, String, Vec<String>, PathBuf)> {
        // Kütüphane kaynağında, onu veren sunucuyla gezilir.
        if p.starts_with(crate::java::library_dir()) {
            let (k, c) = self.lsp.iter().find(|(_, c)| c.name == "jdtls")?;
            return Some((k.clone(), "java".into(), c.cmd.clone(), c.root.clone()));
        }
        let ext = crate::document::ext_of(p);
        let f = crate::servers::find(&ext, p, &self.root, &self.cfg.servers)?;
        let (lang, cmd) = (f.lang, f.cmd);
        /// Proje kökünü tanıtan dosyalar.
        const MARK: &[&str] = &[
            "Cargo.toml",
            "package.json",
            "tsconfig.json",
            "pyproject.toml",
            "go.mod",
            "compile_commands.json",
            "composer.json",
            "Gemfile",
            "pom.xml",
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ];
        // En üstteki proje işareti alınır; çalışma alanı tek sunucuyla açılır.
        let dir = p
            .ancestors()
            .skip(1)
            .take_while(|a| a.starts_with(&self.root))
            .filter(|a| MARK.iter().any(|m| a.join(m).is_file()))
            .last()
            // Java sunucusu klasördeki bütün projeleri içe aktarır; tek dosyada yalnızca yanına bakar.
            .or_else(|| p.parent().filter(|_| ext == "java"))
            .unwrap_or(&self.root)
            .to_path_buf();
        // Godot tek projeyi açar; iç içe projelerde dosyanınki seçilir.
        let dir = crate::godot::project(p, &self.root).filter(|_| ext == "gd").unwrap_or(dir);
        Some((format!("{}@{}", cmd.join(" "), dir.display()), lang, cmd, dir))
    }

    /// Belgeyi dil sunucusuna bildirir; gerekirse sunucuyu başlatır.
    pub fn lsp_open(&mut self, id: u64) {
        let Some(p) = self
            .doc(id)
            .and_then(|d| d.d.path.clone())
            .filter(|p| !self.empty && p.starts_with(&self.root))
        else {
            return;
        };
        let Some((key, lang, cmd, dir)) = self.lsp_key(&p) else { return };
        match self.state.trusted.get(&self.root) {
            Some(true) => {}
            Some(false) => return,
            None => {
                // Komut tam yol olabilir; soruda yalnızca programın adı yazar.
                let name = Path::new(&cmd[0]).file_name().unwrap_or_default().to_string_lossy();
                if self.overlay.is_none() {
                    self.confirm(
                        f!("Bu klasöre güveniyor musun?\n{}\n\n{} çalışırsa tamamlama ve hata gösterme açılır, ama\nprojedeki derleme betiklerini çalıştırabilir.", "Do you trust this folder?\n{}\n\n{} adds completion and error checking, but it\ncan run build scripts from the project.", self.root.display(), name),
                        vec![(s!("Güveniyorum", "I trust it"), Act::Trust(true)), (s!("Hayır", "No"), Act::Trust(false)), (s!("Sonra sor", "Ask later"), Act::None)],
                    );
                }
                return;
            }
        }
        if !self.lsp.contains_key(&key) {
            if self.lsp_fails.get(&key).is_some_and(|n| *n >= 3) {
                return;
            }
            let cid = self.id();
            // Buraya yalnızca güvenilen klasörde gelinir.
            let py = self.python_path().filter(|_| lang == "python");
            let ext = crate::document::ext_of(&p);
            let found = crate::servers::find(&ext, &p, &self.root, &self.cfg.servers);
            let godot = found.as_ref().is_some_and(|f| {
                f.place != crate::servers::Place::Config
                    && f.server.is_some_and(|s| s.name == "godot")
            });
            let setup =
                found.and_then(|f| Some(f.server?.setup(self.state.schemas, f.place, &dir)));
            let mut setup = setup.unwrap_or_default();
            if godot {
                let Some(l) = self.godot_link(&dir) else { return };
                setup.link = Some(l);
            }
            match lsp::Client::start(cid, &cmd, &dir, py.as_deref(), setup, self.tx.clone()) {
                Ok(c) => {
                    self.lsp.insert(key.clone(), c);
                }
                Err(e) => {
                    self.lsp_fails.insert(key, 3);
                    return self.say(
                        Level::Bad,
                        f!("{} başlatılamadı: {e}", "Could not start {}: {e}", cmd[0]; e),
                    );
                }
            }
        }
        let Some(d) = self.docs.iter_mut().find(|d| d.d.id == id) else { return };
        d.lsp_at = d.d.buffer.version();
        self.lsp.get_mut(&key).unwrap().open(&p, &lang, &d.d.buffer.text());
    }

    /// Açık belgenin dil sunucusu.
    pub fn client(&mut self) -> Option<&mut lsp::Client> {
        let p = self.current_path()?;
        let k = self.lsp_key(&p)?.0;
        self.lsp.get_mut(&k)
    }

    /// Sunucu hazır ve bu isteği destekliyor.
    fn lsp_has(&mut self, a: Req2) -> bool {
        self.client().is_some_and(|c| c.ready && c.supports(a))
    }

    /// Yazma durunca değişen metinleri sunucuya gönderir; `force` beklemez.
    pub fn lsp_flush(&mut self, force: bool) {
        let now = Instant::now();
        let mut v = Vec::new();
        for d in &mut self.docs {
            let ver = d.d.buffer.version();
            if d.lsp_at != 0
                && d.lsp_at != ver
                && (force || d.edited + Duration::from_millis(150) <= now)
            {
                d.lsp_at = ver;
                v.extend(d.d.path.clone().map(|p| (p, d.d.buffer.text())));
            }
        }
        for (p, t) in v {
            if let Some(k) = self.lsp_key(&p)
                && let Some(c) = self.lsp.get_mut(&k.0)
            {
                c.change(&p, &t);
            }
        }
    }

    /// İmlecin yeri için sunucuya istek gönderir; gönderemezse `false`.
    fn lsp_ask(&mut self, a: Req2, arg: serde_json::Value) -> bool {
        if !self.lsp_has(a) {
            return false;
        }
        self.lsp_flush(true);
        let Some(d) = self.current_doc() else { return false };
        let (l, c) = d.d.buffer.line_col(d.d.buffer.primary().head);
        let at = Pos { line: l, utf16: lsp::to_utf16(&d.d.buffer.line(l), c) };
        let Some(p) = d.d.path.clone() else { return false };
        if let Some(c) = self.client() {
            c.ask(a, &p, at, arg);
        }
        true
    }

    /// Dil sunucusundan özet ister; sunucu yoksa `false`.
    pub fn ask_symbols(&mut self) -> bool {
        self.lsp_ask(Req2::Symbols, serde_json::Value::Null)
    }

    /// Sunucudan gelen mesajı işler; kapandıysa yeniden başlatmayı dener.
    pub fn lsp_msg(&mut self, id: u64, m: Option<serde_json::Value>) {
        let Some(key) = self.lsp.iter().find(|(_, c)| c.id == id).map(|(k, _)| k.clone()) else {
            return;
        };
        let Some(m) = m else {
            // Sunucu kapandı: en fazla 3 kez yeniden başlatılır.
            let c = self.lsp.remove(&key).unwrap();
            self.lsp_busy = None;
            // Kullanıcı Godot'u kapattı ya da kapıyı başka bir program kullanıyor: çökme sayılmaz.
            if c.link.is_some_and(|l| l.shared) {
                self.godot_other = !c.ready;
                drop(c);
                return self.lsp_reopen();
            }
            if !c.ready {
                // Hiç açılamayan sunucuyu yeniden denemek sonucu değiştirmez.
                self.lsp_fails.insert(key, 3);
                // Hata çıktısı ayrı akıştan gelir; son satırın okunması beklenir.
                std::thread::sleep(Duration::from_millis(20));
                let m = c.failure();
                self.lsp_error = Some(m.clone());
                return self.say(Level::Bad, m);
            }
            let n = self.lsp_fails.entry(key).or_default();
            *n += 1;
            let n = *n;
            if n >= 3 {
                return self.say(
                    Level::Bad,
                    f!(
                        "{} 3 kez kapandı, yeniden başlatılmayacak",
                        "{} stopped 3 times and will not be restarted",
                        c.name
                    ),
                );
            }
            return self.lsp_reopen();
        };
        let shared = self.lsp[&key].link.is_some_and(|l| l.shared);
        for e in self.lsp.get_mut(&key).unwrap().handle(m) {
            if matches!(e, Event::Elsewhere) {
                if shared {
                    self.godot_other = true;
                    self.lsp.remove(&key);
                    return self.lsp_reopen();
                }
                continue;
            }
            self.lsp_event(e);
        }
    }

    /// Açık dosyaları yeniden sunucularına bildirir; kapalı sunucular başlar.
    pub fn lsp_reopen(&mut self) {
        for id in self.docs.iter().map(|d| d.d.id).collect::<Vec<_>>() {
            self.lsp_open(id);
        }
    }

    /// Sunucu olayını arayüze uygular.
    fn lsp_event(&mut self, e: Event) {
        match e {
            // Özet, artık sunucudan alınabilir.
            Event::Ready => self.docs.iter_mut().for_each(|d| d.outline_at = u64::MAX),
            Event::Symbols(p, v) => {
                if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(&p))
                    && !v.is_empty()
                {
                    d.outline = v;
                }
            }
            Event::Busy(s) => self.lsp_busy = s,
            // Bağlantıyı yöneten yer zaten ilgilendi.
            Event::Elsewhere => {}
            Event::Loaded => self.java_loaded(),
            Event::Trouble(m) => {
                let first = m.lines().next().unwrap_or("").chars().take(200).collect::<String>();
                self.say(Level::Bad, first);
            }
            Event::DebugPort(p) => self.java_attach(p),
            Event::Diagnostics(p, v) => {
                if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(&p)) {
                    d.diags = v.clone();
                }
                if v.is_empty() {
                    self.problems.remove(&p);
                } else {
                    self.problems.insert(p, v);
                }
            }
            Event::Completion(v) => self.show_completion(v),
            Event::Hover(s) => {
                let s = s.trim();
                if s.is_empty() {
                    self.say(Level::Info, s!("Burada açıklama yok", "No info here"));
                } else {
                    self.hover = Some(
                        s.lines()
                            .filter(|l| markdown::fence(l).is_none())
                            .map(String::from)
                            .collect(),
                    );
                }
            }
            Event::Locations(Req2::Definition, v) => match v.as_slice() {
                [] => self.guess_definition(),
                [l, ..] => {
                    self.debug_library(&l.path.clone());
                    self.remember();
                    self.open_at(&l.path.clone(), l.start);
                }
            },
            Event::Locations(_, v) => {
                if v.is_empty() {
                    return self.say(Level::Info, s!("Kullanım bulunamadı", "No uses found"));
                }
                let mut cache: HashMap<PathBuf, Vec<String>> = HashMap::new();
                let items = v
                    .into_iter()
                    .map(|l| {
                        let lines = cache.entry(l.path.clone()).or_insert_with(|| {
                            std::fs::read(&l.path)
                                .map(|b| {
                                    String::from_utf8_lossy(&b).lines().map(String::from).collect()
                                })
                                .unwrap_or_default()
                        });
                        let text = lines.get(l.start.line).cloned().unwrap_or_default();
                        let c = lsp::from_utf16(&text, l.start.utf16);
                        Item::new(
                            format!("{}:{}", self.rel(&l.path), l.start.line + 1),
                            text.trim().to_string(),
                            Act::Open(l.path, Some((l.start.line, c))),
                        )
                    })
                    .collect();
                self.overlay =
                    Some(Overlay::Pick(Picker::list(s!("Kullanımlar", "Usages"), items)));
            }
            Event::Edits(a, files) => {
                let (mut n, mut failed) = (0, 0);
                let k = files.len();
                for (p, v) in files {
                    match self.apply_edits(&p, &v) {
                        true => n += v.len(),
                        false => failed += 1,
                    }
                }
                self.edited();
                match a {
                    _ if failed > 0 => self.say(
                        Level::Bad,
                        f!("{failed} dosya değiştirilemedi", "{failed} files could not be changed"; failed),
                    ),
                    Req2::Format => self.say(
                        Level::Good,
                        if n > 0 {
                            s!("Yapı düzeltildi", "Structure fixed")
                        } else {
                            s!("Yapı zaten düzgün", "Structure is already tidy")
                        },
                    ),
                    _ => self.say(
                        Level::Good,
                        f!("{k} dosyada {n} yer değişti", "{n} changes in {k} files"; n, k),
                    ),
                }
            }
            Event::Failed(Req2::Completion | Req2::Hover | Req2::Init | Req2::Symbols, _) => {}
            Event::Failed(_, m) => self.say(Level::Bad, m),
        }
    }

    /// Dosyayı açıp sunucunun verdiği konuma gider.
    fn open_at(&mut self, p: &Path, at: Pos) {
        if self.open(p, None)
            && let Some(d) = self.current_doc()
        {
            // Kütüphanenin kaynağı yalnızca okunur.
            d.d.read_only |= p.starts_with(crate::java::library_dir());
            let l = at.line.min(d.d.buffer.len_lines() - 1);
            let c = lsp::from_utf16(&d.d.buffer.line(l), at.utf16);
            let pos = d.d.buffer.pos_at(l, c);
            d.d.buffer.set_caret(pos, false);
        }
    }

    /// Sunucunun düzenlemelerini açık belgeye ya da diske uygular.
    fn apply_edits(&mut self, p: &Path, v: &[lsp::TextEdit]) -> bool {
        let apply = |b: &mut Buffer| {
            let edits = v.iter().map(|e| (lsp_range(b, e.start, e.end), e.text.clone())).collect();
            b.replace_many(edits);
        };
        if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(p)) {
            apply(&mut d.d.buffer);
            return true;
        }
        let Ok(mut d) = Document::open(0, p, &self.cfg) else { return false };
        apply(&mut d.buffer);
        self.mark_own(p);
        d.save(false).is_ok()
    }

    // ---- tamamlama ----

    /// İmleç `[[` içindeyse başlangıç konumu.
    fn in_wiki(&mut self) -> Option<usize> {
        let d = self.current_doc()?;
        if !matches!(d.d.ext().as_str(), "md" | "markdown") {
            return None;
        }
        let b = &d.d.buffer;
        let h = b.primary().head;
        let (l, c) = b.line_col(h);
        let head: String = b.line(l).chars().take(c).collect();
        let i = head.rfind("[[")?;
        (!head[i..].contains("]]")).then(|| h - head[i + 2..].chars().count())
    }

    /// Tamamlama önerileri ister; `manual` tuşla istendiğini söyler.
    pub fn complete(&mut self, manual: bool) {
        if let Some(start) = self.in_wiki() {
            let items = self
                .files
                .iter()
                .filter(|f| f.ends_with(".md"))
                .map(|f| {
                    let stem =
                        f.rsplit('/').next().unwrap_or(f).trim_end_matches(".md").to_string();
                    lsp::Item {
                        label: stem.clone(),
                        detail: f.clone(),
                        insert: stem.clone(),
                        filter: stem,
                        edit: None,
                        extra: Vec::new(),
                        kind: 17,
                    }
                })
                .collect();
            return self.set_completion(items, start);
        }
        if self.lsp_ask(Req2::Completion, serde_json::Value::Null) || !manual {
            return;
        }
        // Sunucu yoksa açık dosyalardaki kelimeler önerilir.
        let Some(d) = self.current_doc() else { return };
        let h = d.d.buffer.primary().head;
        let (a, _) = words::word_at(d.d.buffer.rope(), h);
        let own: String = d.d.buffer.rope().slice(a..h).to_string();
        let mut m: HashMap<String, usize> = HashMap::new();
        for d in &self.docs {
            for w in
                d.d.buffer
                    .text()
                    .split(|c: char| !words::is_word(c))
                    .filter(|w| w.chars().count() > 2 && *w != own)
            {
                *m.entry(w.to_string()).or_default() += 1;
            }
        }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let items = v
            .into_iter()
            .map(|(w, _)| lsp::Item {
                label: w.clone(),
                detail: String::new(),
                insert: w.clone(),
                filter: w,
                edit: None,
                extra: Vec::new(),
                kind: 0,
            })
            .collect();
        self.set_completion(items, a);
    }

    /// Sunucunun önerilerini imlecin yanında gösterir.
    fn show_completion(&mut self, items: Vec<lsp::Item>) {
        if self.overlay.is_some() || self.focus != Focus::Editor {
            return;
        }
        let Some(d) = self.current_doc() else { return };
        let (a, _) = words::word_at(d.d.buffer.rope(), d.d.buffer.primary().head);
        self.set_completion(items, a);
    }

    /// Tamamlama listesini kurar; `start` tamamlanan sözcüğün başıdır.
    fn set_completion(&mut self, items: Vec<lsp::Item>, start: usize) {
        let Some(doc) = self.current() else { return };
        self.completion =
            Some(Completion { items, shown: Vec::new(), sel: 0, scroll: 0, start, doc });
        self.refilter_completion();
    }

    /// Öneri listesini yazılan harflere göre süzer.
    pub fn refilter_completion(&mut self) {
        let Some(mut c) = self.completion.take() else { return };
        let Some(d) = self.current_doc().filter(|d| d.d.id == c.doc) else { return };
        let h = d.d.buffer.primary().head;
        if h < c.start || d.d.buffer.line_col(h).0 != d.d.buffer.line_col(c.start).0 {
            return;
        }
        let q = d.d.buffer.rope().slice(c.start..h).to_string();
        c.shown = project::fuzzy(c.items.iter().map(|i| i.filter.as_str()), &q, false, 200)
            .into_iter()
            .map(|x| x.0)
            .collect();
        // Yazılanın aynısı tek öneriyse liste gereksizdir.
        if c.shown.is_empty() || (c.shown.len() == 1 && c.items[c.shown[0]].insert == q) {
            return;
        }
        (c.sel, c.scroll) = (0, 0);
        self.completion = Some(c);
    }

    /// Seçilen öneriyi metne yazar.
    pub fn accept_completion(&mut self, i: usize) {
        let Some(c) = self.completion.take() else { return };
        let Some(it) = c.shown.get(i).map(|i| c.items[*i].clone()) else { return };
        let Some(d) = self.editable() else { return };
        let b = &mut d.d.buffer;
        let h = b.primary().head;
        let start =
            it.edit.as_ref().map_or(c.start, |e| lsp_range(b, e.start, e.start).start).min(h);
        let mut edits = vec![(start..h, it.insert.clone())];
        let mut shift = 0isize;
        for e in &it.extra {
            let r = lsp_range(b, e.start, e.end);
            if r.end <= start {
                shift += e.text.chars().count() as isize - r.len() as isize;
            }
            edits.push((r, e.text.clone()));
        }
        b.replace_many(edits);
        let end = (start as isize + shift) as usize + it.insert.chars().count();
        b.set_carets(vec![Caret::at(end)]);
        self.edited();
    }

    // ---- tıklanabilir işler ----

    /// Tıklanan ya da seçilen işi yapar.
    pub fn act(&mut self, a: Act) {
        match a {
            Act::None => {}
            Act::Cmd(c) => self.run(c),
            Act::Open(p, at) => {
                let p = if p.is_absolute() { p } else { self.root.join(p) };
                if at.is_some() {
                    self.remember();
                }
                self.open(&p, at);
            }
            Act::ToggleDir(p) => self.tree.toggle(&p),
            Act::Panel(p) => {
                self.show_panel(p);
                if p == Panel::Search {
                    self.search_focus = true;
                }
            }
            Act::FoldTree => self.folded = !self.folded,
            Act::SelectTab(p, i) => {
                self.pane = p.min(self.panes.len() - 1);
                let p = &mut self.panes[self.pane];
                p.active = i.min(p.tabs.len().saturating_sub(1));
                p.follow = true;
                self.focus = Focus::Editor;
                self.completion = None;
                self.sync_find();
            }
            Act::CloseTab(p, i) => self.close_tab(p, i),
            Act::Tabs(k) => {
                // Yer yetmediği için görünmeyen bölmenin sekmeleri de listelenir.
                let shown =
                    |k| self.layout.as_ref().is_none_or(|l| l.panes.iter().any(|p| p.index == k));
                let items = (0..self.panes.len())
                    .filter(|i| *i == k || !shown(*i))
                    .flat_map(|k| (0..self.panes[k].tabs.len()).map(move |i| (k, i)))
                    .map(|(k, i)| Item::new(self.tab_title(k, i), "", Act::SelectTab(k, i)))
                    .collect();
                self.overlay =
                    Some(Overlay::Pick(Picker::list(s!("Açık sekmeler", "Open tabs"), items)));
            }
            Act::CloseDocs(v) => v.into_iter().for_each(|id| self.remove_doc(id)),
            Act::SaveThenClose(id) => {
                if self.doc(id).is_some_and(|d| d.d.path.is_none()) {
                    self.ask_save_as(id, true);
                } else if self.save(id, false) {
                    self.remove_doc(id);
                }
            }
            Act::ForceQuit => self.quit = true,
            Act::SaveAllQuit => {
                if self.save_dirty() {
                    self.save_others = true;
                    self.quit = true;
                }
            }
            Act::Reload(id) => {
                if let Some(d) = self.doc_mut(id) {
                    match d.d.reload_from_disk() {
                        Ok(()) => self.say(
                            Level::Info,
                            s!(
                                "Diskteki sürüm alındı. Ctrl+Z kendi metnine döner.",
                                "Loaded the version on disk. Ctrl+Z returns to your text."
                            ),
                        ),
                        Err(e) => self.say(Level::Bad, e.to_string()),
                    }
                    self.edited();
                }
            }
            Act::KeepMine(id) => {
                if let Some(d) = self.doc_mut(id) {
                    d.d.keep_mine();
                    self.say(
                        Level::Info,
                        s!(
                            "Senin metnin kalıyor. Kaydedince diskteki sürümün üzerine yazılır.",
                            "Keeping your text. Saving will overwrite the version on disk."
                        ),
                    );
                }
            }
            Act::CompareDisk(id) => {
                if let Some(p) = self.doc(id).and_then(|d| d.d.path.clone()) {
                    self.open_diff(p, Source::Disk, true);
                }
            }
            Act::SaveUtf8(id) => {
                if let Some(d) = self.doc_mut(id) {
                    d.d.encoding = crate::document::Encoding::Utf8 { bom: false };
                    self.save(id, false);
                }
            }
            Act::SetIndent(i, conv) => {
                if let Some(d) = self.current_doc() {
                    d.d.set_indent(i, conv);
                    if let Some(p) = d.d.path.clone() {
                        self.state.update(|s| {
                            s.indents.insert(p, i);
                        });
                    }
                    self.edited();
                }
            }
            Act::Stage(v) => self.git_op(
                s!("hazırlama", "staging"),
                |_| String::new(),
                move |t, _| {
                    git::stage(t, &v.iter().map(String::as_str).collect::<Vec<_>>())
                        .map(|()| String::new())
                },
            ),
            Act::Unstage(v) => self.git_op(
                s!("çıkarma", "unstaging"),
                |_| String::new(),
                move |t, _| {
                    git::unstage(t, &v.iter().map(String::as_str).collect::<Vec<_>>())
                        .map(|()| String::new())
                },
            ),
            Act::AskDiscard(p) => {
                let new = self
                    .git
                    .as_ref()
                    .is_some_and(|g| g.entries.iter().any(|e| e.path == p && e.untracked()));
                if new {
                    let full = self.git.as_ref().unwrap().top.join(&p);
                    self.act(Act::AskDelete(full));
                } else {
                    self.confirm(
                        f!("{p} içindeki hazırlanmamış değişiklikler atılsın mı?\nBu işlem geri alınamaz.", "Discard unstaged changes in {p}?\nThis cannot be undone."; p),
                        vec![(s!("Vazgeç", "Cancel"), Act::None), (s!("Değişiklikleri at", "Discard changes"), Act::Discard(p))],
                    );
                }
            }
            Act::Discard(p) => self.git_op(
                "atma",
                |_| s!("Değişiklikler atıldı", "Changes discarded").into(),
                move |t, _| git::discard(t, &p).map(|()| String::new()),
            ),
            Act::GitDiff(p, staged) => {
                if let Some(g) = &self.git {
                    let full = g.top.join(p);
                    self.open_diff(full, if staged { Source::Staged } else { Source::Work }, true);
                }
            }
            Act::ShowCommit(id) => {
                let Some(top) = self.git.as_ref().map(|g| g.top.clone()) else { return };
                let t = self.theme;
                self.job(
                    move || git::commit_info(&top, &id).map(|c| Viewer::commit(Arc::new(c), &t)),
                    |a, r| match r {
                        Ok(v) => a.show_viewer(v),
                        Err(e) => a.say(Level::Bad, e),
                    },
                );
            }
            Act::HexMode(m) => self.hex_mode(m),
            Act::HexSave(force) => {
                self.hex_save(force);
            }
            Act::HexReload => self.hex_reload(),
            Act::HexClose(save) => self.hex_close(save),
            Act::RunChoice(i) => self.run_choice(i),
            Act::ManageItem(p) => self.manage_item(p),
            Act::PythonSet(p) => self.python_set(p),
            Act::PythonBroken(p) => self.python_broken(p),
            Act::PythonRepair(e, b) => self.python_repair(e, b),
            Act::DebugChoice(i) => self.debug_choice(i),
            Act::DebugFrame(i) => self.debug_frame(i),
            Act::DebugVar(p) => self.debug_var(p),
            Act::ServerAsk(n) => self.server_ask(n),
            Act::ServerInstall(n) => self.server_install(n),
            Act::Schemas(on) => self.schemas_set(on),
            Act::ServerRestart => self.server_restart(),
            Act::GodotStart => self.godot_start(),
            Act::ServerStop => self.server_stop(),
            Act::ToolAsk(d) => self.tool_ask(d),
            Act::ToolRemove(d) => self.tool_remove(&d),
            Act::NoteOpen(id) => self.note_open(&id),
            Act::NoteRow(i) => self.note_row(i),
            Act::NoteTurn(n) => {
                if let Some(Overlay::Note(v)) = &mut self.overlay {
                    v.turn(n);
                }
            }
            Act::NoteUse(insert) => self.note_use(insert),
            Act::NoteEdit => self.note_edit(),
            Act::NoteDocs => self.note_docs(),
            Act::SerialPort(p) => self.serial_speed(p),
            Act::SerialOpen(p, n) => self.serial_open(p, n),
            Act::AsmArch(id) => self.asm_set(id),
            Act::DebugRegs => self.debug_regs(),
            Act::DebugReg(n) => self.reg_ask(n),
            Act::DebugMemory => self.memory_ask(),
            Act::CodeStop(a) => self.code_breakpoint(Some(a)),
            Act::DebugInstall => self.debug_install(),
            Act::Breakpoint(p, l) => self.toggle_breakpoint(&p, l),
            Act::PythonNew => self.python_new(),
            Act::PythonName(p) => self.python_ask_name(p),
            Act::PythonAsk => self.python_ask_path(),
            Act::PythonTerminal(p, yes) => self.python_terminal(p, yes),
            Act::RunCustom(c) => self.run_custom(c),
            Act::RunProgram(i) => self.run_ask_program(i),
            Act::RunGo(save) => self.run_go(save),
            Act::CommitFile(i) => self.commit_file(i),
            Act::Goto(l) => {
                // Önizleme önündeyken kaynağı açılır.
                if self.current_doc().is_none()
                    && let Some(id) = self.current()
                {
                    self.show_doc(id);
                }
                self.goto_line(l + 1, 1);
            }
            Act::MorePanels(v, x) => {
                let y = self.layout.as_ref().and_then(|l| l.sidebar).map_or(1, |r| r.y + 1);
                let items = v
                    .into_iter()
                    .map(|p| Item::new(super::panels::name(p), "", Act::Panel(p)))
                    .collect();
                self.menu((x, y), items);
            }
            Act::OlderCommits => {
                self.log_size += 50;
                self.refresh_git();
            }
            Act::Branch(b, new) => {
                self.mark_quiet();
                let n = b.clone();
                self.git_op(
                    "dal",
                    move |_| f!("Dal: {n}", "Branch: {n}"; n),
                    move |t, _| git::switch(t, &b, new).map(|()| String::new()),
                );
            }
            Act::RunInTerminal(c) => self.new_terminal(Some(&c)),
            Act::Seen(p) => {
                self.changes.retain(|c| c.path != p);
                self.snaps.remove(&p);
                if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(&p)) {
                    d.d.marks.clear();
                }
            }
            Act::SeenAll => {
                self.changes.clear();
                self.snaps.clear();
                self.docs.iter_mut().for_each(|d| d.d.marks.clear());
            }
            Act::ShowChange(p) => {
                if self.git.is_none() && !self.snaps.contains_key(&p) {
                    self.open(&p, None);
                } else {
                    self.open_diff(p, Source::Change, true);
                }
            }
            Act::HunkStage(i) => self.hunk_stage(i),
            Act::HunkRevert(i) => self.hunk_revert(i),
            Act::GraphCenter(f) => {
                if let Some(c) = self.graph_file() {
                    self.graph_history.push(c);
                }
                self.graph_center = Some(f);
                (self.graph_scroll, self.graph_sel) = (0, 0);
            }
            Act::GraphBack => {
                self.graph_center = self.graph_history.pop();
                (self.graph_scroll, self.graph_sel) = (0, 0);
            }
            Act::BuildGraph => self.want_graph(),
            Act::GraphOpen => {
                self.graph_center = self.graph_file();
                let has = self.panes.iter().enumerate().find_map(|(k, p)| {
                    Some((k, p.tabs.iter().position(|t| matches!(t, Tab::Graph))?))
                });
                match has {
                    Some((k, i)) => {
                        self.pane = k;
                        self.panes[k].active = i;
                    }
                    None => self.push_tab(Tab::Graph),
                }
                self.focus = Focus::Editor;
                self.drawer = false;
            }
            Act::TermTab(i) => {
                self.term = i.min(self.terms.len().saturating_sub(1));
                self.focus = Focus::Terminal;
            }
            Act::TermClose(i) => {
                if i < self.terms.len() {
                    self.drop_term(self.terms[i].id);
                }
            }
            Act::ToggleCase | Act::ToggleRegex => {
                let f = |q: &mut project::Query| {
                    if a == Act::ToggleCase { q.case = !q.case } else { q.regex = !q.regex }
                };
                if self.focus == Focus::Sidebar {
                    f(&mut self.search.q);
                    self.start_search();
                } else if let Some(x) = &mut self.find {
                    f(&mut x.q);
                    x.at = (0, 0);
                    self.sync_find();
                }
            }
            Act::ReplaceOne => self.replace_one(),
            Act::ReplaceAll => self.replace_all(),
            Act::AskProjectReplace => {
                let h = &self.search.hits;
                if h.is_empty() || !self.search.done {
                    return self.say(
                        Level::Info,
                        s!("Önce arama sonucu olmalı", "Search for something first"),
                    );
                }
                let mut f: Vec<&String> = h.iter().map(|h| &h.path).collect();
                f.dedup();
                let limit = if h.len() >= project::MAX_HITS {
                    s!(
                        "\nSonuç sınırı aşıldı; listelenen dosyalardaki bütün eşleşmeler değişir.",
                        "\nThe result limit was reached; every match in the listed files will change."
                    )
                } else {
                    ""
                };
                let t = f!(
                    "{} dosyada {} yer \"{}\" ile değiştirilsin mi?{limit}",
                    "In {} files, replace {} matches with \"{}\"?{limit}",
                    f.len(),
                    h.len(),
                    self.search.replace.text(); limit);
                self.confirm(
                    t,
                    vec![
                        (s!("Vazgeç", "Cancel"), Act::None),
                        (s!("Değiştir", "Replace"), Act::ProjectReplace),
                    ],
                );
            }
            Act::ProjectReplace => self.project_replace(),
            Act::FindClose => self.find = None,
            Act::Trust(yes) => {
                let r = self.root.clone();
                self.state.update(|s| {
                    s.trusted.insert(r, yes);
                });
                for id in self.docs.iter().map(|d| d.d.id).collect::<Vec<_>>() {
                    self.lsp_open(id);
                }
            }
            Act::Recover(v) => {
                let mut all = std::mem::take(&mut self.recoveries);
                for i in v {
                    let Some(r) = all.get_mut(i) else { continue };
                    let text = std::mem::take(&mut r.text);
                    match &r.path {
                        Some(p) => {
                            if !self.open(p, None) {
                                r.text = text;
                                continue;
                            }
                        }
                        None => self.new_tab(),
                    }
                    if let Some(d) = self.current_doc() {
                        d.d.buffer.reload(&text);
                        d.d.buffer.mark_unsaved();
                    }
                    self.after_edit();
                    // Yeni oturum kendi kurtarma dosyasını yazana kadar eskisi durur.
                    let root = self.root.clone();
                    if let Some(d) = self.current_doc()
                        && d.d.write_recovery(&root).is_ok()
                        && d.d.path.is_none()
                    {
                        r.remove();
                    }
                }
            }
            Act::DropRecovery => {
                std::mem::take(&mut self.recoveries).iter().for_each(Recovery::remove)
            }
            Act::NewFileIn(d) => self.prompt(
                &self.titled(s!("Yeni dosya", "New file"), &d),
                "",
                Ask::NewFile(d),
                s!("Alt klasör yazılabilir: src/yeni.rs", "Subfolders are fine: src/new.rs"),
            ),
            Act::NewDirIn(d) => {
                let title = self.titled(s!("Yeni klasör", "New folder"), &d);
                self.prompt(&title, "", Ask::NewDir(d), "")
            }
            Act::RenamePath(p) => {
                let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.prompt(s!("Yeniden adlandır", "Rename"), &n, Ask::RenamePath(p), "");
            }
            Act::AskDelete(p) => {
                let what = if p.is_dir() {
                    s!("klasörü ve içindeki her şey", "(folder and everything in it)")
                } else {
                    s!("dosyası", "(file)")
                };
                let how = if cfg!(target_os = "android") {
                    s!(
                        "kalıcı olarak silinsin mi?\nBu cihazda çöp kutusu yok, geri alınamaz.",
                        "will be deleted permanently. Continue?\nThis device has no trash, so it cannot be undone."
                    )
                } else {
                    s!("çöp kutusuna taşınsın mı?", "will move to the trash. Continue?")
                };
                self.confirm(
                    format!("{} {what} {how}", self.rel(&p)),
                    vec![
                        (s!("Vazgeç", "Cancel"), Act::None),
                        (s!("Sil", "Delete"), Act::Delete(p)),
                    ],
                );
            }
            Act::Delete(p) => self.delete(&p),
            Act::CopyText(s) => {
                self.copy(&s);
                self.say(Level::Good, s!("Kopyalandı", "Copied"));
            }
            Act::ContextOf(f, send) => self.context(&f, send),
            Act::Preview(markdown::Action::Open(t)) => self.follow_link(&t),
            Act::Preview(markdown::Action::Task(l)) => self.toggle_task(l),
            Act::Complete(i) => self.accept_completion(i),
            Act::Menu(i) => self.open_menu(i),
            Act::Theme(id) => {
                self.apply_theme(id);
                self.state.update(|s| s.theme = Some(id.into()));
            }
            Act::Lang(l) => {
                crate::lang::set(l);
                self.state.update(|s| s.lang = Some(l.into()));
            }
            Act::Browse(p) => self.browse(&p, false),
            Act::AddSpace(p) => {
                self.request = Some(SpaceReq::Add(p.canonicalize().map(strip_unc).unwrap_or(p)))
            }
            Act::SwitchSpace(id) => self.request = Some(SpaceReq::Switch(id)),
            Act::CloseSpace(id) => self.request = Some(SpaceReq::Close(id)),
            Act::OpenSession(n, how) => self.request = Some(SpaceReq::OpenSession(n, how)),
            Act::SaveSession(n, over) => self.request = Some(SpaceReq::SaveSession(n, over)),
            Act::DeleteSession(n) => self.request = Some(SpaceReq::DeleteSession(n)),
            Act::AskDeleteSession(n) => self.confirm(
                f!(
                    "{n} oturumu silinsin mi?\nDosyalara dokunulmaz.",
                    "Delete the session {n}?\nYour files are not touched."; n
                ),
                vec![
                    (s!("Vazgeç", "Cancel"), Act::None),
                    (s!("Sil", "Delete"), Act::DeleteSession(n)),
                ],
            ),
            Act::CloseSpaceNow(save) => {
                if !save || self.save_dirty() {
                    self.save_session();
                    self.docs.iter().for_each(|d| d.d.remove_recovery());
                    self.close = true;
                }
            }
            Act::External(p) => self.open_external(&p),
            Act::PasteTerm(s) => {
                if let Some(t) = self.terms.get_mut(self.term) {
                    t.paste(&s);
                }
            }
        }
    }

    /// Dosyayı çöp kutusuna taşır; açıksa sekmesini kapatır.
    fn delete(&mut self, p: &Path) {
        self.mark_own(p);
        let config = App::is_config(p);
        #[cfg(not(target_os = "android"))]
        let r = trash::delete(p).map_err(|e| e.to_string());
        #[cfg(target_os = "android")]
        let r = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
            .map_err(|e| io_text(&e));
        match r {
            Ok(()) => {
                self.say(Level::Good, f!("{} silindi", "{} deleted", self.rel(p)));
                // Kaydedilmemiş metni olan sekme açık kalır.
                let ids: Vec<u64> = self
                    .docs
                    .iter()
                    .filter(|d| {
                        d.d.path.as_ref().is_some_and(|x| x.starts_with(p)) && !d.d.is_dirty()
                    })
                    .map(|d| d.d.id)
                    .collect();
                ids.into_iter().for_each(|i| self.remove_doc(i));
                if config {
                    self.reload_config();
                }
            }
            Err(e) => self.say(Level::Bad, f!("Silinemedi: {e}", "Could not delete: {e}"; e)),
        }
        self.tree.refresh();
        let _ = self.project.send(ProjectCmd::Rescan);
        self.refresh_git();
    }

    /// Soru kutusunun yanıtı.
    pub fn answer(&mut self, ask: Ask, text: &str) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        let full = |a: &App, base: &Path| {
            let p = match t.strip_prefix("~/") {
                Some(r) => crate::config::home().join(r),
                None => PathBuf::from(t),
            };
            let _ = a;
            if p.is_absolute() { p } else { base.join(p) }
        };
        match ask {
            Ask::OpenPath => {
                let p = full(self, &self.root.clone());
                self.open(&p, None);
            }
            Ask::PackName => self.new_pack(t),
            Ask::ThemeName => self.new_theme(t),
            Ask::Vim => self.vim_command(t),
            Ask::PythonEnv(base) => self.python_create(base, t),
            Ask::PythonPath => {
                let p = full(self, &self.root.clone());
                self.python_set(Some(p));
            }
            Ask::HexFind => self.hex_search(t),
            Ask::HexGoto => self.hex_goto(t),
            Ask::Register(n) => self.reg_set(&n, t),
            Ask::Memory => self.memory_read(t),
            Ask::Program(i) => {
                let p = full(self, &self.root.clone());
                self.run_set_program(i, p);
            }
            Ask::SessionName => self.act(Act::SaveSession(t.into(), false)),
            Ask::Line => {
                let mut v = t.split([':', ',']).map(|n| n.trim().parse::<usize>());
                if let Some(Ok(l)) = v.next() {
                    let c = v.next().and_then(Result::ok).unwrap_or(1);
                    self.goto_line(l, c);
                }
            }
            Ask::SaveAs(id, close) => {
                let p = full(self, &self.root.clone());
                if p.is_dir() {
                    return self.say(
                        Level::Bad,
                        s!("Bu bir klasör, dosya adı da yaz", "That is a folder, add a file name"),
                    );
                }
                let same = self.doc(id).is_some_and(|d| d.d.path.as_deref() == Some(&p));
                if p.exists() && !same {
                    return self.say(
                        Level::Bad,
                        f!(
                            "{} zaten var. Başka bir ad seç.",
                            "{} already exists. Pick another name.",
                            self.rel(&p)
                        ),
                    );
                }
                self.save_as(id, p, close);
            }
            Ask::NewFile(d) => {
                let p = full(self, &d);
                if p.exists() {
                    return self.say(
                        Level::Bad,
                        s!("Bu adda dosya zaten var", "A file with this name already exists"),
                    );
                }
                let r = p
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::File::create_new(&p).map(drop));
                match r {
                    Ok(()) => {
                        self.mark_own(&p);
                        self.tree.refresh();
                        let _ = self.project.send(ProjectCmd::Rescan);
                        self.open(&p, None);
                    }
                    Err(e) => self.say(
                        Level::Bad,
                        f!("Oluşturulamadı: {}", "Could not create: {}", io_text(&e)),
                    ),
                }
            }
            Ask::NewDir(d) => match std::fs::create_dir_all(full(self, &d)) {
                Ok(()) => self.tree.refresh(),
                Err(e) => self
                    .say(Level::Bad, f!("Oluşturulamadı: {}", "Could not create: {}", io_text(&e))),
            },
            Ask::RenamePath(old) => {
                let new = full(self, old.parent().unwrap_or(&self.root.clone()));
                if new == old {
                    return;
                }
                if new.exists() {
                    return self.say(
                        Level::Bad,
                        s!("Bu ad zaten kullanılıyor", "This name is already in use"),
                    );
                }
                self.mark_own(&old);
                self.mark_own(&new);
                let r = new
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::rename(&old, &new));
                if let Err(e) = r {
                    return self.say(
                        Level::Bad,
                        f!("Adlandırılamadı: {}", "Could not rename: {}", io_text(&e)),
                    );
                }
                for i in 0..self.docs.len() {
                    let d = &mut self.docs[i];
                    let Some(p) = d.d.path.clone().filter(|p| p.starts_with(&old)) else {
                        continue;
                    };
                    let rest = p.strip_prefix(&old).unwrap();
                    let np = if rest.as_os_str().is_empty() { new.clone() } else { new.join(rest) };
                    d.d.remove_recovery();
                    self.set_path(i, np);
                }
                self.tree.refresh();
                let _ = self.project.send(ProjectCmd::Rescan);
                self.refresh_git();
            }
            Ask::RenameSymbol => {
                self.lsp_ask(Req2::Rename, t.into());
            }
        }
    }

    /// Belgenin yolunu değiştirir ve bağlı kayıtları yeniler.
    fn set_path(&mut self, i: usize, p: PathBuf) {
        let d = &mut self.docs[i];
        if let Some(o) = &d.d.path {
            for c in self.lsp.values_mut() {
                c.close(o);
            }
        }
        d.d.path = Some(p);
        d.lsp_at = 0;
        let id = d.d.id;
        self.refresh_syntax(id);
        self.load_base(id);
        self.lsp_open(id);
    }

    /// Sözdizimini yoldan yeniden bulur ve belgeyi baştan renklendirir.
    pub fn refresh_syntax(&mut self, id: u64) {
        let Some(d) = self.docs.iter_mut().find(|d| d.d.id == id) else { return };
        if d.d.buffer.rope().len_bytes() > syntax::MAX_BYTES {
            return;
        }
        let text = d.d.buffer.text();
        d.syntax = syntax::syntax_of(d.d.path.as_deref(), &text).map(|s| s.name.as_str());
        if let Some(s) = d.syntax {
            let view = 0..d.hl_view.end.max(80);
            self.high.send(Req::Update {
                doc: id,
                version: d.d.buffer.version(),
                rope: d.d.buffer.rope().clone(),
                syntax: s,
                from: 0,
                view,
            });
        }
    }

    /// Belgeyi yeni yola kaydeder.
    pub fn save_as(&mut self, id: u64, p: PathBuf, close: bool) {
        let Some(i) = self.docs.iter().position(|d| d.d.id == id) else { return };
        let d = &mut self.docs[i];
        d.d.remove_recovery();
        let old = d.d.path.clone();
        d.d.path = Some(p.clone());
        let ro = std::mem::take(&mut d.d.read_only);
        if ro {
            // Çözülemeyen kodlama yeni dosyada UTF-8 olur; asıl dosyaya dokunulmaz.
            d.d.encoding = crate::document::Encoding::Utf8 { bom: false };
        }
        if self.save(id, true) {
            if let Some(i) = self.docs.iter().position(|d| d.d.id == id) {
                self.set_path(i, p);
            }
            self.tree.refresh();
            let _ = self.project.send(ProjectCmd::Rescan);
            if close {
                self.remove_doc(id);
            }
        } else if let Some(d) = self.doc_mut(id) {
            d.d.path = old;
            d.d.read_only = ro;
        }
    }

    /// Satır ve sütuna gider; ikisi de birden başlar.
    pub fn goto_line(&mut self, l: usize, c: usize) {
        self.remember();
        if let Some(d) = self.current_doc() {
            let p = d.d.buffer.pos_at(l.saturating_sub(1), c.saturating_sub(1));
            d.d.buffer.set_caret(p, false);
            self.panes[self.pane].follow = true;
            self.focus = Focus::Editor;
        }
    }

    /// Sekmede yazan ad; aynı adlı iki dosyada klasör de görünür.
    pub fn tab_title(&self, pane: usize, i: usize) -> String {
        match &self.panes[pane].tabs[i] {
            Tab::Doc { id, .. } => self.doc(*id).map_or(String::new(), |d| {
                let n = d.d.name();
                // Aynı adlı iki dosya klasörüyle ayırt edilir.
                let twin = self.docs.iter().filter(|o| o.d.name() == n).count() > 1;
                let dir =
                    d.d.path
                        .as_ref()
                        .and_then(|p| p.parent()?.file_name())
                        .map(|d| d.to_string_lossy().into_owned());
                match dir {
                    Some(d) if twin => format!("{d}/{n}"),
                    _ => n,
                }
            }),
            Tab::Preview { id, .. } => {
                format!("◫ {}", self.doc(*id).map_or(String::new(), |d| d.d.name()))
            }
            Tab::View(v) => v.title.clone(),
            Tab::Image(p, _) => format!("▣ {}", shell::name(p)),
            Tab::Hex(h) => format!("▦ {}", shell::name(&h.f.path)),
            Tab::Graph => s!("Graf", "Graph").into(),
        }
    }

    /// Kısayollar ve yardım sayfasını açar.
    fn help(&mut self) {
        use unicode_width::UnicodeWidthStr;
        // Çince ve Japonca harfler iki hücre kaplar; hiza karakter sayısıyla değil genişlikle yapılır.
        let pad =
            |s: &str, w: usize| format!("{s}{}", " ".repeat(w.saturating_sub(s.width()).max(1)));
        let mut s = format!(
            "{}\n\n{}\n{}\n",
            s!("yont kısayolları", "yont shortcuts"),
            s!(
                "Tuşlar ayar dosyasından değişir (Dosya → Ayar dosyasını aç).",
                "Keys can be changed in the settings file (File → Open settings file)."
            ),
            s!(
                "Sağdaki ad, ayarda yazılan komut adıdır.",
                "The name on the right is the command name used there."
            )
        );
        let mut group = "";
        for c in Command::ALL {
            let (g, t) = c.parts();
            if g != group {
                group = g;
                s.push_str(&format!("\n{g}\n"));
            }
            let name = c.name();
            s.push_str(&format!("  {}{}{name}\n", pad(self.keys.label(*c), 18), pad(t, 44)));
        }
        s.push_str(&format!("\n{}\n", s!("Fare", "Mouse")));
        for (k, t) in [
            (
                s!("Tıkla", "Click"),
                s!(
                    "İmleci taşı, çift tık kelime, üç tık satır seçer",
                    "Move the cursor; double click selects a word, triple click a line"
                ),
            ),
            (s!("Alt+tık", "Alt+click"), s!("Yeni imleç ekler", "Add a cursor")),
            (
                s!("Ctrl+tık", "Ctrl+click"),
                s!("Tanıma veya bağlantıya gider", "Go to definition or link"),
            ),
            (s!("Sağ tık", "Right click"), s!("Menü açar", "Open a menu")),
            (s!("Orta tık", "Middle click"), s!("Sekmeyi kapatır", "Close the tab")),
            (
                s!("Shift+sürükle", "Shift+drag"),
                s!("Terminalde metin seçer ve kopyalar", "Select and copy text in the terminal"),
            ),
        ] {
            s.push_str(&format!("  {}{t}\n", pad(k, 18)));
        }
        let v = Viewer::text(s!("Yardım", "Help").into(), &s, &self.theme);
        self.show_viewer(v);
        self.focus = Focus::Editor;
    }
}

/// Adresi veya dosyayı sistemin varsayılan programında açar.
pub fn launch(what: &std::ffi::OsStr) -> std::io::Result<()> {
    let cmd = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "android") {
        "termux-open"
    } else {
        "xdg-open"
    };
    let null = std::process::Stdio::null;
    let mut c = std::process::Command::new(cmd)
        .arg(what)
        .stdin(null())
        .stdout(null())
        .stderr(null())
        .spawn()?;
    std::thread::spawn(move || c.wait());
    Ok(())
}

/// Sunucunun UTF-16 konumlarını metindeki aralığa çevirir.
fn lsp_range(b: &Buffer, s: Pos, e: Pos) -> Range<usize> {
    let at = |p: Pos| {
        if p.line >= b.len_lines() {
            return b.rope().len_chars();
        }
        b.pos_at(p.line, lsp::from_utf16(&b.line(p.line), p.utf16))
    };
    let s = at(s);
    s..at(e).max(s)
}
