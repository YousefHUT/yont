//! Komutların ve tıklamaların yaptığı işler.

use super::editing::comment_token;
use super::overlay::{Ask, Item, Overlay, Picker};
use super::viewer::{Source, Viewer};
use super::*;
use crate::document::io_text;
use crate::lsp::Ask as Req2;
use crate::markdown;
use crate::{f, s};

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
                    self.save_soon(id);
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
            C::AddNote => self.prompt(
                s!("Yeni notun adı", "Name of the new note"),
                "",
                Ask::NoteName,
                s!(
                    "Örnek bir not oluşturulup düzenlemeye açılır",
                    "An example note is created and opened for editing"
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
            C::Ssh => self.ssh_menu(),
            C::Private => self.private_toggle(),
            C::BlankSession => self.act(Act::BlankSession(None)),
            C::OpenSession => self.session_menu(),
            C::Settings => self.settings_open(),
            C::Docker => self.docker_do(docker::Do::Open),
            C::Ports => self.docker_do(docker::Do::Ports),
            C::TextTools => self.text_tools(),
            C::FilterTree => self.filter_open(),
            C::FileUndo => self.file_undo(),
            C::RenameSession => {
                if let Some(n) = self.session.clone() {
                    self.act(Act::AskRenameSession(n));
                }
            }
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

    // ---- giriş kutuları ----

    /// Klavyenin gittiği tek satırlık alan.
    pub fn field(&mut self) -> Option<&mut Buffer> {
        match &mut self.overlay {
            Some(Overlay::Pick(p)) => return Some(&mut p.query),
            Some(Overlay::Prompt(p)) => return Some(&mut p.input),
            Some(Overlay::Confirm(_) | Overlay::Note(_) | Overlay::Settings(_)) => return None,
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
        if self.focus == Focus::Sidebar && self.panel == Panel::Files && self.filer.filter.is_some()
        {
            return self.filter_edit(|q| q.push_str(s.lines().next().unwrap_or("")));
        }
        if self.focus == Focus::Editor
            && let Some(Tab::View(v)) = self.tab_mut()
        {
            return v.search(|q| q.push_str(s.lines().next().unwrap_or("")));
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
        // Klasörsüz pencerede terminal, açık dosyanın yanında başlar.
        let dir = self
            .current_path()
            .filter(|_| self.empty)
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.root.clone());
        self.spawn_terminal(cmd, &dir);
    }

    /// Terminali verilen klasörde açar.
    pub fn terminal_in(&mut self, dir: &Path) {
        self.spawn_terminal(None, dir);
        self.focus = Focus::Terminal;
    }

    /// Kabuğu klasörde başlatır; `cmd` varsa yazar.
    fn spawn_terminal(&mut self, cmd: Option<&str>, dir: &Path) {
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
        match Terminal::spawn(id, &shell, &[], dir, &self.python_vars(), size, self.tx.clone()) {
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
            Act::NoteDelete => self.note_delete(),
            Act::SettingsGroup(i) => self.settings_group(i),
            Act::SettingsRow(i, by) => self.settings_row(i, by),
            Act::Docker(d) => self.docker_do(d),
            Act::TextTool(id) => self.text_tool(id),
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
                self.show_text();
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
                let how = if self.no_trash(&p) {
                    s!(
                        "kalıcı olarak silinsin mi?\nOrada çöp kutusu yok, geri alınamaz.",
                        "will be deleted permanently. Continue?\nThere is no trash there, so it cannot be undone."
                    )
                } else {
                    s!("çöp kutusuna taşınsın mı?", "will move to the trash. Continue?")
                };
                let back = if crate::notes::replaces(&p) {
                    s!("\nyont'un kendi notu geri gelir.", "\nYont's own note comes back.")
                } else {
                    ""
                };
                self.confirm(
                    format!("{} {what} {how}{back}", self.rel(&p)),
                    vec![
                        (s!("Vazgeç", "Cancel"), Act::None),
                        (s!("Sil", "Delete"), Act::Delete(p)),
                    ],
                );
            }
            Act::Delete(p) => self.delete(&p),
            Act::FilterClose => self.filter_close(),
            Act::FileClip(cut) => self.file_clip(cut),
            Act::FilePaste(dir) => self.file_paste(dir),
            Act::FileDuplicate => self.file_duplicate(),
            Act::Transfer(v, dir, cut, c) => self.transfer(v, dir, cut, c),
            Act::AskDeletePicked => self.ask_delete_picked(),
            Act::DeleteAll(v) => {
                v.iter().for_each(|p| self.delete(p));
                self.unmark();
            }
            Act::TerminalIn(d) => self.terminal_in(&d),
            Act::ShowFolder(d) => self.open_external(&d),
            Act::OpenBeside(p) => {
                if self.panes.len() > 1 {
                    self.pane = 1 - self.pane.min(1);
                } else {
                    self.panes.push(Pane { follow: true, ..Default::default() });
                    self.pane = 1;
                }
                let back = self.pane;
                if self.open(&p, None) && self.panes[back].tabs.is_empty() {
                    // Dosya öbür bölmede zaten açıktı; burada da sekmesi olur.
                    let id = self.current();
                    self.pane = back;
                    self.panes[back].tabs.extend(id.map(Tab::doc));
                }
                self.tidy_panes();
            }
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
            Act::SshHost(h) => self.ssh_host(h),
            Act::SshAsk(h) => self.ssh_ask(h),
            Act::SshForget(h, how) => self.ssh_forget(h, how),
            Act::AskWipe(p) => self.wipe_ask(p),
            Act::Wipe(p) => self.wipe(p),
            Act::SshMount(h, d) => self.ssh_mount(h, d),
            Act::SshMode(h, m) => self.ssh_mode(h, m),
            Act::SshBrowse(h, d) => self.ssh_browse(h, d),
            Act::SshOpen(h, d) => self.ssh_open(h, d),
            Act::SshLogin(h) => self.ssh_again(h),
            Act::SshInstall(h, d, how) => self.ssh_install(h, d, how),
            Act::ViewClose(stop) => self.view_close(stop),
            Act::AddSpace(p) if crate::remote::parse(&p).is_some() => self.ssh_reopen(&p),
            Act::AddSpace(p) => {
                self.request = Some(SpaceReq::Add(p.canonicalize().map(strip_unc).unwrap_or(p)))
            }
            Act::SwitchSpace(id) => self.request = Some(SpaceReq::Switch(id)),
            Act::CloseSpace(id) => self.request = Some(SpaceReq::Close(id)),
            Act::OpenSession(n, how) => self.request = Some(SpaceReq::OpenSession(n, how)),
            Act::SaveSession(n, over) => self.request = Some(SpaceReq::SaveSession(n, over)),
            Act::DeleteSession(n) => self.request = Some(SpaceReq::DeleteSession(n)),
            Act::BlankSession(how) => self.request = Some(SpaceReq::BlankSession(how)),
            Act::AskNewSession => self.prompt(
                s!("Yeni oturum", "New session"),
                "",
                Ask::NewSession,
                s!("Şimdiki oturum olduğu gibi saklanır", "The current session is kept as it is"),
            ),
            Act::NewSession(n, keep) => self.request = Some(SpaceReq::NewSession(n, keep)),
            Act::AskRenameSession(n) => self.prompt(
                s!("Oturumun yeni adı", "New session name"),
                &n.clone(),
                Ask::RenameSession(n),
                "",
            ),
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
            Ask::NoteName => self.new_note(t),
            Ask::Setting(n) => {
                let v = toml::Value::String(t.into()).to_string();
                self.setting_write(&[n, "kabuk"], (!t.is_empty()).then_some(v.as_str()));
                self.settings_at(n);
            }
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
            Ask::NewSession => self.act(Act::NewSession(t.into(), None)),
            Ask::RenameSession(n) => {
                self.request = Some(SpaceReq::RenameSession(n, t.into()));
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
                self.relocate(&old, &new);
                self.unmark();
                self.files_changed();
                if let Some(i) = self.tree.reveal(&new) {
                    let l = self.lists.entry(Panel::Files).or_default();
                    (l.sel, l.follow) = (i, true);
                }
                self.renamed(old, new);
            }
            Ask::RenameSymbol => {
                self.lsp_ask(Req2::Rename, t.into());
            }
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
                "Tuşlar ayarlardan değişir (Dosya → Ayarlar → Kısayollar).",
                "Keys can be changed in the settings (File → Settings → Shortcuts)."
            ),
            s!(
                "Sağdaki ad, ayarda yazılan komut adıdır.",
                "The name on the right is the command name used there."
            )
        );
        // Grup adı bir kez yazar; gruplar komut listesindeki ilk yerlerine göre sıralanır.
        let mut groups: Vec<&str> = Vec::new();
        for c in Command::ALL {
            let g = c.parts().0;
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        for g in groups {
            s.push_str(&format!("\n{g}\n"));
            for c in Command::ALL.iter().filter(|c| c.parts().0 == g) {
                let (name, t) = (c.name(), c.parts().1);
                s.push_str(&format!("  {}{}{name}\n", pad(self.keys.label(*c), 18), pad(t, 44)));
            }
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
        let v = Viewer::text(s!("Yardım", "Help").into(), &s, &self.theme).filtered();
        self.show_viewer(v);
        self.focus = Focus::Editor;
    }
}
