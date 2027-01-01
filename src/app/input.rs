//! Klavye ve fare.

use super::editing::edit_command;
use super::editor_view;
use super::overlay::{Item, Kind, Overlay};
use super::viewer::Source;
use super::*;
use crate::s;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

/// Süren fare sürüklemesi.
#[derive(Debug, Clone)]
pub enum Drag {
    /// Metin seçimi; kelime kipinde ilk kelimenin aralığı tutulur.
    Text(usize, Option<Range<usize>>),
    /// Satır numarasından satır seçimi: (bölme, ilk satır).
    Lines(usize, usize),
    /// Kaydırma çubuğu: (bölme, çubuğun alanı).
    Scrollbar(usize, Rect),
    /// Minimap: bölme.
    Minimap(usize),
    /// Kenar panelinin genişliği.
    SplitX,
    /// Alt panelin yüksekliği.
    SplitY,
    /// Terminal; `true` ise metin seçiliyor, `false` ise olay programa gidiyor.
    Term(bool),
    /// Sekme: (bölme, sıra) ve basılan yer.
    Tab((usize, usize), (u16, u16)),
    /// Ağaçtaki dosyalar: basılan satır ve yerinden oynadı mı.
    Files(usize, bool),
}

/// Ok ve sayfa tuşlarının `h` satırlık alanı kaç satır kaydırdığı; başka tuşta 0.
fn rows_of(k: &KeyEvent, h: usize) -> isize {
    match k.code {
        KeyCode::Up => -1,
        KeyCode::Down => 1,
        KeyCode::PageUp => 1 - h as isize,
        KeyCode::PageDown | KeyCode::Char(' ') => h as isize - 1,
        KeyCode::Home => isize::MIN / 2,
        KeyCode::End => isize::MAX / 2,
        _ => 0,
    }
}

impl App {
    /// Terminalden gelen olayı işler.
    pub fn input(&mut self, e: Event) {
        if self.view_input(&e) {
            return;
        }
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.key(k),
            Event::Mouse(m) => self.mouse(m),
            Event::Paste(s) => self.paste(&s),
            Event::Resize(w, h) => {
                self.size = (w, h);
                self.panes.iter_mut().for_each(|p| p.follow = true);
            }
            _ => {}
        }
    }

    /// Tuşu sırayla kutuya, terminale, giriş alanına, panele ve editöre verir.
    fn key(&mut self, mut k: KeyEvent) {
        // Eski terminalde düz Backspace Ctrl+H olarak gelir.
        if self.cfg.legacy_backspace
            && k.code == KeyCode::Char('h')
            && k.modifiers == KeyModifiers::CONTROL
        {
            k = KeyEvent::from(KeyCode::Backspace);
        }
        let Some(cmd) = self.debug_keys(&k, self.keys.lookup(&k)) else { return };
        if self.overlay.is_some() {
            return self.overlay_key(k, cmd);
        }
        if self.focus == Focus::Terminal {
            if self.terms.is_empty() {
                self.focus = Focus::Editor;
            } else {
                // Terminalde yalnızca paneli kapatma ve odak tuşu yont'undur.
                return match cmd {
                    Some(c @ (Command::Terminal | Command::FocusNext)) => self.run(c),
                    // Program durmuşken tuş okuyamaz; ilerletme tuşları terminaldeyken de çalışır.
                    Some(
                        c @ (Command::DebugContinue
                        | Command::DebugStop
                        | Command::StepOver
                        | Command::StepIn
                        | Command::StepOut),
                    ) if self.debug_stopped() => self.run(c),
                    // Biten çalıştırmada Enter yeniden başlatır, Esc editöre döner.
                    _ if self.terms[self.term].exited => match k.code {
                        KeyCode::Enter if self.running.as_ref().is_some_and(|r| r.debug) => {
                            self.debug_button()
                        }
                        KeyCode::Enter => self.run_button(),
                        KeyCode::Esc => self.focus = Focus::Editor,
                        _ => {}
                    },
                    _ => self.terms[self.term].key(&k),
                };
            }
        }
        let k = self.vim_arrows(k);
        // Kapanan açıklama kutusu Vim'in Esc'ini yutmaz.
        if self.vim_on() && self.focus == Focus::Editor {
            self.hover = None;
        }
        if self.focus == Focus::Editor && self.completion.is_none() && self.peek_key(&k) {
            return;
        }
        if self.vim_key(&k) {
            return;
        }
        if self.hover.is_some() && k.code == KeyCode::Esc {
            self.hover = None;
            return;
        }
        if self.focus == Focus::Editor && self.completion.is_some() && self.completion_key(&k) {
            return;
        }
        if self.field().is_some() && self.field_key(k, cmd) {
            return;
        }
        if self.focus == Focus::Sidebar && self.list_key(&k, cmd) {
            return;
        }
        if self.focus == Focus::Editor && !self.editing() && self.viewer_key(&k, cmd) {
            return;
        }
        if let Some(c) = cmd {
            // Yan menüdeyken düzenleme ve imleç tuşları açık dosyaya gitmez.
            let edits = matches!(
                c.title_en().0,
                "Edit" | "Cursor" | "Select" | "Multi-cursor" | "Markdown"
            );
            if self.focus == Focus::Sidebar && edits && c != Command::Escape {
                return;
            }
            return self.run(c);
        }
        // Windows'ta AltGr, Ctrl+Alt olarak gelir; `@ { [` böyle yazılır.
        let altgr = k.modifiers.contains(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if let KeyCode::Char(c) = k.code
            && (altgr || !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT))
            && self.focus == Focus::Editor
        {
            if self.tab().is_none() {
                self.new_tab();
            }
            self.type_char(c);
        }
    }

    /// Tamamlama listesi açıkken gelen tuşlar.
    fn completion_key(&mut self, k: &KeyEvent) -> bool {
        let Some(c) = &mut self.completion else { return false };
        let n = c.shown.len();
        match k.code {
            KeyCode::Up => c.sel = (c.sel + n - 1) % n,
            KeyCode::Down => c.sel = (c.sel + 1) % n,
            KeyCode::PageUp => c.sel = c.sel.saturating_sub(8),
            KeyCode::PageDown => c.sel = (c.sel + 8).min(n - 1),
            KeyCode::Enter | KeyCode::Tab if k.modifiers.is_empty() => {
                let i = c.sel;
                self.accept_completion(i);
            }
            KeyCode::Esc => self.completion = None,
            _ => return false,
        }
        true
    }

    /// Tek satırlık giriş alanına giden tuşlar. İşlenmeyen tuş genel komut olarak sürer.
    fn field_key(&mut self, k: KeyEvent, cmd: Option<Command>) -> bool {
        let find = self.focus == Focus::Editor && self.overlay.is_none();
        let search = self.focus == Focus::Sidebar && self.search_focus;
        let commit = self.focus == Focus::Sidebar && self.commit_focus && !search;
        if self.overlay.is_none() {
            let alt = k.modifiers == KeyModifiers::ALT;
            match k.code {
                KeyCode::Char('c') if alt && !commit => {
                    self.act(Act::ToggleCase);
                    return true;
                }
                KeyCode::Char('r') if alt && !commit => {
                    self.act(Act::ToggleRegex);
                    return true;
                }
                KeyCode::Char('a') if alt && find => {
                    self.replace_all();
                    return true;
                }
                KeyCode::Char('a') if alt && search => {
                    self.act(Act::AskProjectReplace);
                    return true;
                }
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Down | KeyCode::Up if find => {
                    if let Some(f) = &mut self.find
                        && f.with_replace
                    {
                        f.field = 1 - f.field;
                    }
                    return true;
                }
                KeyCode::Tab if search && self.search.field == 0 => {
                    self.search.field = 1;
                    return true;
                }
                KeyCode::BackTab if search && self.search.field == 1 => {
                    self.search.field = 0;
                    return true;
                }
                KeyCode::BackTab if search || commit => {
                    self.next_panel(false);
                    return true;
                }
                KeyCode::Tab if search && self.rows(Panel::Search).is_empty() => {
                    self.next_panel(true);
                    return true;
                }
                KeyCode::Down | KeyCode::Tab if search || commit => {
                    (self.search_focus, self.commit_focus) = (false, false);
                    return true;
                }
                KeyCode::Enter if commit => {
                    // Shift/Alt+Enter mesaja satır ekler.
                    if k.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) {
                        self.commit.insert("\n")
                    } else {
                        self.commit_now()
                    }
                    return true;
                }
                KeyCode::Enter if search => {
                    if self.search.field == 1 {
                        self.act(Act::AskProjectReplace)
                    } else {
                        self.search_focus = false
                    }
                    return true;
                }
                KeyCode::Enter if find => {
                    let replace = self.find.as_ref().is_some_and(|f| f.field == 1);
                    if replace {
                        self.replace_one()
                    } else if self.vim_on() {
                        self.vim_find_done()
                    } else {
                        self.find_step(!k.modifiers.contains(KeyModifiers::SHIFT))
                    }
                    return true;
                }
                _ => {}
            }
        }
        let Some(b) = self.field() else { return false };
        let v = b.version();
        let handled = match cmd {
            Some(c) => edit_command(b, c, 1, false, true),
            None => match k.code {
                KeyCode::Char(c)
                    if !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    b.insert(&c.to_string());
                    true
                }
                _ => false,
            },
        };
        if self.field().is_some_and(|b| b.version() != v) {
            self.field_changed();
        }
        // Panoya dokunan komutlar alanın kendisinde çalışır.
        if !handled && matches!(cmd, Some(Command::Copy | Command::Cut | Command::Paste)) {
            self.run(cmd.unwrap());
            if cmd == Some(Command::Cut) {
                self.field_changed();
            }
            return true;
        }
        // Metin değiştiren diğer komutlar arama alanındayken belgeye gitmez.
        handled || self.overlay.is_some() || cmd.is_some_and(|c| c.title_en().0 == "Edit")
    }

    /// Açık kutudaki tuşlar: liste, soru ya da giriş.
    fn overlay_key(&mut self, k: KeyEvent, cmd: Option<Command>) {
        match &mut self.overlay {
            Some(Overlay::Confirm(c)) => {
                let n = c.buttons.len();
                match k.code {
                    KeyCode::Left | KeyCode::Up | KeyCode::BackTab => c.sel = (c.sel + n - 1) % n,
                    KeyCode::Right | KeyCode::Down | KeyCode::Tab => c.sel = (c.sel + 1) % n,
                    KeyCode::Enter => {
                        let a = c.buttons[c.sel].1.clone();
                        self.overlay = None;
                        self.act(a);
                    }
                    KeyCode::Esc => self.overlay = None,
                    _ => {}
                }
            }
            Some(Overlay::Pick(p)) => {
                let n = p.shown.len();
                let menu = p.menu;
                match k.code {
                    KeyCode::Esc => self.cancel_overlay(),
                    KeyCode::Up if n > 0 => p.step(false),
                    KeyCode::Down if n > 0 => p.step(true),
                    KeyCode::PageUp => p.sel = p.sel.saturating_sub(10),
                    KeyCode::PageDown => p.sel = (p.sel + 10).min(n.saturating_sub(1)),
                    KeyCode::Enter => return self.pick(None),
                    KeyCode::Delete if p.kind == Kind::Manage => {
                        if let Some((Item { act: Act::ManageItem(p), .. }, _)) = p.shown.get(p.sel)
                        {
                            let p = p.clone();
                            return self.act(Act::AskDelete(p));
                        }
                    }
                    KeyCode::F(2) | KeyCode::Delete if p.kind == Kind::Hosts => {
                        if let Some((Item { act: Act::SshHost(h), .. }, _)) = p.shown.get(p.sel) {
                            let h = h.clone();
                            return self.act(match k.code {
                                KeyCode::Delete => Act::SshForget(h, None),
                                _ => Act::SshAsk(h),
                            });
                        }
                    }
                    KeyCode::F(2) if p.kind == Kind::Sessions => {
                        if let Some((Item { act: Act::OpenSession(n, _), .. }, _)) =
                            p.shown.get(p.sel)
                        {
                            let n = n.clone();
                            return self.act(Act::AskRenameSession(n));
                        }
                    }
                    KeyCode::Delete if p.kind == Kind::Sessions => {
                        if let Some((Item { act: Act::OpenSession(n, _), .. }, _)) =
                            p.shown.get(p.sel)
                        {
                            let n = n.clone();
                            return self.act(Act::AskDeleteSession(n));
                        }
                    }
                    KeyCode::Left if menu.is_some() => {
                        let n = super::menus::titles().len();
                        self.open_menu((menu.unwrap() + n - 1) % n)
                    }
                    KeyCode::Right if menu.is_some() => {
                        let n = super::menus::titles().len();
                        self.open_menu((menu.unwrap() + 1) % n)
                    }
                    // Aynı tuş açık listede sonraki satıra geçer.
                    _ if cmd == Some(Command::FindFile) && n > 0 => p.step(true),
                    _ if cmd == Some(Command::Menu) => self.cancel_overlay(),
                    _ => {
                        self.field_key(k, cmd);
                    }
                }
                self.try_theme();
            }
            Some(Overlay::Note(_)) => self.note_key(k, cmd),
            Some(Overlay::Settings(_)) => self.settings_key(k, cmd),
            Some(Overlay::Prompt(_)) => match k.code {
                KeyCode::Esc => self.overlay = None,
                KeyCode::Enter => {
                    if let Some(Overlay::Prompt(p)) = self.overlay.take() {
                        self.answer(p.ask, &p.input.text());
                    }
                }
                _ => {
                    self.field_key(k, cmd);
                }
            },
            None => {}
        }
    }

    /// Listede seçili (ya da tıklanan) satırı çalıştırır.
    pub fn pick(&mut self, i: Option<usize>) {
        let Some(Overlay::Pick(p)) = self.overlay.take() else { return };
        let q = p.query.text();
        if p.kind == Kind::Files
            && let Some(n) = q.strip_prefix(':')
        {
            return self.answer(super::overlay::Ask::Line, n);
        }
        if let Some((it, _)) = p.shown.get(i.unwrap_or(p.sel)) {
            if it.label == super::menus::SEPARATOR {
                self.overlay = Some(Overlay::Pick(p));
                return;
            }
            self.act(it.act.clone());
        }
    }

    /// Kenar panelindeki listede gezinme; işlenmeyen tuşta `false`.
    fn list_key(&mut self, k: &KeyEvent, cmd: Option<Command>) -> bool {
        match k.code {
            KeyCode::Tab if k.modifiers.is_empty() => return self.next_panel(true),
            KeyCode::BackTab => return self.next_panel(false),
            KeyCode::Tab if k.modifiers == KeyModifiers::SHIFT => return self.next_panel(false),
            KeyCode::Menu => return self.list_menu(),
            KeyCode::F(10) if k.modifiers == KeyModifiers::SHIFT => return self.list_menu(),
            _ => {}
        }
        if self.space_sel.is_some() && k.modifiers.is_empty() {
            return self.space_key(k);
        }
        let rows = self.rows(self.panel);
        let n = rows.len();
        let panel = self.panel;
        let has_bar = panel == Panel::Files && !self.empty;
        let l = self.lists.entry(panel).or_default();
        l.sel = l.sel.min(n.saturating_sub(1));
        let page = l.height.max(2) - 1;
        let step = |l: &mut ListState, down: bool, k: usize| {
            for _ in 0..k {
                let mut s = l.sel;
                // Başlık ve açıklama satırları atlanır.
                while let Some(x) = if down { (s + 1 < n).then(|| s + 1) } else { s.checked_sub(1) }
                {
                    s = x;
                    if rows[s].act.is_some() || !rows[s].right.is_empty() {
                        l.sel = s;
                        break;
                    }
                }
            }
            l.follow = true;
        };
        if panel == Panel::Files && !self.empty && self.file_key(k, cmd) {
            return true;
        }
        let l = self.lists.entry(panel).or_default();
        if !k.modifiers.is_empty() {
            return false;
        }
        // Satırdaki basılabilen düğmeler; yalnızca yazı olanlar atlanır.
        let buttons: Vec<&Act> = rows
            .get(l.sel)
            .map(|r| r.right.iter().map(|b| &b.2).filter(|a| **a != Act::None).collect())
            .unwrap_or_default();
        l.button = l.button.filter(|_| !buttons.is_empty()).map(|b| b.min(buttons.len() - 1));
        match (k.code, l.button) {
            (KeyCode::Right, None) if !buttons.is_empty() && panel != Panel::Files => {
                l.button = Some(0);
                return true;
            }
            (KeyCode::Right, Some(b)) => {
                l.button = Some((b + 1).min(buttons.len() - 1));
                return true;
            }
            (KeyCode::Left | KeyCode::Esc, Some(b)) => {
                l.button = b.checked_sub(1).filter(|_| k.code == KeyCode::Left);
                return true;
            }
            (KeyCode::Enter, Some(b)) => {
                let a = buttons[b].clone();
                self.act(a);
                return true;
            }
            (KeyCode::Up | KeyCode::Down, _) => l.button = None,
            _ => {}
        }
        match k.code {
            KeyCode::Up => {
                if l.sel == 0
                    || !rows[..l.sel].iter().any(|r| r.act.is_some() || !r.right.is_empty())
                {
                    self.search_focus = panel == Panel::Search;
                    self.commit_focus = panel == Panel::Git;
                    if has_bar {
                        self.space_sel = Some((self.spaces.len(), 0));
                    }
                } else {
                    step(l, false, 1);
                }
            }
            KeyCode::Down => step(l, true, 1),
            KeyCode::PageUp => step(l, false, page),
            KeyCode::PageDown => step(l, true, page),
            KeyCode::Home => step(l, false, n),
            KeyCode::End => step(l, true, n),
            KeyCode::Enter => {
                if let Some(r) = rows.get(l.sel)
                    && let Some(a) = r.act.clone().or_else(|| r.right.first().map(|r| r.2.clone()))
                {
                    self.act(a);
                }
            }
            KeyCode::Char(' ') if panel != Panel::Outline => {
                if let Some(a) = rows.get(l.sel).and_then(|r| r.alt.clone().or(r.act.clone())) {
                    self.act(a);
                }
            }
            KeyCode::Delete => {
                if let Some(a) = rows.get(l.sel).and_then(|r| r.del.clone()) {
                    self.act(a);
                }
            }
            KeyCode::Right if panel == Panel::Files && self.folded => self.folded = false,
            KeyCode::Right | KeyCode::Left if panel == Panel::Files => {
                let want = k.code == KeyCode::Right;
                if let Some(r) = self.tree.rows.get(l.sel).cloned() {
                    if r.dir && r.open != want {
                        self.tree.toggle(&r.path);
                    } else if !want
                        && let Some(i) =
                            self.tree.rows[..l.sel].iter().rposition(|x| x.depth < r.depth)
                    {
                        (l.sel, l.follow) = (i, true);
                    }
                }
            }
            KeyCode::Left if panel == Panel::Graph => self.act(Act::GraphBack),
            // Harfe basınca o harfle başlayan dosyaya gider.
            KeyCode::Char(c) if panel == Panel::Files && cmd.is_none() => {
                let c = c.to_lowercase().to_string();
                let m = |r: &crate::project::Row| r.name.to_lowercase().starts_with(&c);
                let rows = &self.tree.rows;
                if let Some(i) = rows
                    .iter()
                    .skip(l.sel + 1)
                    .position(m)
                    .map(|i| i + l.sel + 1)
                    .or_else(|| rows.iter().position(m))
                {
                    (l.sel, l.follow) = (i, true);
                }
            }
            KeyCode::Char(c) if panel == Panel::Outline => {
                self.outline_query.push(c);
                (l.sel, l.scroll) = (1, 0);
            }
            KeyCode::Backspace if panel == Panel::Outline => {
                self.outline_query.pop();
                (l.sel, l.scroll) = (1, 0);
            }
            KeyCode::Esc if panel == Panel::Outline && !self.outline_query.is_empty() => {
                self.outline_query.clear();
            }
            KeyCode::Char(_) => {}
            _ => return false,
        }
        true
    }

    /// Ağaçta satıra basma. Açma işi, sürükleme olabileceği için düğme bırakılınca yapılır.
    fn file_down(&mut self, b: MouseButton, i: usize, was: usize, mods: KeyModifiers) -> bool {
        let Some(p) = self.tree.rows.get(i).map(|r| r.path.clone()) else { return false };
        let marked = self.filer.marked.contains(&p);
        match b {
            MouseButton::Left if mods.contains(KeyModifiers::CONTROL) => self.mark_row(i),
            MouseButton::Left if mods.contains(KeyModifiers::SHIFT) => self.mark_range(was, i),
            MouseButton::Left => {
                // İşaretli satırdan sürükleyince hepsi birlikte gider.
                if !marked {
                    self.unmark();
                }
                self.drag = Some(Drag::Files(i, false));
            }
            MouseButton::Middle if p.is_file() => self.act(Act::OpenBeside(p)),
            _ => {
                if !marked {
                    self.unmark();
                }
                return false;
            }
        }
        true
    }

    /// Ağaçtaki dosya tuşları: pano, seçim, ad değiştirme, geri alma ve süzgeç.
    fn file_key(&mut self, k: &KeyEvent, cmd: Option<Command>) -> bool {
        let sel = self.lists.get(&Panel::Files).map_or(0, |l| l.sel);
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if self.filer.filter.is_some() {
            match k.code {
                KeyCode::Char(c) if plain => self.filter_edit(|q| q.push(c)),
                KeyCode::Backspace => self.filter_edit(|q| {
                    q.pop();
                }),
                KeyCode::Esc => self.filter_close(),
                _ => return self.file_command(k, cmd, sel),
            }
            return true;
        }
        self.file_command(k, cmd, sel)
    }

    /// Süzgeçten bağımsız dosya tuşları.
    fn file_command(&mut self, k: &KeyEvent, cmd: Option<Command>, sel: usize) -> bool {
        let shift = k.modifiers == KeyModifiers::SHIFT;
        match (k.code, cmd) {
            (_, Some(Command::Find)) | (KeyCode::Char('/'), None) => self.filter_open(),
            (_, Some(Command::Undo)) => self.file_undo(),
            (_, Some(Command::SelectAll)) => {
                self.filer.marked = self.tree.rows.iter().map(|r| r.path.clone()).collect();
            }
            (_, Some(Command::Cut)) => self.file_clip(true),
            (_, Some(Command::Copy)) => self.file_clip(false),
            (_, Some(Command::Paste)) => {
                let dir = self.new_dir();
                self.file_paste(dir);
            }
            (KeyCode::Char('d'), _) if k.modifiers == KeyModifiers::CONTROL => {
                self.file_duplicate()
            }
            (KeyCode::F(2), _) if k.modifiers.is_empty() => {
                if let Some(r) = self.tree.rows.get(sel) {
                    let p = r.path.clone();
                    self.act(Act::RenamePath(p));
                }
            }
            (KeyCode::Up | KeyCode::Down, _) if shift => {
                let n = self.tree.rows.len();
                let to = if k.code == KeyCode::Up { sel.saturating_sub(1) } else { sel + 1 };
                let to = to.min(n.saturating_sub(1));
                self.mark_range(sel, to);
                let l = self.lists.entry(Panel::Files).or_default();
                (l.sel, l.follow) = (to, true);
            }
            // Başka satıra geçince eski işaretler kalmaz; silme görünmeyen dosyaya uygulanmaz.
            (
                KeyCode::Up
                | KeyCode::Down
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::PageUp
                | KeyCode::PageDown,
                _,
            ) if k.modifiers.is_empty() => {
                self.unmark();
                return false;
            }
            (KeyCode::Delete, _) if k.modifiers.is_empty() => self.ask_delete_picked(),
            (KeyCode::Esc, _) if self.filer.clip.is_some() || !self.filer.marked.is_empty() => {
                self.unmark();
                self.filer.clip = None;
            }
            _ => return false,
        }
        true
    }

    /// Sıradaki ya da önceki panele geçer. Arama panelinde önce yazı alanı seçilir.
    fn next_panel(&mut self, forward: bool) -> bool {
        let n = PANELS.len();
        let i = PANELS.iter().position(|p| p.2 == self.panel).unwrap_or(0);
        let p = PANELS[(i + if forward { 1 } else { n - 1 }) % n].2;
        self.show_panel(p);
        if p == Panel::Search && (forward || self.rows(p).is_empty()) {
            self.search_focus = true;
            self.search.field = usize::from(!forward);
        }
        true
    }

    /// Seçili satırın sağ tık menüsünü klavyeyle açar.
    fn list_menu(&mut self) -> bool {
        let sel = self.lists.get(&self.panel).map_or(0, |l| l.sel);
        let spaces = self.space_sel.is_some();
        let row = self.rows(self.panel).into_iter().nth(sel).filter(|_| !spaces);
        let items = self.row_menu(&row.unwrap_or_default());
        let list =
            |h: &&(Rect, Hit)| if spaces { h.1 == Hit::List } else { h.1 == Hit::ListRow(sel) };
        let at = self.hits.iter().find(list).map(|h| (h.0.x + 4, h.0.y + u16::from(!spaces)));
        if let Some(at) = at.filter(|_| !items.is_empty()) {
            self.menu(at, items);
        }
        true
    }

    /// Proje çubuğu ya da çalışma alanı satırları seçiliyken gelen tuşlar.
    fn space_key(&mut self, k: &KeyEvent) -> bool {
        let n = self.spaces.len() + 1;
        let Some((i, col)) = self.space_sel.filter(|s| s.0 < n) else {
            self.space_sel = None;
            return true;
        };
        let id = i.checked_sub(1).map(|i| self.spaces[i].0);
        let acts = match id {
            Some(id) => self.space_acts(id),
            None => self.tree_bar().into_iter().map(|b| b.2).collect(),
        };
        self.space_sel = match k.code {
            KeyCode::Up => Some((i.saturating_sub(1), 0)),
            KeyCode::Down => (i + 1 < n).then_some((i + 1, 0)),
            KeyCode::Right => Some((i, (col + 1).min(acts.len() - 1))),
            KeyCode::Left => Some((i, col.saturating_sub(1))),
            KeyCode::Enter | KeyCode::Char(' ') => {
                self.act(acts[col.min(acts.len() - 1)].clone());
                return true;
            }
            KeyCode::Delete => {
                if let Some(id) = id {
                    self.act(Act::CloseSpace(id));
                }
                return true;
            }
            KeyCode::Esc => {
                self.space_sel = None;
                return false;
            }
            _ => return false,
        };
        true
    }

    /// Çalışma alanı satırının işleri: satırın kendisi, varsa `+`, sonra `×`.
    pub fn space_acts(&self, id: u64) -> Vec<Act> {
        if id == self.space {
            vec![Act::FoldTree, Act::Cmd(Command::AddWorkspace), Act::CloseSpace(id)]
        } else {
            vec![Act::SwitchSpace(id), Act::CloseSpace(id)]
        }
    }

    /// Tıklanmış yarım önizlemeyi kaydırır; başka bir tuş klavyeyi metne geri verir.
    fn peek_key(&mut self, k: &KeyEvent) -> bool {
        let p = &mut self.panes[self.pane];
        let h = p.peek.height as usize;
        let Some(Tab::Doc { peek, .. }) = p.tabs.get_mut(p.active).filter(|_| h > 0) else {
            return false;
        };
        if peek.mode != PeekMode::Half || !peek.held {
            return false;
        }
        let d = rows_of(k, h);
        peek.held = d != 0 && k.modifiers.is_empty() && k.code != KeyCode::Char(' ');
        if peek.held {
            peek.top = (peek.top as isize).saturating_add(d).max(0) as usize;
        }
        peek.held
    }

    /// Yazınca süzülen sayfanın süzgecine giden tuşlar.
    fn filter_key(&mut self, k: &KeyEvent, cmd: Option<Command>) -> bool {
        let Some(Tab::View(v)) = self.tab_mut() else { return false };
        let Some(f) = &v.filter else { return false };
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match k.code {
            _ if matches!(cmd, Some(Command::Find)) => {}
            KeyCode::Char(c) if plain => v.search(|q| q.push(c)),
            KeyCode::Backspace => v.search(|q| {
                q.pop();
            }),
            KeyCode::Esc if !f.query.is_empty() => v.search(String::clear),
            _ => return false,
        }
        true
    }

    /// Metin olmayan sekmelerdeki tuşlar; işlenmeyen tuşta `false`.
    fn viewer_key(&mut self, k: &KeyEvent, cmd: Option<Command>) -> bool {
        if self.filter_key(k, cmd) {
            return true;
        }
        let h = self.panes[self.pane].area.height.max(2) as usize;
        let d = rows_of(k, h);
        if matches!(self.tab(), Some(Tab::Graph)) {
            if !self.graph_started() && k.code == KeyCode::Enter {
                self.want_graph();
                return true;
            }
            let f = self.graph_file().unwrap_or_default();
            let (a, b) = self.graph.neighbors(&f);
            let n = a.len() + b.len();
            match k.code {
                KeyCode::Up | KeyCode::Down if n > 0 => {
                    self.graph_sel = (self.graph_sel as isize + d).clamp(0, n as isize - 1) as usize
                }
                KeyCode::Left if self.graph_sel >= a.len() && !a.is_empty() => {
                    self.graph_sel = (self.graph_sel - a.len()).min(a.len() - 1)
                }
                KeyCode::Right if self.graph_sel < a.len() && !b.is_empty() => {
                    self.graph_sel = a.len() + self.graph_sel.min(b.len() - 1)
                }
                KeyCode::Backspace => self.act(Act::GraphBack),
                KeyCode::Enter => {
                    if let Some(x) = a.iter().chain(&b).nth(self.graph_sel) {
                        self.act(Act::GraphCenter(x.file.clone()));
                    }
                }
                KeyCode::Char(' ') | KeyCode::Char('o') => {
                    if let Some(x) = a.iter().chain(&b).nth(self.graph_sel) {
                        self.act(Act::Open(PathBuf::from(&x.file), None));
                    }
                }
                _ => return cmd.is_none(),
            }
            return true;
        }
        if matches!(self.tab(), Some(Tab::Docker)) {
            return self.docker_key(k, cmd);
        }
        if matches!(self.tab(), Some(Tab::Hex(_))) {
            return self.hex_key(k, cmd);
        }
        let p = &mut self.panes[self.pane];
        match p.tabs.get_mut(p.active) {
            Some(Tab::View(v)) => {
                let last = v.lines.len().saturating_sub(1);
                // Düz metinde seçili satır yoktur; ok tuşu sayfayı kaydırır.
                if d != 0 && v.source == Source::Text {
                    let end = v.lines.len().saturating_sub(h) as isize;
                    v.scroll = (v.scroll as isize).saturating_add(d).clamp(0, end) as usize;
                    return true;
                }
                if d != 0 {
                    v.sel = (v.sel as isize + d).clamp(0, last as isize) as usize;
                    if v.sel < v.scroll {
                        v.scroll = v.sel;
                    } else if v.sel >= v.scroll + h {
                        v.scroll = v.sel + 1 - h;
                    }
                    return true;
                }
                if let Some((c, open)) = &v.commit {
                    let n = c.files.len();
                    let act = match (k.code, *open) {
                        (KeyCode::Enter, None) => v.lines[v.sel].act.clone(),
                        (KeyCode::Backspace | KeyCode::Esc, Some(_)) => Some(Act::CommitFile(None)),
                        (KeyCode::Left, Some(i)) if i > 0 => Some(Act::CommitFile(Some(i - 1))),
                        (KeyCode::Right, Some(i)) if i + 1 < n => {
                            Some(Act::CommitFile(Some(i + 1)))
                        }
                        _ => None,
                    };
                    if let Some(a) = act.filter(|_| k.modifiers.is_empty()) {
                        self.act(a);
                        return true;
                    }
                }
                let hunk = (0..=v.sel).rev().find_map(|i| v.lines[i].hunk);
                let work = matches!(v.source, Source::Work | Source::Staged);
                match (k.code, hunk) {
                    (KeyCode::Char('h'), Some(i)) if work && k.modifiers.is_empty() => {
                        self.act(Act::HunkStage(i))
                    }
                    (KeyCode::Char('g'), Some(i))
                        if v.source != Source::Staged
                            && v.source != Source::Disk
                            && v.source != Source::Commit
                            && k.modifiers.is_empty() =>
                    {
                        self.act(Act::HunkRevert(i))
                    }
                    (KeyCode::Enter, _) => {
                        if let (Some(p), Some(l)) = (v.path.clone(), v.lines[v.sel].at) {
                            self.act(Act::Open(p, Some((l, 0))));
                        }
                    }
                    _ => return cmd.is_none(),
                }
                true
            }
            Some(Tab::Doc { peek, .. }) if d != 0 => {
                peek.top = (peek.top as isize).saturating_add(d).max(0) as usize;
                true
            }
            Some(Tab::Doc { .. } | Tab::Image(..)) => cmd.is_none(),
            _ => false,
        }
    }

    // ---- fare ----

    /// Ekrandaki noktada en üstte duran şey.
    pub fn hit(&self, x: u16, y: u16) -> Option<(Rect, Hit)> {
        self.hits.iter().rev().find(|(r, _)| r.contains((x, y).into())).cloned()
    }

    /// Fare olayını işler.
    fn mouse(&mut self, m: MouseEvent) {
        let (x, y) = (m.column, m.row);
        self.mouse = Some((x, y));
        match m.kind {
            MouseEventKind::Down(b) => {
                let now = Instant::now();
                let n = match self.click {
                    Some((t, a, c, n))
                        if now - t < Duration::from_millis(400) && a.abs_diff(x) <= 1 && c == y =>
                    {
                        n % 3 + 1
                    }
                    _ => 1,
                };
                self.click = Some((now, x, y, n));
                self.mouse_down(b, x, y, n, m.modifiers);
            }
            MouseEventKind::Drag(_) => self.mouse_drag(x, y, m),
            MouseEventKind::Up(_) => match self.drag.take() {
                Some(Drag::Lines(_, line)) => {
                    if let Some(p) = self.gutter.take() {
                        self.toggle_breakpoint(&p, line);
                    }
                }
                Some(Drag::Term(true)) => {
                    if let Some(s) = self.terms.get(self.term).and_then(|t| t.selected_text()) {
                        self.copy(&s);
                        self.say(Level::Info, s!("Kopyalandı", "Copied"));
                    }
                }
                Some(Drag::Term(false)) => {
                    self.term_mouse(x, y, m);
                }
                Some(Drag::SplitX | Drag::SplitY) => {
                    let s = &self.state;
                    let v = (s.sidebar_width, s.terminal_height, s.panel_height);
                    self.state.update(|s| {
                        (s.sidebar_width, s.terminal_height, s.panel_height) = v;
                    });
                }
                Some(Drag::Files(_, true)) => {
                    self.drop_files(x, y, m.modifiers.contains(KeyModifiers::CONTROL));
                }
                Some(Drag::Files(i, false)) => {
                    self.unmark();
                    if let Some(a) = self.rows(self.panel).get(i).and_then(|r| r.act.clone()) {
                        self.act(a);
                    }
                }
                Some(Drag::Tab(from, _)) => {
                    if let Some(to) = self.drop.take() {
                        self.move_tab(from, to);
                    }
                }
                Some(_) => {}
                None => {
                    if let Some((_, Hit::Terminal)) = self.hit(x, y) {
                        self.term_mouse(x, y, m);
                    }
                }
            },
            MouseEventKind::ScrollUp => self.wheel(x, y, true, m),
            MouseEventKind::ScrollDown => self.wheel(x, y, false, m),
            MouseEventKind::Moved => {
                let was = self.glow;
                self.redraw = false;
                if self.overlay.is_some() {
                    self.hover_overlay(x, y);
                }
                // Parlayan yer değişmediyse ekran yeniden çizilmez.
                self.redraw |= self.glow_at() != was;
                if let Some((_, Hit::Terminal)) = self.hit(x, y) {
                    self.term_mouse(x, y, m);
                }
            }
            _ => {}
        }
    }

    /// Fare açık listede gezinirken seçim onu izler; komşu menüye geçince o menü açılır.
    fn hover_overlay(&mut self, x: u16, y: u16) {
        let Some((_, h)) = self.hit(x, y) else { return };
        let Some(Overlay::Pick(p)) = &mut self.overlay else { return };
        match h {
            Hit::OverlayRow(i) if i != p.sel => {
                p.sel = i;
                self.redraw = true;
                self.try_theme();
            }
            Hit::Act(Act::Menu(i)) if p.menu.is_some_and(|m| m != i) => {
                self.open_menu(i);
                self.redraw = true;
            }
            _ => {}
        }
    }

    /// Fare olayını terminaldeki programa iletir.
    fn term_mouse(&mut self, x: u16, y: u16, m: MouseEvent) -> bool {
        let a = self.term_area;
        let (r, c) = (
            y.saturating_sub(a.y).min(a.height.saturating_sub(1)),
            x.saturating_sub(a.x).min(a.width.saturating_sub(1)),
        );
        self.terms.get_mut(self.term).is_some_and(|t| t.mouse(m.kind, r, c, m.modifiers))
    }

    /// Basılan yere göre işi başlatır; `n` art arda tık sayısıdır.
    fn mouse_down(&mut self, b: MouseButton, x: u16, y: u16, n: u8, mods: KeyModifiers) {
        self.hover = None;
        // Düğmenin bırakıldığı görülmeyen eski sürükleme biter.
        (self.drag, self.drop, self.filer.over) = (None, None, None);
        let Some((r, h)) = self.hit(x, y) else { return };
        // Açık kutunun dışına basmak kutuyu kapatır.
        if self.overlay.is_some()
            && self
                .hits
                .iter()
                .rposition(|(r, _)| r.contains((x, y).into()))
                .is_some_and(|i| i < self.overlay_from)
        {
            let open = if let Some(Overlay::Pick(p)) = &self.overlay { p.menu } else { None };
            if !matches!(self.overlay, Some(Overlay::Confirm(_))) {
                self.cancel_overlay();
                // Başka bir menü adına basmak doğrudan ona geçer; aynısına basmak kapatır.
                if let Hit::Act(Act::Menu(i)) = h
                    && open != Some(i)
                {
                    self.open_menu(i);
                }
            }
            return;
        }
        if !matches!(h, Hit::Act(Act::Complete(_))) {
            self.completion = None;
        }
        let field = |b: &mut Buffer, r: Rect| {
            let line = b.line(0);
            let c = crate::text::words::char_at_col(&line, (x - r.x) as usize, 4);
            b.set_caret(c, false);
        };
        match h {
            Hit::Act(a) => match (b, &a) {
                (MouseButton::Right, Act::Cmd(Command::Run)) => self.run(Command::RunPick),
                (MouseButton::Middle, Act::SelectTab(p, i)) => self.close_tab(*p, *i),
                // Grafta ilk tık merkezi taşır, ikincisi merkezdeki dosyayı açar.
                (MouseButton::Left, Act::GraphCenter(_)) if n == 2 => {
                    if let Some(f) = self.graph_file() {
                        self.act(Act::Open(PathBuf::from(f), None));
                    }
                }
                (MouseButton::Left, _) => {
                    // Kutudaki düğme kutuyu kapatır.
                    if matches!(self.overlay, Some(Overlay::Confirm(_))) {
                        self.overlay = None;
                    }
                    // Önizlemedeki bağlantı ve görev kutusu kendi bölmesinin dosyasına aittir.
                    if matches!(a, Act::Preview(_))
                        && let Some(p) =
                            self.panes.iter().position(|p| p.peek.contains((x, y).into()))
                    {
                        (self.pane, self.focus) = (p, Focus::Editor);
                    }
                    if let Act::SelectTab(p, i) = a {
                        self.drag = Some(Drag::Tab((p, i), (x, y)));
                    }
                    self.act(a);
                }
                _ => {}
            },
            Hit::Text(p) => {
                self.pane = p.min(self.panes.len() - 1);
                self.focus = Focus::Editor;
                if let Some(Tab::Doc { peek, .. }) = self.tab_mut() {
                    peek.held = false;
                }
                self.text_down(b, x, y, n, mods);
            }
            Hit::Gutter(p) => {
                self.pane = p.min(self.panes.len() - 1);
                self.focus = Focus::Editor;
                let g = self.panes[self.pane].geom.clone();
                let path = self
                    .current_path()
                    .filter(|p| crate::debug::supports(&crate::document::ext_of(p)));
                if let Some(row) = g.rows.get((y - g.text.y) as usize)
                    && let Some(d) = self.current_doc()
                {
                    let line = row.line;
                    if path.is_none() || b != MouseButton::Left || mods != KeyModifiers::NONE {
                        let at = d.d.buffer.pos_at(line, 0);
                        d.d.buffer.select_line(at);
                    }
                    self.drag = Some(Drag::Lines(self.pane, line));
                    // Bırakılana kadar sürüklenmezse breakpoint konur.
                    self.gutter = path.filter(|_| b == MouseButton::Left && mods.is_empty());
                }
            }
            Hit::Scrollbar(p) => {
                self.drag = Some(Drag::Scrollbar(p, r));
                self.scroll_to(p, r, y);
            }
            Hit::Minimap(p) => {
                self.pane = p.min(self.panes.len() - 1);
                self.drag = Some(Drag::Minimap(p));
                self.minimap_to(p, y);
            }
            Hit::View(p) => {
                self.pane = p.min(self.panes.len() - 1);
                self.focus = Focus::Editor;
                let i = (y - r.y) as usize;
                let pane = &mut self.panes[p];
                if let Some(Tab::Doc { peek, .. }) = pane.tabs.get_mut(pane.active) {
                    peek.held = true;
                }
                if let Some(Tab::View(v)) = pane.tabs.get_mut(pane.active) {
                    let l = v.scroll + i;
                    if l < v.lines.len() {
                        v.sel = l;
                        if let Some(a) = v.lines[l].act.clone() {
                            self.act(a);
                        } else if n == 2
                            && let (Some(p), Some(at)) = (v.path.clone(), v.lines[l].at)
                        {
                            self.act(Act::Open(p, Some((at, 0))));
                        }
                    }
                }
            }
            Hit::Hex(p) => {
                self.pane = p.min(self.panes.len() - 1);
                self.focus = Focus::Editor;
                self.hex_click(r, x, y);
            }
            Hit::List => {
                self.focus = Focus::Sidebar;
                (self.search_focus, self.commit_focus) = (false, false);
                if b == MouseButton::Left {
                    self.unmark();
                }
                if b == MouseButton::Right {
                    let items = self.row_menu(&Default::default());
                    if !items.is_empty() {
                        self.menu((x, y), items);
                    }
                }
            }
            Hit::ListRow(i) => {
                self.focus = Focus::Sidebar;
                (self.search_focus, self.commit_focus) = (false, false);
                let was = std::mem::replace(&mut self.lists.entry(self.panel).or_default().sel, i);
                if self.panel == Panel::Files && !self.empty && self.file_down(b, i, was, mods) {
                    return;
                }
                let rows = self.rows(self.panel);
                let Some(row) = rows.get(i) else { return };
                match b {
                    MouseButton::Right => {
                        let items = self.row_menu(row);
                        if !items.is_empty() {
                            self.menu((x, y), items);
                        }
                    }
                    MouseButton::Left => {
                        if n == 2 && self.panel == Panel::Graph {
                            if let Some(f) = self.graph_file() {
                                self.act(Act::Open(PathBuf::from(f), None));
                            }
                        } else if let Some(a) = row.act.clone() {
                            self.act(a);
                        }
                    }
                    MouseButton::Middle => {}
                }
            }
            Hit::OverlayRow(i) => self.pick(Some(i)),
            Hit::Overlay | Hit::Outside => {}
            Hit::OverlayField(r) => {
                if let Some(b) = self.field() {
                    field(b, r);
                }
            }
            Hit::FindField(i, r) => {
                self.focus = Focus::Editor;
                if let Some(f) = &mut self.find {
                    f.field = i;
                    f.focus = true;
                    field(if i == 0 { &mut f.query } else { &mut f.replace }, r);
                }
            }
            Hit::PanelField(i, r) => {
                self.focus = Focus::Sidebar;
                if self.panel == Panel::Git {
                    self.commit_focus = true;
                    let l = (y - r.y) as usize;
                    let l = l.min(self.commit.len_lines() - 1);
                    let c = crate::text::words::char_at_col(
                        &self.commit.line(l),
                        (x - r.x) as usize,
                        4,
                    );
                    let p = self.commit.pos_at(l, c);
                    self.commit.set_caret(p, false);
                } else {
                    self.search_focus = true;
                    self.search.field = i;
                    field(
                        if i == 0 { &mut self.search.query } else { &mut self.search.replace },
                        r,
                    );
                }
            }
            Hit::SplitX => self.drag = Some(Drag::SplitX),
            Hit::SplitY => self.drag = Some(Drag::SplitY),
            Hit::Terminal => {
                self.focus = Focus::Terminal;
                let m = MouseEvent {
                    kind: MouseEventKind::Down(b),
                    column: x,
                    row: y,
                    modifiers: mods,
                };
                let forced = mods.contains(KeyModifiers::SHIFT);
                if !forced && self.term_mouse(x, y, m) {
                    self.drag = Some(Drag::Term(false));
                } else if b == MouseButton::Right {
                    let has = self.terms.get(self.term).and_then(|t| t.selected_text());
                    let mut v = vec![
                        Item::new(s!("Yapıştır", "Paste"), "", Act::Cmd(Command::Paste)),
                        Item::new(
                            s!("Yeni terminal", "New terminal"),
                            "",
                            Act::Cmd(Command::NewTerminal),
                        ),
                        Item::new(
                            s!("Bu terminali kapat", "Close this terminal"),
                            "",
                            Act::TermClose(self.term),
                        ),
                    ];
                    if let Some(s) = has {
                        v.insert(0, Item::new(s!("Kopyala", "Copy"), "", Act::CopyText(s)));
                    }
                    self.menu((x, y), v);
                } else if let Some(t) = self.terms.get_mut(self.term) {
                    // Seçim sürükleme başlayınca kurulur; tek tık seçim yapmaz.
                    t.selection = None;
                    self.drag = Some(Drag::Term(true));
                }
            }
        }
    }

    /// Metne basma: imleç, kelime, satır ya da ek imleç.
    fn text_down(&mut self, b: MouseButton, x: u16, y: u16, n: u8, mods: KeyModifiers) {
        if let Some(f) = &mut self.find {
            f.focus = false;
        }
        let g = self.panes[self.pane].geom.clone();
        let pane = self.pane;
        let Some(d) = self.current_doc() else { return };
        let buf = &mut d.d.buffer;
        let pos = g.pos_at(buf, x, y);
        match b {
            MouseButton::Left if mods.contains(KeyModifiers::ALT) => buf.add_caret(pos),
            MouseButton::Left if mods.contains(KeyModifiers::CONTROL) => {
                buf.set_caret(pos, false);
                self.goto_definition();
            }
            MouseButton::Left if mods.contains(KeyModifiers::SHIFT) => {
                buf.set_caret(pos, true);
                self.drag = Some(Drag::Text(pane, None));
            }
            MouseButton::Left => {
                match n {
                    2 => {
                        let (a, z) = crate::text::words::word_at(buf.rope(), pos);
                        buf.select(a..z);
                        self.drag = Some(Drag::Text(pane, Some(a..z)));
                        return;
                    }
                    3 => {
                        buf.select_line(pos);
                        self.drag = Some(Drag::Lines(pane, buf.line_col(pos).0));
                        return;
                    }
                    _ => {}
                }
                let (l, c) = buf.line_col(pos);
                let line = buf.line(l);
                let md = matches!(d.d.ext().as_str(), "md" | "markdown");
                // Görev kutusunun üstüne tıklamak onu işaretler.
                if md
                    && let Some((at, _)) = crate::markdown::toggle_task(&line)
                    && (at - 1..=at + 1).contains(&c)
                {
                    self.toggle_task(l);
                    return;
                }
                d.d.buffer.set_caret(pos, false);
                self.drag = Some(Drag::Text(pane, None));
            }
            MouseButton::Middle => {
                buf.set_caret(pos, false);
                self.run(Command::Paste);
            }
            MouseButton::Right => {
                let inside =
                    buf.carets().iter().any(|c| c.has_selection() && c.range().contains(&pos));
                if !inside {
                    buf.set_caret(pos, false);
                }
                let it = |a: &App, s: &str, c| Item::new(s, a.keys.label(c), Act::Cmd(c));
                let mut v = vec![
                    it(self, s!("Kes", "Cut"), Command::Cut),
                    it(self, s!("Kopyala", "Copy"), Command::Copy),
                    it(self, s!("Yapıştır", "Paste"), Command::Paste),
                    it(self, s!("Tanıma git", "Go to definition"), Command::GotoDefinition),
                    it(self, s!("Kullanımları bul", "Find uses"), Command::References),
                    it(self, s!("Yeniden adlandır…", "Rename…"), Command::Rename),
                    it(self, s!("Yapıyı düzelt", "Fix structure"), Command::Restructure),
                    it(self, s!("Git farkını göster", "Show Git diff"), Command::DiffFile),
                    it(self, s!("AI bağlamını kopyala", "Copy AI context"), Command::CopyContext),
                    it(
                        self,
                        s!("AI bağlamını terminale yapıştır", "Paste AI context into terminal"),
                        Command::SendContext,
                    ),
                ];
                let ext = self.current_doc().map(|d| d.d.ext()).unwrap_or_default();
                if self.current_doc().is_some_and(|d| d.previews()) {
                    v.insert(3, it(self, s!("Önizleme", "Preview"), Command::Preview));
                }
                if ext == "md" {
                    v.insert(4, it(self, s!("Tabloyu hizala", "Align table"), Command::AlignTable));
                }
                self.menu((x, y), v);
            }
        }
    }

    /// Kaydırma çubuğunda basılan yere gider.
    fn scroll_to(&mut self, p: usize, r: Rect, y: u16) {
        let h = r.height as usize;
        // Çubuk sekmenin içindeki önizlemeninse yalnızca o kayar.
        let peek = self.panes.get(p).is_some_and(|p| p.peek.contains((r.x, r.y).into()));
        let hex = self.panes.get_mut(p).and_then(|p| match p.tabs.get_mut(p.active) {
            Some(Tab::Hex(h)) => Some(Self::hex_lines(h)),
            _ => None,
        });
        let n = match self.panes.get(p).and_then(|p| p.tabs.get(p.active)) {
            Some(Tab::Hex(_)) => hex.unwrap_or(0),
            Some(Tab::Doc { .. }) if peek => {
                self.panes[p].preview.as_ref().map_or(0, |v| v.3.len())
            }
            Some(Tab::Doc { id, .. }) => self.doc(*id).map_or(0, |d| d.d.buffer.len_lines()),
            Some(Tab::View(v)) => v.lines.len(),
            _ => 0,
        };
        let line = editor_view::scrollbar_line(r, y, n, h);
        let pane = &mut self.panes[p];
        pane.follow = false;
        match pane.tabs.get_mut(pane.active) {
            Some(Tab::Doc { peek: k, .. }) if peek => k.top = line,
            Some(Tab::Doc { scroll, .. }) => (scroll.line, scroll.row) = (line, 0),
            Some(Tab::View(v)) => v.scroll = line,
            Some(Tab::Hex(h)) => Self::hex_jump(h, line),
            _ => {}
        }
    }

    /// Minimapte basılan satırı görünümün ortasına getirir.
    fn minimap_to(&mut self, p: usize, y: u16) {
        let pane = &mut self.panes[p];
        let (r, top) = pane.mini;
        let line = top + y.saturating_sub(r.y).min(r.height.saturating_sub(1)) as usize * 4;
        pane.follow = false;
        if let Some(Tab::Doc { id, scroll, .. }) = pane.tabs.get_mut(pane.active)
            && let Some(d) = self.docs.iter().find(|d| d.d.id == *id)
        {
            let n = d.d.buffer.len_lines();
            (scroll.line, scroll.row) = (
                line.saturating_sub(r.height as usize / 2).min(n.saturating_sub(r.height as usize)),
                0,
            );
        }
    }

    /// Süren sürüklemeyi fareye göre ilerletir.
    fn mouse_drag(&mut self, x: u16, y: u16, m: MouseEvent) {
        match self.drag.clone() {
            Some(Drag::Text(p, word)) => {
                let g = self.panes[p].geom.clone();
                let Some(d) = self.current_doc() else { return };
                let buf = &mut d.d.buffer;
                // Kenarın dışına sürüklemek metni kaydırır.
                let below = y >= g.text.bottom();
                let above = y < g.text.y || (y == g.text.y && g.scroll != Default::default());
                let pos = if below {
                    let l = g.rows.last().map_or(0, |r| r.line + 1);
                    buf.pos_at(l, usize::MAX >> 1)
                } else if above {
                    buf.pos_at(g.scroll.line.saturating_sub(1), 0)
                } else {
                    g.pos_at(buf, x, y)
                };
                match word {
                    Some(w) => {
                        let (a, z) = crate::text::words::word_at(buf.rope(), pos);
                        if pos < w.start {
                            buf.set_carets(vec![crate::text::Caret {
                                head: a,
                                anchor: w.end,
                                goal: None,
                            }]);
                        } else {
                            buf.select(w.start..z.max(w.end));
                        }
                    }
                    None => buf.set_caret(pos, true),
                }
                if below || above {
                    self.panes[p].follow = true;
                }
            }
            Some(Drag::Lines(p, from)) => {
                self.gutter = None;
                let g = self.panes[p].geom.clone();
                let i = (y.saturating_sub(g.text.y) as usize).min(g.rows.len().saturating_sub(1));
                let Some(to) = g.rows.get(i).map(|r| r.line) else { return };
                if let Some(d) = self.current_doc() {
                    let b = &mut d.d.buffer;
                    let (a, z) = (from.min(to), from.max(to));
                    let end = if z + 1 < b.len_lines() {
                        b.pos_at(z + 1, 0)
                    } else {
                        b.rope().len_chars()
                    };
                    let s = b.pos_at(a, 0);
                    b.select(s..end);
                }
            }
            Some(Drag::Scrollbar(p, r)) => self.scroll_to(p, r, y),
            Some(Drag::Minimap(p)) => self.minimap_to(p, y),
            Some(Drag::Tab(from, at)) => {
                self.drop = if (x, y) == at { None } else { self.drop_at(from.0, x, y) };
            }
            Some(Drag::Files(i, moved)) => {
                // Basarken elin bir hücre kayması sürükleme sayılmaz.
                let from = self.click.map_or((x, y), |c| (c.1, c.2));
                if moved || from.1 != y || from.0.abs_diff(x) > 2 {
                    self.drag = Some(Drag::Files(i, true));
                    // Hedef durum satırında yazar; eski bildirim onu örtmesin.
                    self.toast = None;
                    self.drag_scroll(y);
                    self.filer.over = self.drop_dir(x, y);
                }
            }
            Some(Drag::SplitX) => {
                self.state.sidebar_width = Some(x.clamp(18, self.size.0.saturating_sub(20).max(18)))
            }
            Some(Drag::SplitY) if self.vertical() => {
                self.state.panel_height = Some(self.size.1.saturating_sub(y + 1).max(5))
            }
            Some(Drag::SplitY) => {
                self.state.terminal_height = Some(self.size.1.saturating_sub(y + 1).max(4))
            }
            Some(Drag::Term(false)) => {
                self.term_mouse(x, y, m);
            }
            Some(Drag::Term(true)) => {
                let a = self.term_area;
                let at = |x: u16, y: u16| {
                    (
                        y.saturating_sub(a.y).min(a.height.saturating_sub(1)),
                        x.saturating_sub(a.x).min(a.width.saturating_sub(1)),
                    )
                };
                let start = self.click.map_or(at(x, y), |c| at(c.1, c.2));
                if let Some(t) = self.terms.get_mut(self.term) {
                    let from = t.selection.map_or(start, |s| s.0);
                    t.selection = Some((from, at(x, y)));
                }
            }
            None => {}
        }
    }

    /// Farenin altına bırakılan sekmenin gideceği bölme ve sıra.
    fn drop_at(&self, from: usize, x: u16, y: u16) -> Option<(usize, usize)> {
        let at = (x, y).into();
        let l = self.layout.as_ref()?;
        let p = l.panes.iter().find(|p| p.tabs.contains(at) || p.body.contains(at))?;
        let end = (p.index, self.panes[p.index].tabs.len());
        if !p.tabs.contains(at) {
            return (p.index != from).then_some(end);
        }
        let over = self.hits.iter().find_map(|(r, h)| match h {
            Hit::Act(Act::SelectTab(k, i)) if *k == p.index && r.contains(at) => {
                Some((*k, i + usize::from(x >= r.x + r.width / 2)))
            }
            _ => None,
        });
        over.or(Some(end))
    }

    /// Tekerlek, farenin altındaki alanı kaydırır.
    fn wheel(&mut self, x: u16, y: u16, up: bool, m: MouseEvent) {
        let Some((_, h)) = self.hit(x, y) else { return };
        let d: isize = if up { -3 } else { 3 };
        let mv = |s: usize, max: usize| (s as isize + d).clamp(0, max as isize) as usize;
        match h {
            _ if self.overlay.is_some() => {
                if matches!(self.overlay, Some(Overlay::Note(_))) {
                    return self.note_wheel(d > 0);
                }
                if matches!(self.overlay, Some(Overlay::Settings(_))) {
                    return self.settings_wheel(d > 0);
                }
                if let Some(Overlay::Pick(p)) = &mut self.overlay
                    && !p.shown.is_empty()
                {
                    p.step(!up);
                    self.try_theme();
                }
            }
            Hit::Act(Act::Complete(_)) => {
                if let Some(c) = &mut self.completion {
                    c.sel = mv(c.sel, c.shown.len() - 1);
                }
            }
            Hit::Terminal => {
                if !self.term_mouse(x, y, m)
                    && let Some(t) = self.terms.get_mut(self.term)
                {
                    t.scroll(up, 3);
                }
            }
            Hit::Text(p)
            | Hit::Gutter(p)
            | Hit::Scrollbar(p)
            | Hit::Minimap(p)
            | Hit::View(p)
            | Hit::Hex(p) => self.scroll_pane(p, (x, y), d),
            Hit::List | Hit::ListRow(_) | Hit::PanelField(..) => {
                let n = self.rows(self.panel).len();
                let l = self.lists.entry(self.panel).or_default();
                l.scroll = mv(l.scroll, n.saturating_sub(l.height));
            }
            _ => {
                // Panel satırındaki düğmenin üstünde de liste kayar.
                if self
                    .layout
                    .as_ref()
                    .and_then(|l| l.sidebar)
                    .is_some_and(|r| r.contains((x, y).into()))
                {
                    let n = self.rows(self.panel).len();
                    let l = self.lists.entry(self.panel).or_default();
                    l.scroll = mv(l.scroll, n.saturating_sub(l.height));
                } else if let Some(p) =
                    self.panes.iter().position(|p| p.area.contains((x, y).into()))
                {
                    self.scroll_pane(p, (x, y), d);
                }
            }
        }
    }

    /// Bölmeyi `d` satır kaydırır; önizlemeli sekmede farenin altındaki yarı kayar.
    fn scroll_pane(&mut self, p: usize, at: (u16, u16), d: isize) {
        let width = self.panes[p].geom.text.width as usize;
        let docs = &self.docs;
        let pane = &mut self.panes[p];
        pane.follow = false;
        let h = pane.area.height as usize;
        let peeking = pane.peek.contains(at.into());
        match pane.tabs.get_mut(pane.active) {
            Some(Tab::Doc { peek, .. }) if peeking => {
                peek.top = (peek.top as isize + d).max(0) as usize
            }
            Some(Tab::Doc { id, scroll, .. }) => {
                if let Some(doc) = docs.iter().find(|x| x.d.id == *id) {
                    editor_view::scroll_by(&doc.d.buffer, scroll, d, width, doc.d.wrap);
                }
            }
            Some(Tab::View(v)) => {
                v.scroll = (v.scroll as isize + d)
                    .clamp(0, v.lines.len().saturating_sub(h.max(1)) as isize)
                    as usize
            }
            Some(Tab::Docker) => self.docker_wheel(d),
            Some(Tab::Graph) => {
                self.graph_scroll = (self.graph_scroll as isize + d).max(0) as usize
            }
            Some(Tab::Hex(h)) => Self::hex_scroll(h, d),
            Some(Tab::Image(..)) | None => {}
        }
    }

    /// Belge olmayan sekmelerde yok sayılan komutlar.
    pub fn view_command(&mut self, _c: Command) -> bool {
        !self.editing()
    }
}
