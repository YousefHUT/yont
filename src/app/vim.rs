//! Vim kiplerinin arayüzü: tuşları motora verir, motorun istediği işleri yapar.

use super::overlay::Ask;
use super::{Act, App, Focus, Level, Tab};
use crate::keymap::Command;
use crate::text::buffer::Buffer;
use crate::vim::{self, Ex, Mode, Out};
use crate::{f, s};
use crossterm::event::{KeyCode, KeyEvent};
use std::ops::Range;
use std::path::PathBuf;

/// Vim motoru ve arayüzün onun için hatırladıkları.
#[derive(Default)]
pub struct VimState {
    /// Tuşları çözen motor.
    pub engine: vim::Vim,
    /// Kipin ait olduğu belge.
    doc: Option<u64>,
    /// Son arama geriye doğruydu.
    back: bool,
    /// Son arama; arama satırı kapansa da `n` bununla sürer.
    query: Option<crate::project::Query>,
    /// `:` açılırken seçili olan ilk ve son satır.
    lines: (usize, usize),
}

impl App {
    /// Vim tuşları açık: menüdeki seçim, yoksa ayar dosyası.
    pub fn vim_on(&self) -> bool {
        self.state.vim.unwrap_or(self.cfg.vim)
    }

    /// Klavye, Vim kipleriyle düzenlenen metinde.
    fn vim_here(&self) -> bool {
        self.vim_on()
            && self.focus == Focus::Editor
            && self.editing()
            && !self.find.as_ref().is_some_and(|f| f.focus)
    }

    /// Durum satırında gösterilecek kip ve yarım kalan komut.
    pub fn vim_label(&self) -> Option<(Mode, String)> {
        let here = self.vim_on() && self.editing();
        here.then(|| {
            // Başka belgeye geçilince ilk tuşa kadar Normal kiptedir.
            let same = self.vim.doc == self.current();
            let mode = if same { self.vim.engine.mode } else { Mode::Normal };
            (mode, if same { self.vim.engine.pending() } else { String::new() })
        })
    }

    /// İmleç blok biçiminde çizilmeli.
    pub fn block_cursor(&self) -> bool {
        self.overlay.is_none()
            && self.vim_here()
            && self.vim_label().is_some_and(|m| m.0 != Mode::Insert)
    }

    /// Vim'in imleci çizeceği yer.
    pub fn vim_cursor(&self, id: u64, b: &Buffer) -> Option<usize> {
        (self.vim_on() && self.current() == Some(id)).then(|| {
            if self.vim.doc == Some(id) {
                self.vim.engine.cursor(b)
            } else {
                vim::Vim::default().cursor(b)
            }
        })
    }

    /// Vim açıkken listelerde ve salt okunur sekmelerde `hjkl` ok tuşu olur.
    pub fn vim_arrows(&self, k: KeyEvent) -> KeyEvent {
        let typing = self.search_focus || self.commit_focus || self.panel == super::Panel::Outline;
        let all = match (self.focus, self.tab()) {
            (Focus::Sidebar, _) if !typing => true,
            (Focus::Editor, Some(Tab::View(v))) if v.filter.is_some() => return k,
            // Fark görünümünde `h` parçayı hazırlar.
            (Focus::Editor, Some(Tab::View(_))) => false,
            (Focus::Editor, Some(Tab::Doc { .. })) if !self.editing() => false,
            _ => return k,
        };
        if !self.vim_on() || !k.modifiers.is_empty() {
            return k;
        }
        let to = match k.code {
            KeyCode::Char('j') => KeyCode::Down,
            KeyCode::Char('k') => KeyCode::Up,
            KeyCode::Char('h') if all => KeyCode::Left,
            KeyCode::Char('l') if all => KeyCode::Right,
            _ => return k,
        };
        KeyEvent::from(to)
    }

    /// Tuşu Vim'e verir; Vim'e ait değilse `false`.
    pub fn vim_key(&mut self, k: &KeyEvent) -> bool {
        if !self.vim_here() {
            return false;
        }
        let page = self.page();
        let id = self.current();
        if self.vim.doc != id {
            self.vim.engine.reset();
            self.vim.doc = id;
        }
        let mut v = std::mem::take(&mut self.vim);
        // Pano yalnızca yapıştırılacaksa okunur.
        if v.engine.mode != Mode::Insert && matches!(k.code, KeyCode::Char('p' | 'P')) {
            v.engine.clip = Some(self.clip.get());
        }
        if v.engine.mode == Mode::Insert && k.code == KeyCode::Esc {
            self.completion = None;
        }
        v.engine.page = page;
        let Some(d) = self.current_doc() else {
            self.vim = v;
            return false;
        };
        v.engine.read_only = d.d.read_only;
        let old = d.d.buffer.version();
        let out = v.engine.key(&mut d.d.buffer, k);
        let changed = d.d.buffer.version() != old;
        let yanked = v.engine.yanked.take();
        self.vim = v;
        if let Some(t) = yanked {
            self.copy(&t);
        }
        if changed {
            self.edited();
            self.completion = None;
        }
        self.panes[self.pane].follow = true;
        self.vim_out(out)
    }

    /// Motorun istediği işi yapar; tuş Vim'e ait değilse `false`.
    fn vim_out(&mut self, out: Out) -> bool {
        match out {
            Out::Done => {}
            Out::Pass => return false,
            Out::ReadOnly => {
                self.editable();
            }
            Out::Comment | Out::Reindent => {
                self.run(if out == Out::Comment {
                    Command::ToggleComment
                } else {
                    Command::Restructure
                });
                self.vim_collapse();
            }
            Out::Find(back) => {
                self.vim.back = back;
                // Seçili metin aranacak metin olmasın.
                self.vim_collapse();
                self.run(Command::Find);
            }
            Out::Next(same) => self.vim_next(same != self.vim.back),
            Out::Star(word, forward) => {
                self.vim.back = !forward;
                self.vim.query = Some(crate::project::Query {
                    text: format!(r"\b{}\b", regex::escape(&word)),
                    regex: true,
                    case: true,
                });
                self.find = None;
                self.vim_next(forward);
            }
            Out::Ex(t) => match t.strip_prefix('\n') {
                // `ZZ` ve `ZQ` sormadan çalışır.
                Some(c) => self.vim_command(c),
                None => {
                    if let Some(d) = self.current_doc() {
                        let r = d.d.buffer.primary().range();
                        let end = r.end.saturating_sub(usize::from(!r.is_empty()));
                        let l = (d.d.buffer.line_col(r.start).0, d.d.buffer.line_col(end).0);
                        self.vim.lines = l;
                    }
                    self.prompt(
                        ":",
                        &t,
                        Ask::Vim,
                        s!(
                            "Vim komutu: w, q, wq, e dosya, %s/eski/yeni/g, 42…",
                            "Vim command: w, q, wq, e file, %s/old/new/g, 42…"
                        ),
                    );
                    // Hazır yazılan aralık seçili gelmez; üstüne yazılınca silinmesin.
                    if let Some(b) = self.field() {
                        b.set_caret(usize::MAX, false);
                    }
                }
            },
            Out::Scroll(to) => {
                let p = &mut self.panes[self.pane];
                let h = p.geom.text.height as usize;
                let active = p.active;
                let line = self
                    .current_doc()
                    .map_or(0, |d| d.d.buffer.line_col(d.d.buffer.primary().head).0);
                let above = match to {
                    't' => 0,
                    'b' => h.saturating_sub(1),
                    _ => h / 2,
                };
                let p = &mut self.panes[self.pane];
                if let Some(Tab::Doc { scroll, .. }) = p.tabs.get_mut(active) {
                    (scroll.line, scroll.row) = (line.saturating_sub(above), 0);
                }
                p.follow = false;
            }
        }
        true
    }

    /// Seçimi bırakır, imleci başına alır.
    fn vim_collapse(&mut self) {
        let mut v = std::mem::take(&mut self.vim);
        if let Some(d) = self.current_doc() {
            v.engine.collapse(&mut d.d.buffer);
        }
        self.vim = v;
    }

    /// Arama satırında Enter: aramayı saklar, klavye metne döner.
    pub fn vim_find_done(&mut self) {
        self.vim.query = self.find.as_ref().map(|f| f.q.clone()).filter(|q| !q.text.is_empty());
        if let Some(f) = &mut self.find {
            f.focus = false;
        }
        if self.vim.back {
            // Yazarken ileri doğru gidilen ilk sonuç yerine geridekine geçilir.
            self.find_step(false);
        }
        self.vim_collapse();
    }

    /// Son aramanın sonraki ya da önceki sonucuna gider.
    fn vim_next(&mut self, forward: bool) {
        if self.find.is_none() {
            let Some(q) = self.vim.query.clone() else { return };
            self.run(Command::Find);
            let Some(f) = &mut self.find else { return };
            f.query = Buffer::from_text(&q.text);
            (f.q, f.focus, f.at) = (q, false, (0, 0));
        }
        self.sync_find();
        // İmleç sonucun başındayken aynı sonuç yeniden bulunmasın.
        let hits = self.find.as_ref().map(|f| f.hits.clone()).unwrap_or_default();
        let visual = self.vim.engine.mode.visual();
        let Some(id) = self.current() else { return };
        let Some(d) = self.docs.iter_mut().find(|d| d.d.id == id) else { return };
        let at = self.vim.engine.cursor(&d.d.buffer);
        let hit: Option<&Range<usize>> = if forward {
            hits.iter().find(|h| h.start > at).or(hits.first())
        } else {
            hits.iter().rev().find(|h| h.start < at).or(hits.last())
        };
        match hit.map(|h| h.start) {
            Some(p) if visual => self.vim.engine.extend(&mut d.d.buffer, p),
            Some(p) => d.d.buffer.set_caret(p, false),
            None => {
                return self.say(Level::Info, s!("Sonuç yok", "No results"));
            }
        }
        self.panes[self.pane].follow = true;
    }

    /// `:` satırına yazılan komutu çalıştırır.
    pub fn vim_command(&mut self, text: &str) {
        let at = self.current_doc().map_or((0, 0), |d| {
            let b = &d.d.buffer;
            (b.line_col(b.primary().range().start).0, b.len_lines() - 1)
        });
        let x = vim::ex(text, (at.0, at.1, self.vim.lines));
        self.vim_collapse();
        let id = self.current();
        match x {
            Err(e) => self.say(Level::Bad, e),
            Ok(Ex::Line(l)) => self.goto_line(l + 1, 1),
            Ok(Ex::Write(true, ..)) => self.run(Command::SaveAll),
            Ok(Ex::Write(_, force, path)) => {
                let Some(id) = id else { return };
                match path {
                    Some(p) => self.vim_save_as(id, &p, force),
                    None => {
                        self.save(id, force);
                    }
                }
            }
            Ok(Ex::Quit(true, true, false)) => self.act(Act::ForceQuit),
            Ok(Ex::Quit(true, _, true)) => self.act(Act::SaveAllQuit),
            Ok(Ex::Quit(true, ..)) => self.run(Command::Quit),
            Ok(Ex::Quit(_, force, save)) => match id {
                Some(id) if save => self.act(Act::SaveThenClose(id)),
                Some(id) if force => self.act(Act::CloseDocs(vec![id])),
                Some(_) => self.run(Command::CloseTab),
                None => self.run(Command::Quit),
            },
            Ok(Ex::Edit(p)) => self.answer(Ask::OpenPath, &p),
            Ok(Ex::Split) => {
                if self.panes.len() == 1 {
                    self.run(Command::Split);
                }
            }
            Ok(Ex::Tab(next)) => {
                self.run(if next { Command::NextTab } else { Command::PrevTab });
            }
            Ok(Ex::NoHighlight) => self.find = None,
            Ok(Ex::Substitute { lines, pattern, with, all }) => {
                self.vim_substitute(lines, &pattern, &with, all);
            }
        }
    }

    /// `:w yol`: yeni yola kaydeder; var olan dosyanın üstüne ancak `!` ile yazar.
    fn vim_save_as(&mut self, id: u64, path: &str, force: bool) {
        let p = match path.strip_prefix("~/") {
            Some(r) => crate::config::home().join(r),
            None => self.root.join(PathBuf::from(path)),
        };
        if p.exists() && !force {
            return self.say(
                Level::Bad,
                f!(
                    "{} zaten var; üstüne yazmak için :w!",
                    "{} already exists; use :w! to overwrite",
                    path
                ),
            );
        }
        self.save_as(id, p, false);
    }

    /// Satır aralığındaki eşleşmeleri tek geri alma adımında değiştirir.
    fn vim_substitute(&mut self, lines: (usize, usize), pattern: &str, with: &str, all: bool) {
        let re = match regex::Regex::new(pattern) {
            Ok(r) => r,
            Err(_) => {
                return self
                    .say(Level::Bad, s!("Düzenli ifade hatalı", "Invalid regular expression"));
            }
        };
        let Some(d) = self.editable() else { return };
        let b = &mut d.d.buffer;
        let mut edits = Vec::new();
        let mut last = 0;
        for l in lines.0..=lines.1.min(b.len_lines() - 1) {
            let text = b.line(l);
            let start = b.pos_at(l, 0);
            for c in re.captures_iter(&text).take(if all { usize::MAX } else { 1 }) {
                let m = c.get(0).unwrap();
                let at = start + text[..m.start()].chars().count();
                let mut new = String::new();
                c.expand(with, &mut new);
                edits.push((at..at + m.as_str().chars().count(), new));
                last = l;
            }
        }
        let n = edits.len();
        if n == 0 {
            return self.say(Level::Info, s!("Sonuç yok", "No results"));
        }
        b.replace_many(edits);
        // Eklenen satırlar imleci aşağı itmiş olabilir; Vim gibi son değişen satıra gidilir.
        let p = b.pos_at(last.min(b.len_lines() - 1), 0);
        b.set_caret(p, false);
        self.edited();
        self.say(Level::Good, f!("{n} yerde değiştirildi", "Replaced {n} times"; n));
    }
}
