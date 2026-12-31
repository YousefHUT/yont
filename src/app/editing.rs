//! Metin düzenleme: yazma, düzenleme komutları, girinti ve tablo.

use super::editor_view;
use super::overlay::{Item, Overlay, Picker};
use super::*;
use crate::lsp::Ask as Req2;
use crate::markdown;
use crate::text::{Indent, Motion, indent, words};
use crate::{f, s};

impl App {
    /// Editöre giden düzenleme ve imleç komutları.
    pub(super) fn edit(&mut self, c: Command) {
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

    /// Seçimin, seçim yoksa dosyanın girintisini yeniden kurar.
    pub(super) fn restructure(&mut self) {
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
    pub(super) fn indent_menu(&mut self) {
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
    pub(super) fn align_table(&mut self) {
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
}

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
pub(super) fn comment_token(ext: &str) -> &'static str {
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
