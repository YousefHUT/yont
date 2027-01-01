//! Hatırlatma notlarının penceresi: sayfalar, süzme, kopyalama ve imlece ekleme.

use super::overlay::{Item, Overlay, Picker};
use super::view::put;
use super::{Act, App, Focus, Hit, Level};
use crate::keymap::Command;
use crate::notes::{self, Note, Page, Row};
use crate::theme::Theme;
use crate::{lang, s};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer as Cells;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Açık not penceresi.
pub struct View {
    /// Notun görünen adı ve sayfası.
    parts: Vec<(String, Page)>,
    /// Birlikte gösterilen sayfalar: uzun pencerede aynı notun ardışık sayfaları alt alta gelir.
    screens: Vec<std::ops::Range<usize>>,
    /// Sayfaların ait olduğu notlar; düzenlerken kullanılır.
    owners: Vec<(String, Option<std::path::PathBuf>, String)>,
    /// Sayfaların dayandığı belgelerin adresleri.
    links: Vec<String>,
    /// Görünen ekran.
    pub page: usize,
    /// Seçili satır; süzerken bulunanların içindeki sıra.
    pub sel: usize,
    /// Süzgeç.
    pub query: String,
    /// Üstteki satır; kısa pencerede kayar.
    top: usize,
    /// Notların dillerine göre projenin sürümü.
    versions: Vec<(String, String)>,
}

impl View {
    /// Notların sayfalarını sıraya dizer ve imleçteki sözcüğün satırını seçer.
    fn new(list: Vec<Note>, word: Option<&str>) -> Self {
        let (mut parts, mut owners, mut links) = (Vec::new(), Vec::new(), Vec::new());
        for n in list {
            for p in n.pages {
                parts.push((n.title.clone(), p));
                owners.push((n.id.clone(), n.path.clone(), n.versions.clone()));
                links.push(n.link.clone());
            }
        }
        let mut v = Self {
            screens: (0..parts.len()).map(|i| i..i + 1).collect(),
            parts,
            owners,
            links,
            page: 0,
            sel: 0,
            query: String::new(),
            top: 0,
            versions: Vec::new(),
        };
        match word.and_then(|w| notes::locate(&v.parts, w)) {
            Some((p, r)) => (v.page, v.sel) = (p, r),
            None => v.first(),
        }
        v
    }

    /// Sayfanın seçilebilir ilk satırına geçer.
    fn first(&mut self) {
        let rows = self.rows();
        self.sel = rows.iter().position(|r| r.1.selectable()).unwrap_or(0);
        self.top = 0;
    }

    /// Ekranın satırları: sayfası ve o sayfadaki sırası; araya giren başlıkların sırası yoktur.
    fn layout(&self) -> Vec<(usize, Option<usize>)> {
        let s = self.screens.get(self.page).cloned().unwrap_or(0..0);
        let (first, many) = (s.start, s.len() > 1);
        let mut out = Vec::new();
        for i in s {
            // Birlikte gösterilen sayfaların adı kendi üstünde, aralarında boş satırla yazar.
            out.extend((0..usize::from(many) + usize::from(i > first)).map(|_| (i, None)));
            out.extend((0..self.parts[i].1.rows.len()).map(|r| (i, Some(r))));
        }
        out
    }

    /// Sayfaları `inside` satırlık pencereye göre birleştirir; seçili satır değişmez.
    fn fit(&mut self, inside: usize) {
        let mut all: Vec<std::ops::Range<usize>> = Vec::new();
        for i in 0..self.parts.len() {
            let tall = |s: &std::ops::Range<usize>| {
                s.clone().chain([i]).map(|k| self.parts[k].1.rows.len() + 2).sum::<usize>() - 1
            };
            let same = |s: &std::ops::Range<usize>| self.owners[s.start].0 == self.owners[i].0;
            match all.last_mut().filter(|s| same(s) && tall(s) <= inside) {
                Some(s) => s.end = i + 1,
                None => all.push(i..i + 1),
            }
        }
        if all == self.screens {
            return;
        }
        let at = self.layout().get(self.sel).copied().filter(|_| self.query.is_empty());
        let part = at.map_or_else(|| self.screens.get(self.page).map_or(0, |s| s.start), |a| a.0);
        self.screens = all;
        self.page = self.screens.iter().position(|s| s.contains(&part)).unwrap_or(0);
        if let Some(i) = at.and_then(|a| self.layout().iter().position(|x| *x == a)) {
            self.sel = i;
        }
    }

    /// Seçili satırın sayfası.
    fn part(&self) -> usize {
        let start = || self.screens.get(self.page).map_or(0, |s| s.start);
        self.rows().get(self.sel).map_or_else(start, |r| r.0)
    }

    /// Görünen satırlar: ekrandaki sayfalar ya da süzgece uyanlar, sayfa sırasıyla.
    fn rows(&self) -> Vec<(usize, Row)> {
        let words: Vec<String> = self.query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            let all = self.layout();
            let next = |k: usize| all.get(k + 1).is_some_and(|n| n.1.is_none());
            let one = |(k, (i, r)): (usize, &(usize, Option<usize>))| match r {
                Some(r) => (*i, self.parts[*i].1.rows[*r].clone()),
                None => {
                    let title =
                        if next(k) { String::new() } else { self.parts[*i].1.title.clone() };
                    (*i, Row::Head(title))
                }
            };
            return all.iter().enumerate().map(one).collect();
        }
        let mut out = Vec::new();
        for (i, (_, p)) in self.parts.iter().enumerate() {
            let hit = |r: &&Row| {
                let t = r.text().to_lowercase();
                r.selectable() && words.iter().all(|w| t.contains(w.as_str()))
            };
            let found: Vec<&Row> = p.rows.iter().filter(hit).collect();
            if !found.is_empty() {
                out.push((i, Row::Head(p.title.clone())));
                out.extend(found.into_iter().map(|r| (i, r.clone())));
            }
        }
        out
    }

    /// Seçimi yukarı ya da aşağı taşır; başlıkları atlar.
    fn step(&mut self, down: bool) {
        let rows = self.rows();
        let ok = |i: &usize| rows[*i].1.selectable();
        let next = if down {
            (self.sel + 1..rows.len()).find(ok)
        } else {
            (0..self.sel.min(rows.len())).rev().find(ok)
        };
        if let Some(i) = next {
            self.sel = i;
        }
    }

    /// Sayfayı değiştirir; sondan sonra başa döner.
    pub fn turn(&mut self, by: isize) {
        let n = self.screens.len() as isize;
        if n > 0 {
            self.page = (self.page as isize + by).rem_euclid(n) as usize;
            self.query.clear();
            self.first();
        }
    }

    /// Sayfanın dilinin projedeki sürümü.
    fn version(&self, page: usize) -> Option<&str> {
        let lang = &self.owners.get(page)?.2;
        self.versions.iter().find(|v| v.0 == *lang).map(|v| v.1.as_str())
    }

    /// Seçili satırın kodu.
    fn code(&self) -> Option<String> {
        self.rows().get(self.sel).map(|r| r.1.code()).filter(|c| !c.is_empty())
    }
}

impl App {
    /// Açık dosyaya uyan notu açar; açıksa kapatır. Uyan not yoksa bütün notlar listelenir.
    pub fn notes_open(&mut self) {
        if matches!(self.overlay, Some(Overlay::Note(_))) {
            self.overlay = None;
            return;
        }
        let mut keys: Vec<String> = Vec::new();
        // Assembly'de dil değil işlemci belirler.
        match self.asm_seen().first() {
            Some(a) => keys.push(a.id.clone()),
            None => {
                keys.extend(self.current_doc().map(|d| d.d.ext()));
                keys.extend(self.current_path().iter().flat_map(|p| crate::mods::loaders(p)));
            }
        }
        let text = self.current_doc().map(|d| d.d.buffer.text()).unwrap_or_default();
        let list = notes::matching(self.notes_all(), &keys, &text);
        if list.is_empty() {
            return self.notes_list();
        }
        let word = self.word();
        self.note_show(list, word.as_deref());
    }

    /// Pencereyi açar; sürüm etiketleri için projenin sürümünü okur.
    fn note_show(&mut self, list: Vec<Note>, word: Option<&str>) {
        let mut versions = Vec::new();
        let file = self.current_path();
        for l in list.iter().map(|n| n.versions.clone()).filter(|l| !l.is_empty()) {
            let v = match l.as_str() {
                "python" => self.python_seen().map(|p| p.version),
                _ => file.as_deref().and_then(|p| notes::project_version(&l, p)),
            };
            versions.extend(v.map(|v| (l, v)));
        }
        let v = View { versions, ..View::new(list, word) };
        self.overlay = Some(Overlay::Note(v));
    }

    /// Gömülü, kullanıcının ve projenin notları.
    fn notes_all(&self) -> Vec<Note> {
        notes::all((!self.empty).then_some(self.root.as_path()), lang::get())
    }

    /// Bütün notların listesi.
    pub fn notes_list(&mut self) {
        let mut all = self.notes_all();
        all.sort_by_key(|n| n.title.to_lowercase());
        let item = |n: Note| {
            let own = if n.path.is_some() { s!("senin notun", "your note") } else { "" };
            Item::new(n.title, own, Act::NoteOpen(n.id))
        };
        let items = all.into_iter().map(item).collect();
        self.overlay = Some(Overlay::Pick(Picker::list(s!("Notlar", "Notes"), items)));
    }

    /// Adı verilen notu açar.
    pub fn note_open(&mut self, id: &str) {
        let list: Vec<Note> = self.notes_all().into_iter().filter(|n| n.id == id).collect();
        if !list.is_empty() {
            self.note_show(list, None);
        }
    }

    /// Notu düzenlemeye açar. Gömülü not önce kullanıcının klasörüne kopyalanır.
    pub fn note_edit(&mut self) {
        let Some(Overlay::Note(v)) = self.overlay.take() else { return };
        let Some((id, path, _)) = v.owners.get(v.part()).cloned() else { return };
        let p = path.unwrap_or_else(|| notes::dir().join(format!("{id}.md")));
        if !p.exists() {
            let text = notes::text(&id, lang::get()).unwrap_or_default();
            if let Err(e) = crate::config::write_atomic(&p, text.as_bytes()) {
                return self.say(Level::Bad, crate::document::io_text(&e));
            }
        }
        self.open(&p, None);
    }

    /// Görünen sayfanın dosyasını silmeyi sorar. Gömülü notun dosyası yoktur.
    pub fn note_delete(&mut self) {
        let Some(Overlay::Note(v)) = &self.overlay else { return };
        if let Some((_, Some(p), _)) = v.owners.get(v.part()).cloned() {
            self.act(Act::AskDelete(p));
        }
    }

    /// Örnek bir not oluşturur ve düzenlemeye açar.
    pub fn new_note(&mut self, name: &str) {
        let slug = crate::packs::slug(name);
        if slug.is_empty() {
            return self.say(
                Level::Bad,
                s!("Adda harf ya da rakam olmalı", "The name needs a letter or digit"),
            );
        }
        // Gömülü notla aynı ad onu gizlerdi.
        let id = if notes::built_in(&slug) { format!("{slug}-2") } else { slug };
        let p = notes::dir().join(format!("{id}.md"));
        if !p.exists() {
            let ext = self.current_doc().map(|d| d.d.ext()).unwrap_or_default();
            let text = notes::template(name, &ext, !lang::en());
            if let Err(e) = crate::config::write_atomic(&p, text.as_bytes()) {
                return self.say(Level::Bad, crate::document::io_text(&e));
            }
        }
        self.open(&p, None);
    }

    /// Notun dayandığı resmî belgeyi tarayıcıda açar.
    pub fn note_docs(&mut self) {
        let Some(Overlay::Note(v)) = &self.overlay else { return };
        let Some(l) = v.links.get(v.part()).filter(|l| !l.is_empty()).cloned() else { return };
        self.overlay = None;
        self.open_url(&l);
    }

    /// Seçili satırın kodunu panoya kopyalar ya da imlece yazar.
    pub fn note_use(&mut self, insert: bool) {
        let Some(Overlay::Note(v)) = &self.overlay else { return };
        let Some(code) = v.code() else { return };
        self.overlay = None;
        if insert {
            self.focus = Focus::Editor;
            if self.current().is_some() {
                self.paste(&code);
            }
        } else {
            self.act(Act::CopyText(code));
        }
    }

    /// Not penceresinin tuşları.
    pub fn note_key(&mut self, k: KeyEvent, cmd: Option<Command>) {
        let Some(Overlay::Note(v)) = &mut self.overlay else { return };
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match k.code {
            KeyCode::Esc if !v.query.is_empty() => {
                v.query.clear();
                v.first();
            }
            KeyCode::Esc => self.overlay = None,
            _ if cmd == Some(Command::Notes) => self.overlay = None,
            KeyCode::Enter => self.note_use(!plain),
            KeyCode::Tab => self.note_use(true),
            KeyCode::F(2) => self.note_edit(),
            KeyCode::F(3) => self.note_docs(),
            KeyCode::Delete => self.note_delete(),
            KeyCode::Up => v.step(false),
            KeyCode::Down => v.step(true),
            KeyCode::Left | KeyCode::PageUp => v.turn(-1),
            KeyCode::Right | KeyCode::PageDown => v.turn(1),
            KeyCode::Backspace => {
                v.query.pop();
                v.first();
            }
            KeyCode::Char(c) if plain && (c != ' ' || !v.query.is_empty()) => {
                v.query.push(c);
                v.first();
            }
            _ => {}
        }
    }

    /// Fareyle satır seçer.
    pub fn note_row(&mut self, i: usize) {
        if let Some(Overlay::Note(v)) = &mut self.overlay
            && v.rows().get(i).is_some_and(|r| r.1.selectable())
        {
            v.sel = i;
        }
    }

    /// Tekerlekle seçimi kaydırır.
    pub fn note_wheel(&mut self, down: bool) {
        if let Some(Overlay::Note(v)) = &mut self.overlay {
            v.step(down);
        }
    }

    /// Not penceresini çizer.
    pub fn draw_note(&mut self, c: &mut Cells, area: Rect, v: &mut View) {
        let t = self.theme;
        v.fit(area.height.saturating_sub(4) as usize);
        let rows = v.rows();
        let search = !v.query.is_empty();
        // Sayfadan sayfaya pencerenin boyu oynamasın diye en uzun ekrana göre açılır.
        let tall = v.screens.iter().map(|s| {
            let own: usize = v.parts[s.clone()].iter().map(|p| p.1.rows.len()).sum();
            own + if s.len() > 1 { s.len() * 2 - 1 } else { 0 }
        });
        let tall = tall.max().unwrap_or(1).max(3);
        let wide = v.parts.iter().map(|p| notes::row_width(&p.1.rows)).max().unwrap_or(0);
        let wide = wide.max(notes::MAX_WIDTH) as u16 + 4;
        let w = area.width.saturating_sub(2).min(wide);
        let h = (tall as u16 + 2).min(area.height.saturating_sub(2));
        if w < 10 || h < 3 {
            return;
        }
        let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + 1, width: w, height: h };
        self.hits.push((r, Hit::Overlay));
        let screen = v.screens.get(v.page).cloned().unwrap_or(0..0);
        let title = match (search, v.parts.get(screen.start)) {
            (true, _) => format!("⌕ {}", v.query),
            (_, Some((n, p))) => {
                let name = match v.version(screen.start) {
                    Some(x) => format!("{n} {x}"),
                    None => n.clone(),
                };
                if screen.len() > 1 || *n == p.title {
                    name
                } else {
                    format!("{name} · {}", p.title)
                }
            }
            _ => String::new(),
        };
        super::view::frame_box(c, r, &title, &t);
        let st = Style::new().bg(t.panel);
        if v.screens.len() > 1 && !search {
            let n = format!("{}/{}", v.page + 1, v.screens.len());
            let mut x = r.right() - n.width() as u16 - 9;
            for (s, a) in [
                (" ‹ ", Some(Act::NoteTurn(-1))),
                (n.as_str(), None),
                (" › ", Some(Act::NoteTurn(1))),
            ] {
                let k = put(c, x, r.y, 9, s, st.fg(t.sub));
                if let Some(a) = a {
                    self.hits.push((Rect { x, y: r.y, width: k, height: 1 }, Hit::Act(a)));
                }
                x += k;
            }
        }
        let inside = (h - 2) as usize;
        if v.sel < v.top {
            v.top = v.sel;
        } else if v.sel >= v.top + inside {
            v.top = v.sel + 1 - inside;
        }
        v.top = v.top.min(rows.len().saturating_sub(inside));
        let plain: Vec<Row> = rows.iter().map(|r| r.1.clone()).collect();
        let widths = notes::widths(&plain);
        for (i, row) in plain.iter().enumerate().skip(v.top).take(inside) {
            let y = r.y + 1 + (i - v.top) as u16;
            let on = i == v.sel && row.selectable();
            let line = Rect { x: r.x + 1, y, width: r.width - 2, height: 1 };
            let bg = if on { t.select } else { t.panel };
            c.set_style(line, Style::new().bg(bg));
            let mut max = line.width.saturating_sub(2);
            let base = Style::new().bg(bg);
            // Sürüm etiketi sağa yaslıdır; projenin sürümünde olmayan satır soluktur.
            let tag = row.span().map(notes::Span::label).unwrap_or_default();
            if !tag.is_empty() {
                let n = tag.width() as u16;
                put(c, line.right() - 1 - n.min(max), y, n, &tag, base.fg(t.faint));
                max = max.saturating_sub(n + 1);
            }
            draw_row(c, line.x + 1, y, max, row, &widths[i], base, &t);
            if !row.span().is_none_or(|s| s.fits(v.version(rows[i].0))) {
                c.set_style(line, base.fg(t.faint));
            }
            if row.selectable() {
                self.hits.push((line, Hit::Act(Act::NoteRow(i))));
            }
        }
        if rows.is_empty() {
            put(c, r.x + 2, r.y + 1, w - 4, s!("Notlarda yok", "Not in the notes"), st.fg(t.dim));
        }
        // Alt çerçevedeki düğmeler; dar pencerede sondan düşer.
        let mut x = r.x + 2;
        let owner = v.owners.get(v.part()).and_then(|o| o.1.as_deref());
        let delete = match owner.map(notes::replaces) {
            Some(true) => s!("Del ilk hâli", "Del original"),
            _ => s!("Del sil", "Del delete"),
        };
        for (s, a) in [
            (s!("Enter kopyala", "Enter copy"), Act::NoteUse(false)),
            (s!("Tab ekle", "Tab insert"), Act::NoteUse(true)),
            (s!("F2 düzenle", "F2 edit"), Act::NoteEdit),
            (delete, Act::NoteDelete),
            (s!("F3 belge", "F3 docs"), Act::NoteDocs),
            (s!("yaz: süz", "type to filter"), Act::None),
        ] {
            if a == Act::NoteDocs && v.links.get(v.part()).is_none_or(String::is_empty) {
                continue;
            }
            if a == Act::NoteDelete && owner.is_none() {
                continue;
            }
            let text = format!(" {s} ");
            if x + text.width() as u16 + 1 > r.right() {
                break;
            }
            let k = put(c, x, r.bottom() - 1, r.width, &text, st.fg(t.dim));
            self.hits.push((Rect { x, y: r.bottom() - 1, width: k, height: 1 }, Hit::Act(a)));
            x += k + 1;
        }
    }
}

/// Ters tırnaklı parçaları kod renginde yazar; yazılan genişliği döndürür.
fn draw_code(c: &mut Cells, x: u16, y: u16, max: u16, s: &str, code: Style, text: Style) -> u16 {
    let mut n = 0;
    for (i, part) in s.split('`').enumerate().filter(|p| !p.1.is_empty()) {
        if n >= max {
            break;
        }
        n += put(c, x + n, y, max - n, part, if i % 2 == 1 { code } else { text });
    }
    n
}

/// Bir satırı çizer.
#[allow(clippy::too_many_arguments)]
fn draw_row(
    c: &mut Cells,
    x: u16,
    y: u16,
    max: u16,
    row: &Row,
    w: &[usize],
    base: Style,
    t: &Theme,
) {
    let bold = base.add_modifier(Modifier::BOLD);
    match row {
        Row::Head(s) => {
            put(c, x, y, max, &s.replace('`', ""), bold.fg(t.accent));
        }
        Row::Text(s, _) => {
            draw_code(c, x, y, max, s, base.fg(t.blue), base.fg(t.fg));
        }
        Row::Names(cells) | Row::Cells(cells, _) => {
            let names = matches!(row, Row::Names(_));
            let mut at = 0u16;
            for (i, s) in cells.iter().enumerate() {
                if at >= max {
                    break;
                }
                // İlk sütun aranan şeydir; ötekiler onu açıklar.
                let st = match (names, i) {
                    (true, _) => base.fg(t.faint),
                    (_, 0) => base.fg(t.blue),
                    _ => base.fg(t.fg),
                };
                let code = if names { st } else { base.fg(t.blue) };
                let n = draw_code(c, x + at, y, max - at, s, code, st);
                at += n.max(w.get(i).copied().unwrap_or(0) as u16) + 2;
            }
        }
    }
}
