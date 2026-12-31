//! Metin, imleçler, seçim ve geri alma.

use super::indent::{self, Indent};
use super::words;
use ropey::Rope;
use std::ops::Range;
use std::time::{Duration, Instant};

/// İmleç ve seçimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    /// İmlecin yeri.
    pub head: usize,
    /// Seçimin başladığı yer; seçim yoksa `head` ile aynıdır.
    pub anchor: usize,
    /// Yukarı/aşağı giderken korunmak istenen görsel sütun.
    pub goal: Option<usize>,
}

impl Caret {
    /// Seçimsiz imleç.
    pub fn at(pos: usize) -> Self {
        Self { head: pos, anchor: pos, goal: None }
    }
    /// Seçili aralık.
    pub fn range(&self) -> Range<usize> {
        self.head.min(self.anchor)..self.head.max(self.anchor)
    }
    /// Seçim var.
    pub fn has_selection(&self) -> bool {
        self.head != self.anchor
    }
}

/// İmleç hareketi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Bir karakter sola.
    Left,
    /// Bir karakter sağa.
    Right,
    /// Bir satır yukarı.
    Up,
    /// Bir satır aşağı.
    Down,
    /// Önceki kelimeye.
    WordLeft,
    /// Sonraki kelimeye.
    WordRight,
    /// Satır başına.
    LineStart,
    /// Satır sonuna.
    LineEnd,
    /// Metnin başına.
    DocStart,
    /// Metnin sonuna.
    DocEnd,
    /// Verilen satır kadar yukarı.
    PageUp(usize),
    /// Verilen satır kadar aşağı.
    PageDown(usize),
}

/// Metindeki tek değişiklik.
#[derive(Debug, Clone)]
struct Edit {
    /// Yeri.
    at: usize,
    /// Silinen metin.
    removed: String,
    /// Eklenen metin.
    inserted: String,
}

/// Tek seferde geri alınan değişiklikler.
#[derive(Debug, Clone)]
struct Txn {
    /// Kimliği; kaydedilen durumu tanımak içindir.
    id: u64,
    /// Değişiklikler, yapıldıkları sırayla.
    edits: Vec<Edit>,
    /// Önceki imleçler.
    before: Vec<Caret>,
    /// Sonraki imleçler.
    after: Vec<Caret>,
    /// Yazarak yapıldı; peş peşe harfler birleşir.
    typing: bool,
    /// Yapıldığı an.
    time: Instant,
}

/// Satır bazında değişiklik; renklendirme ve işaretler bununla kaydırılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineChange {
    /// İlk değişen satır.
    pub line: usize,
    /// Kaldırılan satır sayısı.
    pub removed: usize,
    /// Eklenen satır sayısı.
    pub added: usize,
}

/// Metin, imleçler ve geri alma geçmişi.
pub struct Buffer {
    /// Metin.
    rope: Rope,
    /// İmleçler; ilki asıl imleçtir.
    carets: Vec<Caret>,
    /// Geri alınabilenler.
    undo: Vec<Txn>,
    /// Yinelenebilenler.
    redo: Vec<Txn>,
    /// Sıradaki değişiklik kimliği.
    next_id: u64,
    /// Kaydedilen durumun kimliği.
    saved_id: Option<u64>,
    /// Her değişiklikte artan sayı.
    version: u64,
    /// Girinti ayarı.
    pub indent: Indent,
    /// Renklendirmeye bildirilecek satır değişiklikleri.
    changes: Vec<LineChange>,
}

/// Art arda yazılan harflerin tek adım sayıldığı süre.
const MERGE_WINDOW: Duration = Duration::from_millis(1200);
/// Saklanan en çok geri alma adımı.
const UNDO_LIMIT: usize = 5000;

impl Buffer {
    /// Metinden tampon kurar.
    pub fn from_text(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
            carets: vec![Caret::at(0)],
            undo: Vec::new(),
            redo: Vec::new(),
            next_id: 1,
            saved_id: Some(0),
            version: 1,
            indent: indent::detect(text.lines()).unwrap_or_default(),
            changes: Vec::new(),
        }
    }

    /// Metnin kendisi.
    pub fn rope(&self) -> &Rope {
        &self.rope
    }
    /// Metnin kopyası.
    pub fn text(&self) -> String {
        self.rope.to_string()
    }
    /// Geçerli sürüm.
    pub fn version(&self) -> u64 {
        self.version
    }
    /// İmleçler.
    pub fn carets(&self) -> &[Caret] {
        &self.carets
    }
    /// Son eklenen imleç; ekran bunu izler.
    pub fn primary(&self) -> Caret {
        *self.carets.last().unwrap()
    }
    /// Satır sayısı.
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }
    /// Satırın metni, satır sonu olmadan.
    pub fn line(&self, i: usize) -> String {
        words::line_text(&self.rope, i)
    }
    /// Biriken satır değişikliklerini alır.
    pub fn take_changes(&mut self) -> Vec<LineChange> {
        std::mem::take(&mut self.changes)
    }

    /// Bulunulan durumun kimliği.
    fn state_id(&self) -> u64 {
        self.undo.last().map_or(0, |t| t.id)
    }
    /// Son kaydetmeden beri değişmiş.
    pub fn is_dirty(&self) -> bool {
        self.saved_id != Some(self.state_id())
    }
    /// Şu anki durumu kaydedilmiş sayar.
    pub fn mark_saved(&mut self) {
        self.saved_id = Some(self.state_id());
        if let Some(t) = self.undo.last_mut() {
            t.typing = false;
        }
    }
    /// Kurtarılan metin gibi diskle eşleşmeyen içerik için.
    pub fn mark_unsaved(&mut self) {
        self.saved_id = None;
    }

    /// Konumun (satır, sütun) karşılığı.
    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.rope.len_chars());
        let l = self.rope.char_to_line(pos);
        (l, pos - self.rope.line_to_char(l))
    }

    /// Satır ve sütunun konumu; taşarsa satır sonu.
    pub fn pos_at(&self, line: usize, col: usize) -> usize {
        let l = line.min(self.rope.len_lines() - 1);
        self.rope.line_to_char(l) + col.min(words::line_len(&self.rope, l))
    }

    // ---- imleçler ----

    /// Tek imleci taşır; `extend` seçimi uzatır.
    pub fn set_caret(&mut self, pos: usize, extend: bool) {
        let pos = pos.min(self.rope.len_chars());
        let anchor = if extend { self.primary().anchor } else { pos };
        self.carets = vec![Caret { head: pos, anchor, goal: None }];
    }

    /// Aralığı seçer.
    pub fn select(&mut self, r: Range<usize>) {
        let len = self.rope.len_chars();
        self.carets = vec![Caret { head: r.end.min(len), anchor: r.start.min(len), goal: None }];
    }

    /// İmleçleri değiştirir.
    pub fn set_carets(&mut self, carets: Vec<Caret>) {
        if !carets.is_empty() {
            self.carets = carets;
            self.normalize();
        }
    }

    /// İmleç ekler; orada varsa kaldırır.
    pub fn add_caret(&mut self, pos: usize) {
        let pos = pos.min(self.rope.len_chars());
        if self.carets.len() > 1 && self.carets.iter().any(|c| c.head == pos) {
            self.carets.retain(|c| c.head != pos);
        } else {
            self.carets.push(Caret::at(pos));
        }
        self.normalize();
    }

    /// Seçimi ve ek imleçleri kaldırır; bir şey değiştiyse `true`.
    pub fn single_caret(&mut self) -> bool {
        let had = self.carets.len() > 1 || self.primary().has_selection();
        let p = self.primary();
        self.carets = vec![if self.carets.len() > 1 { p } else { Caret::at(p.head) }];
        had
    }

    /// Çakışan imleçleri birleştirir, sınır dışını düzeltir. Son imleç sonda kalır.
    fn normalize(&mut self) {
        let len = self.rope.len_chars();
        for c in &mut self.carets {
            c.head = c.head.min(len);
            c.anchor = c.anchor.min(len);
        }
        if self.carets.len() < 2 {
            return;
        }
        let primary = self.primary();
        let mut v = self.carets.clone();
        v.sort_by_key(|c| (c.range().start, c.range().end));
        let mut out: Vec<Caret> = Vec::with_capacity(v.len());
        for c in v {
            if let Some(l) = out.last_mut() {
                let (a, b) = (l.range(), c.range());
                if b.start < a.end || a == b || (b.start == a.end && (a.is_empty() || b.is_empty()))
                {
                    let (s, e) = (a.start, a.end.max(b.end));
                    let fwd = l.head >= l.anchor;
                    *l = if fwd {
                        Caret { head: e, anchor: s, goal: None }
                    } else {
                        Caret { head: s, anchor: e, goal: None }
                    };
                    continue;
                }
            }
            out.push(c);
        }
        let i = out
            .iter()
            .position(|c| c.range().start <= primary.head && primary.head <= c.range().end)
            .unwrap_or(out.len() - 1);
        let p = out.remove(i);
        out.push(p);
        self.carets = out;
    }

    /// İmleçlerden birinde seçim var.
    pub fn has_selection(&self) -> bool {
        self.carets.iter().any(Caret::has_selection)
    }

    /// Seçili metinler, satır satır birleştirilmiş.
    pub fn selected_text(&self) -> Option<String> {
        if !self.has_selection() {
            return None;
        }
        let mut v: Vec<_> =
            self.carets.iter().filter(|c| c.has_selection()).map(Caret::range).collect();
        v.sort_by_key(|r| r.start);
        Some(v.into_iter().map(|r| self.rope.slice(r).to_string()).collect::<Vec<_>>().join("\n"))
    }

    /// Bütün metni seçer.
    pub fn select_all(&mut self) {
        self.select(0..self.rope.len_chars());
    }

    /// Satırı satır sonuyla seçer.
    pub fn select_line(&mut self, pos: usize) {
        let l = self.rope.char_to_line(pos.min(self.rope.len_chars()));
        self.select(self.line_span(l, l));
    }

    /// Bütün imleçleri taşır; `extend` seçimi uzatır.
    pub fn move_carets(&mut self, m: Motion, extend: bool) {
        let tab = self.indent.width;
        let r = &self.rope;
        for c in &mut self.carets {
            // Seçim varken sağ/sol, seçimin ucuna gider.
            if !extend && c.has_selection() && matches!(m, Motion::Left | Motion::Right) {
                let g = c.range();
                *c = Caret::at(if m == Motion::Left { g.start } else { g.end });
                continue;
            }
            let line = r.char_to_line(c.head);
            let start = r.line_to_char(line);
            let vertical = |target: usize, goal: Option<usize>| {
                let col = goal.unwrap_or_else(|| {
                    words::visual_col(&words::line_text(r, line), c.head - start, tab)
                });
                (
                    r.line_to_char(target)
                        + words::char_at_col(&words::line_text(r, target), col, tab),
                    Some(col),
                )
            };
            let last = r.len_lines() - 1;
            let (head, goal) = match m {
                Motion::Left => (words::prev_grapheme(r, c.head), None),
                Motion::Right => (words::next_grapheme(r, c.head), None),
                Motion::WordLeft => (words::word_left(r, c.head), None),
                Motion::WordRight => (words::word_right(r, c.head), None),
                Motion::Up if line == 0 => (0, c.goal),
                Motion::Down if line == last => (r.len_chars(), c.goal),
                Motion::Up => vertical(line - 1, c.goal),
                Motion::Down => vertical(line + 1, c.goal),
                Motion::PageUp(n) => vertical(line.saturating_sub(n), c.goal),
                Motion::PageDown(n) => vertical((line + n).min(last), c.goal),
                Motion::LineStart => {
                    // İlk basış yazının başına, ikincisi satır başına.
                    let ws = indent::leading(&words::line_text(r, line)).chars().count();
                    (if c.head == start + ws { start } else { start + ws }, None)
                }
                Motion::LineEnd => (start + words::line_len(r, line), None),
                Motion::DocStart => (0, None),
                Motion::DocEnd => (r.len_chars(), None),
            };
            c.head = head;
            c.goal = goal;
            if !extend {
                c.anchor = head;
            }
        }
        self.normalize();
    }

    /// Üst ya da alt satıra imleç ekler.
    pub fn add_caret_vertical(&mut self, down: bool) {
        let keep = self.carets.clone();
        let p = self.primary();
        self.carets = vec![p];
        self.move_carets(if down { Motion::Down } else { Motion::Up }, false);
        let new = self.primary();
        self.carets = keep;
        if self.line_col(new.head).0 != self.line_col(p.head).0 {
            self.carets.push(new);
            self.normalize();
        }
    }

    /// Kelimeyi seçer; seçim varsa sonraki eşine imleç ekler.
    pub fn add_next_match(&mut self) {
        let p = self.primary();
        if !p.has_selection() {
            let (a, b) = words::word_at(&self.rope, p.head);
            if a != b {
                let last = self.carets.len() - 1;
                self.carets[last] = Caret { head: b, anchor: a, goal: None };
            }
            return;
        }
        let needle = self.rope.slice(p.range()).to_string();
        let text = self.text();
        let from = self.rope.char_to_byte(p.range().end);
        let taken: Vec<_> = self.carets.iter().map(|c| c.range().start).collect();
        let hit = text[from..]
            .match_indices(&needle)
            .map(|(i, _)| i + from)
            .chain(text.match_indices(&needle).map(|(i, _)| i))
            .map(|b| self.rope.byte_to_char(b))
            .find(|s| !taken.contains(s));
        if let Some(s) = hit {
            self.carets.push(Caret { head: s + needle.chars().count(), anchor: s, goal: None });
        }
    }

    // ---- düzenleme ----

    /// Metni değiştirir ve satır değişikliğini kaydeder; geçmişe yazmaz.
    fn raw(&mut self, at: usize, remove: usize, insert: &str) -> Edit {
        let line = self.rope.char_to_line(at);
        let removed = self.rope.slice(at..at + remove).to_string();
        let before = self.rope.len_lines();
        let end_line = self.rope.char_to_line(at + remove);
        if remove > 0 {
            self.rope.remove(at..at + remove);
        }
        if !insert.is_empty() {
            self.rope.insert(at, insert);
        }
        let gone = end_line - line;
        let added = (self.rope.len_lines() + gone) - before;
        self.changes.push(LineChange { line, removed: gone, added });
        Edit { at, removed, inserted: insert.to_string() }
    }

    /// Aralıkları metinlerle değiştirir ve tek geri alma adımı yazar.
    /// `edits` çakışmamalı; `after` yeni imleçleri düzenleme sonrası konumlardan üretir.
    fn commit(
        &mut self,
        mut edits: Vec<(Range<usize>, String)>,
        after: impl FnOnce(&Self, &[Range<usize>]) -> Vec<Caret>,
        typing: bool,
    ) {
        edits.sort_by_key(|(r, _)| (r.start, r.end));
        edits.dedup_by(|b, a| b.0.start < a.0.end);
        if edits.iter().all(|(r, s)| r.is_empty() && s.is_empty()) {
            return;
        }
        let before = self.carets.clone();
        let mut done = Vec::with_capacity(edits.len());
        let mut placed = Vec::with_capacity(edits.len());
        let mut delta = 0isize;
        for (r, s) in &edits {
            let at = (r.start as isize + delta) as usize;
            done.push(self.raw(at, r.len(), s));
            let n = s.chars().count();
            placed.push(at..at + n);
            delta += n as isize - r.len() as isize;
        }
        self.carets = after(self, &placed);
        self.normalize();
        self.version += 1;
        self.redo.clear();
        let now = Instant::now();
        if typing
            && let Some(t) = self.undo.last_mut()
            && t.typing
            && now.duration_since(t.time) < MERGE_WINDOW
            && t.after == before
            && self.saved_id != Some(t.id)
        {
            t.edits.extend(done);
            t.after = self.carets.clone();
            t.time = now;
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.undo.push(Txn {
            id,
            edits: done,
            before,
            after: self.carets.clone(),
            typing,
            time: now,
        });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
    }

    /// Her imleç için bir değişiklik uygular.
    fn edit_each(&mut self, f: impl Fn(&Self, &Caret) -> (Range<usize>, String), typing: bool) {
        let edits = self.carets.iter().map(|c| f(self, c)).collect();
        self.commit(edits, |_, p| p.iter().map(|r| Caret::at(r.end)).collect(), typing);
    }

    /// Aralığın yerine metni koyar.
    pub fn replace_range(&mut self, r: Range<usize>, s: &str) {
        self.commit(vec![(r, s.to_string())], |_, p| vec![Caret::at(p[0].end)], false);
    }

    /// Birden çok aralığı tek adımda değiştirir; imleç bulunduğu yere en yakın konumda kalır.
    pub fn replace_many(&mut self, edits: Vec<(Range<usize>, String)>) {
        let (line, col) = self.line_col(self.primary().head);
        self.commit(edits, |b, _| vec![Caret::at(b.pos_at(line, col))], false);
    }

    /// Tek karakter yazma: seçim sarma, otomatik parantez ve kapanışın üzerinden geçme.
    pub fn type_char(&mut self, ch: char, auto_pair: bool) {
        let pair = match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' => Some('"'),
            '\'' => Some('\''),
            '`' => Some('`'),
            _ => None,
        };
        if auto_pair {
            if let Some(close) = pair
                && self.carets.iter().all(Caret::has_selection)
            {
                let edits = self
                    .carets
                    .iter()
                    .map(|c| (c.range(), format!("{ch}{}{close}", self.rope.slice(c.range()))))
                    .collect();
                self.commit(
                    edits,
                    |_, p| {
                        p.iter()
                            .map(|r| Caret { head: r.end - 1, anchor: r.start + 1, goal: None })
                            .collect()
                    },
                    false,
                );
                return;
            }
            let next = |c: &Caret| self.rope.get_char(c.head);
            if matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`')
                && !self.has_selection()
                && self.carets.iter().all(|c| next(c) == Some(ch))
            {
                for c in &mut self.carets {
                    *c = Caret::at(c.head + 1);
                }
                return;
            }
            if let Some(close) = pair
                && !self.has_selection()
                && self.carets.iter().all(|c| {
                    let after_ok =
                        next(c).is_none_or(|n| n.is_whitespace() || ")]},;:".contains(n));
                    let prev = c.head.checked_sub(1).map(|p| self.rope.char(p));
                    // Kesme işareti ve metin sonundaki tırnak çift açmaz.
                    let quote_ok = ch != close
                        || prev
                            .is_none_or(|p| !words::is_word(p) && p != ch && p != '&' && p != '<');
                    after_ok && quote_ok
                })
            {
                let s = format!("{ch}{close}");
                let edits = self.carets.iter().map(|c| (c.range(), s.clone())).collect();
                self.commit(
                    edits,
                    |_, p| p.iter().map(|r| Caret::at(r.start + 1)).collect(),
                    false,
                );
                return;
            }
        }
        // Boş satırdaki kapanış parantezi eşinin seviyesine çekilir.
        if matches!(ch, '}' | ')' | ']') && self.carets.len() == 1 && !self.has_selection() {
            let head = self.primary().head;
            let (l, c) = self.line_col(head);
            let before = self.line(l).chars().take(c).collect::<String>();
            if c > 0
                && before.trim().is_empty()
                && let Some(open) = self.matching_open(head, ch)
            {
                let ws = indent::leading(&self.line(self.rope.char_to_line(open))).to_string();
                self.commit(
                    vec![(head - c..head, format!("{ws}{ch}"))],
                    |_, p| vec![Caret::at(p[0].end)],
                    false,
                );
                return;
            }
        }
        // Boşluk yeni geri alma adımı başlatır: kelime kelime geri alınır.
        let typing = !ch.is_whitespace();
        self.edit_each(|_, c| (c.range(), ch.to_string()), typing);
    }

    /// Kapanan parantezin açıldığı yer.
    fn matching_open(&self, pos: usize, close: char) -> Option<usize> {
        let open = match close {
            '}' => '{',
            ')' => '(',
            ']' => '[',
            _ => return None,
        };
        let mut depth = 0;
        let mut it = self.rope.chars_at(pos);
        for i in 1..=pos.min(200_000) {
            let c = it.prev()?;
            if c == close {
                depth += 1;
            } else if c == open {
                if depth == 0 {
                    return Some(pos - i);
                }
                depth -= 1;
            }
        }
        None
    }

    /// İmlecin yanındaki parantezin eşi: (parantez, eşi).
    pub fn bracket_pair(&self) -> Option<(usize, usize)> {
        let h = self.primary().head;
        for p in [Some(h), h.checked_sub(1)].into_iter().flatten() {
            let Some(c) = self.rope.get_char(p) else { continue };
            let (other, fwd) = match c {
                '(' => (')', true),
                '[' => (']', true),
                '{' => ('}', true),
                ')' | ']' | '}' => return self.matching_open(p, c).map(|o| (p, o)),
                _ => continue,
            };
            let mut depth = 0;
            if fwd {
                for (i, x) in self.rope.chars_at(p + 1).take(200_000).enumerate() {
                    if x == c {
                        depth += 1;
                    } else if x == other {
                        if depth == 0 {
                            return Some((p, p + 1 + i));
                        }
                        depth -= 1;
                    }
                }
            }
            return None;
        }
        None
    }

    /// Metni imleçlere ekler, seçimlerin yerine geçer.
    pub fn insert(&mut self, s: &str) {
        self.edit_each(|_, c| (c.range(), s.to_string()), false);
    }

    /// Yapıştırma: çok satırlı metnin iç yapısı korunur, imlecin seviyesine kaydırılır.
    /// İmleç sayısı kadar satır varsa her imlece bir satır düşer.
    pub fn paste(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = s.split('\n').collect();
        if self.carets.len() > 1 && lines.len() == self.carets.len() {
            let mut order: Vec<usize> = (0..self.carets.len()).collect();
            order.sort_by_key(|&i| self.carets[i].range().start);
            let edits = order
                .iter()
                .zip(&lines)
                .map(|(&i, l)| (self.carets[i].range(), l.to_string()))
                .collect();
            self.commit(edits, |_, p| p.iter().map(|r| Caret::at(r.end)).collect(), false);
            return;
        }
        let tab = self.indent.width;
        self.edit_each(
            |b, c| {
                let start = c.range().start;
                let (l, col) = b.line_col(start);
                let head: String = b.line(l).chars().take(col).collect();
                if lines.len() < 2 || !head.trim().is_empty() {
                    return (c.range(), s.clone());
                }
                let body = lines.iter().filter(|l| !l.trim().is_empty());
                // İlk satır çoğu zaman girintisiz kopyalanır; ortak girinti kalanlardan bulunur.
                let first = indent::columns(indent::leading(lines[0]), tab);
                let rest = body
                    .clone()
                    .skip(1)
                    .map(|l| indent::columns(indent::leading(l), tab))
                    .min()
                    .unwrap_or(first);
                let closes = lines
                    .iter()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .is_some_and(|l| l.trim_start().starts_with(['}', ')', ']']));
                let common = if first > 0 || closes {
                    rest.min(if first > 0 { first } else { rest })
                } else {
                    0
                };
                let target = indent::columns(&head, tab);
                let out: Vec<String> = lines
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        let ws = indent::leading(l);
                        let col = indent::columns(ws, tab).saturating_sub(common);
                        if l.trim().is_empty() {
                            String::new()
                        } else if i == 0 {
                            format!("{}{}", b.indent.make(col), &l[ws.len()..])
                        } else {
                            format!("{}{}", b.indent.make(target + col), &l[ws.len()..])
                        }
                    })
                    .collect();
                (c.range(), out.join("\n"))
            },
            false,
        );
    }

    /// Yeni satır açar ve girintiyi sürdürür.
    pub fn newline(&mut self) {
        let edits: Vec<_> = self
            .carets
            .iter()
            .map(|c| {
                let r = c.range();
                let (l, col) = self.line_col(r.start);
                let line = self.line(l);
                let head: String = line.chars().take(col).collect();
                let ws = indent::leading(&head).to_string();
                let opener = head.trim_end().chars().last();
                let next = self.rope.get_char(r.end);
                let deeper = matches!(opener, Some('{' | '(' | '[' | ':'));
                let s = if deeper {
                    format!("\n{ws}{}", self.indent.unit())
                } else {
                    format!("\n{ws}")
                };
                let splits = matches!(
                    (opener, next),
                    (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']'))
                );
                let back = if splits { ws.chars().count() + 1 } else { 0 };
                (r, if splits { format!("{s}\n{ws}") } else { s }, back)
            })
            .collect();
        let mut backs: Vec<_> = edits.iter().map(|(r, _, b)| (r.start, *b)).collect();
        backs.sort();
        self.commit(
            edits.into_iter().map(|(r, s, _)| (r, s)).collect(),
            |_, p| p.iter().zip(&backs).map(|(r, (_, b))| Caret::at(r.end - b)).collect(),
            false,
        );
    }

    /// İmleçten `f` konumuna kadar siler; seçim varsa seçimi siler.
    fn delete_to(&mut self, f: impl Fn(&Self, usize) -> usize, typing: bool) {
        self.edit_each(
            |b, c| {
                if c.has_selection() {
                    return (c.range(), String::new());
                }
                let t = f(b, c.head);
                (t.min(c.head)..t.max(c.head), String::new())
            },
            typing,
        );
    }

    /// Soldaki karakteri ya da girinti adımını siler.
    pub fn backspace(&mut self) {
        self.delete_to(
            |b, p| {
                let (l, col) = b.line_col(p);
                let line = b.line(l);
                let head: String = line.chars().take(col).collect();
                // Girintide bir kademe siler.
                if col > 0 && !b.indent.tabs && head.chars().all(|c| c == ' ') {
                    return p - ((col - 1) % b.indent.width + 1);
                }
                // Boş çift (`()` gibi) birlikte silinir.
                words::prev_grapheme(&b.rope, p)
            },
            false,
        );
    }

    /// Boş parantez çiftinin ortasındaysa ikisini birden siler.
    pub fn backspace_pair(&mut self) {
        let both = self.carets.iter().all(|c| {
            !c.has_selection()
                && c.head > 0
                && matches!(
                    (self.rope.char(c.head - 1), self.rope.get_char(c.head)),
                    ('(', Some(')'))
                        | ('[', Some(']'))
                        | ('{', Some('}'))
                        | ('"', Some('"'))
                        | ('\'', Some('\''))
                        | ('`', Some('`'))
                )
        });
        if both {
            self.edit_each(|_, c| (c.head - 1..c.head + 1, String::new()), false);
        } else {
            self.backspace();
        }
    }

    /// Sağdaki karakteri siler.
    pub fn delete(&mut self) {
        self.delete_to(|b, p| words::next_grapheme(&b.rope, p), false);
    }
    /// Soldaki kelimeyi siler.
    pub fn delete_word_left(&mut self) {
        self.delete_to(|b, p| words::word_left(&b.rope, p), false);
    }
    /// Sağdaki kelimeyi siler.
    pub fn delete_word_right(&mut self) {
        self.delete_to(|b, p| words::word_right(&b.rope, p), false);
    }

    /// Satırların tamamını (satır sonuyla) kapsayan aralık.
    fn line_span(&self, a: usize, b: usize) -> Range<usize> {
        let end = if b + 1 < self.rope.len_lines() {
            self.rope.line_to_char(b + 1)
        } else {
            self.rope.len_chars()
        };
        self.rope.line_to_char(a)..end
    }

    /// İmleçlerin dokunduğu satır blokları (birleşik, sıralı).
    fn line_blocks(&self) -> Vec<(usize, usize)> {
        let mut v: Vec<_> = self
            .carets
            .iter()
            .map(|c| {
                let r = c.range();
                let a = self.rope.char_to_line(r.start);
                let mut b = self.rope.char_to_line(r.end);
                if b > a && r.end == self.rope.line_to_char(b) {
                    b -= 1;
                }
                (a, b)
            })
            .collect();
        v.sort();
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (a, b) in v {
            match out.last_mut() {
                Some(l) if a <= l.1 + 1 => l.1 = l.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    }

    /// Sıfır uzunluklu veya küçük satır başı düzenlemeleri; seçim metinle birlikte kayar.
    fn edit_line_heads(&mut self, edits: Vec<(Range<usize>, String)>) {
        let old = self.carets.clone();
        let mut sorted = edits.clone();
        sorted.sort_by_key(|e| e.0.start);
        let map = move |p: usize, sticky: bool| {
            let mut d = 0isize;
            for (r, s) in &sorted {
                let n = s.chars().count() as isize;
                if r.end < p || (r.end == p && !(sticky && r.is_empty())) {
                    d += n - r.len() as isize;
                } else if r.start < p {
                    d -= (p - r.start) as isize;
                    d += n.min((p - r.start) as isize);
                }
            }
            (p as isize + d).max(0) as usize
        };
        self.commit(
            edits,
            move |_, _| {
                old.iter()
                    .map(|c| {
                        let r = c.range();
                        let sel = c.has_selection();
                        let (a, b) = (map(r.start, sel), map(r.end, false));
                        if c.head >= c.anchor {
                            Caret { head: b, anchor: a, goal: None }
                        } else {
                            Caret { head: a, anchor: b, goal: None }
                        }
                    })
                    .collect()
            },
            false,
        );
    }

    /// `Tab`: seçim varsa satırları içeri alır, yoksa sonraki sekme durağına boşluk ekler.
    pub fn indent(&mut self) {
        if self.has_selection() {
            let unit = self.indent.unit();
            let edits = self
                .line_blocks()
                .into_iter()
                .flat_map(|(a, b)| a..=b)
                .filter(|&l| words::line_len(&self.rope, l) > 0)
                .map(|l| (self.rope.line_to_char(l)..self.rope.line_to_char(l), unit.clone()))
                .collect();
            self.edit_line_heads(edits);
        } else {
            self.edit_each(
                |b, c| {
                    if b.indent.tabs {
                        return (c.range(), "\t".into());
                    }
                    let (l, col) = b.line_col(c.head);
                    let v = words::visual_col(&b.line(l), col, b.indent.width);
                    (c.range(), " ".repeat(b.indent.width - v % b.indent.width))
                },
                false,
            );
        }
    }

    /// Satırların girintisini bir adım azaltır.
    pub fn dedent(&mut self) {
        let edits: Vec<_> = self
            .line_blocks()
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .filter_map(|l| {
                let line = self.line(l);
                let n = if line.starts_with('\t') {
                    1
                } else {
                    line.chars().take(self.indent.width).take_while(|c| *c == ' ').count()
                };
                let s = self.rope.line_to_char(l);
                (n > 0).then(|| (s..s + n, String::new()))
            })
            .collect();
        if !edits.is_empty() {
            self.edit_line_heads(edits);
        }
    }

    /// Satırları altına kopyalar.
    pub fn duplicate_lines(&mut self) {
        let edits: Vec<_> = self
            .line_blocks()
            .into_iter()
            .map(|(a, b)| {
                let r = self.line_span(a, b);
                let mut s = self.rope.slice(r.clone()).to_string();
                if !s.ends_with('\n') {
                    s.push('\n');
                }
                (r.start..r.start, s)
            })
            .collect();
        self.edit_line_heads_after(edits);
    }

    /// Eklenen satırlardan sonra imleçler kendi metniyle aşağı kayar.
    fn edit_line_heads_after(&mut self, edits: Vec<(Range<usize>, String)>) {
        let old = self.carets.clone();
        let e2 = edits.clone();
        self.commit(
            edits,
            move |_, _| {
                let map = |p: usize| {
                    p + e2
                        .iter()
                        .filter(|(r, _)| r.start <= p)
                        .map(|(_, s)| s.chars().count())
                        .sum::<usize>()
                };
                old.iter()
                    .map(|c| Caret { head: map(c.head), anchor: map(c.anchor), goal: c.goal })
                    .collect()
            },
            false,
        );
    }

    /// Satırları siler ve metnini döndürür.
    pub fn cut_lines(&mut self) -> String {
        let blocks = self.line_blocks();
        let mut text = String::new();
        let mut edits = Vec::new();
        for (a, b) in blocks {
            let mut r = self.line_span(a, b);
            text.push_str(&self.rope.slice(r.clone()).to_string());
            if b + 1 == self.rope.len_lines() && a > 0 {
                r.start -= 1; // Son satırda önceki satır sonu gider.
            }
            edits.push((r, String::new()));
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        self.commit(edits, |_, p| p.iter().map(|r| Caret::at(r.start)).collect(), false);
        text
    }

    /// Satırları yukarı ya da aşağı taşır.
    pub fn move_lines(&mut self, down: bool) {
        let blocks = self.line_blocks();
        let [(a, b)] = blocks[..] else { return };
        let last = self.rope.len_lines() - 1;
        if (down && b >= last) || (!down && a == 0) {
            return;
        }
        let (x, y) = if down { (a, b + 1) } else { (a - 1, b) };
        let mut lines: Vec<String> = (x..=y).map(|l| self.line(l)).collect();
        let shift = if down {
            lines[lines.len() - 1].chars().count() as isize + 1
        } else {
            -(lines[0].chars().count() as isize + 1)
        };
        if down {
            lines.rotate_right(1)
        } else {
            lines.rotate_left(1)
        }
        let start = self.rope.line_to_char(x);
        let end = self.rope.line_to_char(y) + words::line_len(&self.rope, y);
        let old = self.carets.clone();
        self.commit(
            vec![(start..end, lines.join("\n"))],
            move |_, _| {
                old.iter()
                    .map(|c| Caret {
                        head: (c.head as isize + shift) as usize,
                        anchor: (c.anchor as isize + shift) as usize,
                        goal: c.goal,
                    })
                    .collect()
            },
            false,
        );
    }

    /// Satırları yoruma çevirir ya da yorumdan çıkarır.
    pub fn toggle_comment(&mut self, token: &str) {
        let lines: Vec<usize> = self
            .line_blocks()
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .filter(|&l| !self.line(l).trim().is_empty())
            .collect();
        if lines.is_empty() {
            return;
        }
        let all = lines.iter().all(|&l| self.line(l).trim_start().starts_with(token));
        let min = lines
            .iter()
            .map(|&l| indent::leading(&self.line(l)).chars().count())
            .min()
            .unwrap_or(0);
        let edits = lines
            .iter()
            .map(|&l| {
                let start = self.rope.line_to_char(l);
                if all {
                    let line = self.line(l);
                    let at = start + indent::leading(&line).chars().count();
                    let n = token.chars().count();
                    let space = usize::from(line.trim_start()[token.len()..].starts_with(' '));
                    (at..at + n + space, String::new())
                } else {
                    (start + min..start + min, format!("{token} "))
                }
            })
            .collect();
        self.edit_line_heads(edits);
    }

    /// Seçili satırları ya da bütün metni yeniden girintiler. Sonuç değiştiyse `true`.
    pub fn restructure(&mut self, braces: bool) -> bool {
        let r = if self.has_selection() {
            let b = self.line_blocks();
            self.line_span(b[0].0, b[b.len() - 1].1)
        } else {
            0..self.rope.len_chars()
        };
        let old = self.rope.slice(r.clone()).to_string();
        let base = if r.start == 0 {
            0
        } else {
            old.lines()
                .find(|l| !l.trim().is_empty())
                .map_or(0, |l| indent::columns(indent::leading(l), self.indent.width))
        };
        let new = if braces {
            indent::reindent(&old, self.indent, base)
        } else {
            let from = indent::detect(old.lines()).unwrap_or(self.indent);
            Some(indent::convert(&old, from, self.indent))
        };
        let Some(new) = new else { return false };
        self.set_text_minimal(r.start, &old, &new)
    }

    /// İki metin arasındaki farkı satır bazında uygular; imleç aynı satırda kalır.
    fn set_text_minimal(&mut self, offset: usize, old: &str, new: &str) -> bool {
        if old == new {
            return false;
        }
        let edits = line_edits(old, new)
            .into_iter()
            .map(|(r, s)| (r.start + offset..r.end + offset, s))
            .collect();
        let (line, col) = self.line_col(self.primary().head);
        let map = map_line(old, new, line.saturating_sub(self.rope.char_to_line(offset)));
        let base = self.rope.char_to_line(offset);
        self.commit(edits, |b, _| vec![Caret::at(b.pos_at(base + map, col))], false);
        true
    }

    /// Diskteki yeni içeriğe geçer. Geri alınabilir; değişen satırları döndürür.
    pub fn reload(&mut self, new: &str) -> Vec<Range<usize>> {
        let old = self.text();
        let changed = changed_lines(&old, new);
        self.set_text_minimal(0, &old, new);
        self.mark_saved();
        changed
    }

    // ---- geri alma ----

    /// Geri alma geçmişinin boyu; `join_undo` için işaret olarak saklanır.
    pub fn undo_mark(&mut self) -> usize {
        // Sonraki harfler önceki yazma adımına eklenmez.
        if let Some(t) = self.undo.last_mut() {
            t.typing = false;
        }
        self.undo.len()
    }

    /// İşaretten sonraki bütün değişiklikleri tek geri alma adımı yapar.
    pub fn join_undo(&mut self, mark: usize) {
        if mark >= self.undo.len() {
            return;
        }
        let mut rest = self.undo.split_off(mark).into_iter();
        let mut all = rest.next().unwrap();
        for t in rest {
            all.edits.extend(t.edits);
            (all.id, all.after) = (t.id, t.after);
        }
        all.typing = false;
        self.undo.push(all);
    }

    /// Geçmişteki son değişikliğin başladığı yer.
    pub fn last_edit(&self) -> Option<usize> {
        let e = self.undo.last()?.edits.iter().min_by_key(|e| e.at)?;
        // Satır sonuna eklenen yeni satır, eklendiği satırda başlar.
        Some(e.at + usize::from(e.inserted.starts_with('\n')))
    }

    /// Son değişikliği geri alır.
    pub fn undo(&mut self) -> bool {
        let Some(t) = self.undo.pop() else { return false };
        for e in t.edits.iter().rev() {
            self.raw(e.at, e.inserted.chars().count(), &e.removed);
        }
        self.carets = t.before.clone();
        self.version += 1;
        self.redo.push(t);
        true
    }

    /// Geri alınanı yineler.
    pub fn redo(&mut self) -> bool {
        let Some(t) = self.redo.pop() else { return false };
        for e in &t.edits {
            self.raw(e.at, e.removed.chars().count(), &e.inserted);
        }
        self.carets = t.after.clone();
        self.version += 1;
        self.undo.push(t);
        true
    }
}

/// Satır farkını karakter aralığı düzenlemelerine çevirir.
fn line_edits(old: &str, new: &str) -> Vec<(Range<usize>, String)> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let mut pos = Vec::with_capacity(a.len() + 1);
    let mut p = 0;
    pos.push(0);
    for l in &a {
        p += l.chars().count();
        pos.push(p);
    }
    similar::capture_diff_slices(similar::Algorithm::Myers, &a, &b)
        .into_iter()
        .filter(|o| o.tag() != similar::DiffTag::Equal)
        .map(|o| (pos[o.old_range().start]..pos[o.old_range().end], b[o.new_range()].concat()))
        .collect()
}

/// Yeni metinde değişen satır aralıkları.
pub fn changed_lines(old: &str, new: &str) -> Vec<Range<usize>> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    similar::capture_diff_slices(similar::Algorithm::Myers, &a, &b)
        .into_iter()
        .filter(|o| o.tag() != similar::DiffTag::Equal)
        .map(|o| o.new_range())
        .collect()
}

/// Eski metindeki satırın yeni metindeki yeri.
fn map_line(old: &str, new: &str, line: usize) -> usize {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    for o in similar::capture_diff_slices(similar::Algorithm::Myers, &a, &b) {
        let (x, y) = (o.old_range(), o.new_range());
        if x.contains(&line) {
            let i = line - x.start;
            return if o.tag() == similar::DiffTag::Equal {
                y.start + i
            } else {
                y.start + i.min(y.len().saturating_sub(1))
            };
        }
    }
    b.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` işaretlerinin yerine imleç koyarak tampon kurar.
    fn at(s: &str) -> Buffer {
        // `|` imleci gösterir.
        let mut b = Buffer::from_text(&s.replace('|', ""));
        let mut v = Vec::new();
        let mut n = 0;
        for c in s.chars() {
            if c == '|' { v.push(Caret::at(n)) } else { n += 1 }
        }
        b.set_carets(v);
        b
    }
    /// Metni, imleçlerin yerinde `|` ile gösterir.
    fn show(b: &Buffer) -> String {
        let mut v: Vec<_> = b.carets().iter().map(|c| c.head).collect();
        v.sort();
        let mut s: Vec<char> = b.text().chars().collect();
        for p in v.into_iter().rev() {
            s.insert(p, '|');
        }
        s.into_iter().collect()
    }

    /// Karakter ve kelime silme.
    #[test]
    fn deletion() {
        let mut b = at("foo bar|");
        b.delete_word_left();
        assert_eq!(show(&b), "foo |");
        let mut b = at("|foo bar");
        b.delete_word_right();
        assert_eq!(show(&b), "| bar");
        let mut b = at("a|👩‍💻b");
        b.delete();
        assert_eq!(show(&b), "a|b");
        let mut b = at("ai̇|b");
        b.backspace();
        assert_eq!(show(&b), "a|b");
        let mut b = at("        |x");
        b.indent = Indent::default();
        b.backspace();
        assert_eq!(show(&b), "    |x");
        let mut b = at("a\n|b");
        b.delete_word_left();
        assert_eq!(show(&b), "a|b");
    }

    /// Birden çok imleçle yazma ve geri alma.
    #[test]
    fn multiple_carets() {
        let mut b = at("a|\nb|\n");
        b.type_char('x', true);
        b.type_char('y', true);
        assert_eq!(show(&b), "axy|\nbxy|\n");
        b.undo();
        assert_eq!(show(&b), "a|\nb|\n");
        let mut b = at("ab| ab ab");
        b.add_next_match();
        b.add_next_match();
        b.insert("x");
        assert_eq!(show(&b), "x| x| ab");
    }

    /// Yeni satır ve parantez girintisi kendiliğinden kurulur.
    #[test]
    fn automatic_structure() {
        let mut b = at("fn a() {|}");
        b.newline();
        assert_eq!(show(&b), "fn a() {\n    |\n}");
        let mut b = at("if x:|");
        b.newline();
        assert_eq!(show(&b), "if x:\n    |");
        let mut b = at("fn a() {\n    if x {\n        y\n        |");
        b.type_char('}', false);
        assert_eq!(show(&b), "fn a() {\n    if x {\n        y\n    }|");
        let mut b = at("f|");
        b.type_char('(', true);
        assert_eq!(show(&b), "f(|)");
        b.type_char(')', true);
        assert_eq!(show(&b), "f()|");
        let mut b = at("don|");
        b.type_char('\'', true);
        assert_eq!(show(&b), "don'|");
        let mut b = at("f(|)");
        b.backspace_pair();
        assert_eq!(show(&b), "f|");
    }

    /// Yapıştırılan kod bulunduğu yere göre girintilenir.
    #[test]
    fn paste_keeps_structure() {
        let mut b = at("{\n    |\n}");
        b.paste("if a {\n  b\n}");
        assert_eq!(show(&b), "{\n    if a {\n      b\n    }|\n}");
        let mut b = at("{\n    |\n}");
        b.paste("        x\n            y");
        assert_eq!(show(&b), "{\n    x\n        y|\n}");
        let mut b = at("{\n    |\n}");
        b.paste("if a {\n            b\n        }");
        assert_eq!(show(&b), "{\n    if a {\n        b\n    }|\n}");
    }

    /// Tab ve Shift+Tab seçili satırları kaydırır.
    #[test]
    fn tab_indents() {
        let mut b = Buffer::from_text("a\nb\nc");
        b.select(0..3);
        b.indent();
        assert_eq!(b.text(), "    a\n    b\nc");
        assert_eq!(b.selected_text().unwrap(), "    a\n    b");
        b.dedent();
        assert_eq!(b.text(), "a\nb\nc");
        let mut b = at("ab|");
        b.indent();
        assert_eq!(show(&b), "ab  |");
        let mut b = at("      ab|");
        b.indent.width = 4;
        b.dedent();
        assert_eq!(show(&b), "  ab|");
    }

    /// Satır çoğaltma, taşıma, kesme ve yorumlama.
    #[test]
    fn line_actions() {
        let mut b = at("a\nb|\nc");
        b.duplicate_lines();
        assert_eq!(show(&b), "a\nb\nb|\nc");
        b.move_lines(true);
        assert_eq!(show(&b), "a\nb\nc\nb|");
        assert_eq!(b.cut_lines(), "b\n");
        assert_eq!(show(&b), "a\nb\nc|");
        let mut b = at("  a|\n    b");
        b.select(0..9);
        b.toggle_comment("//");
        assert_eq!(b.text(), "  // a\n  //   b");
        b.toggle_comment("//");
        assert_eq!(b.text(), "  a\n    b");
    }

    /// Geri almak kaydedilmiş duruma dönünce belge temiz sayılır.
    #[test]
    fn dirty_state() {
        let mut b = at("a|");
        assert!(!b.is_dirty());
        b.type_char('x', true);
        assert!(b.is_dirty());
        b.mark_saved();
        b.type_char('y', true);
        assert!(b.is_dirty());
        b.undo();
        assert!(!b.is_dirty());
        assert_eq!(b.text(), "ax");
    }

    /// Diskten yenileme imleci aynı metnin yanında tutar.
    #[test]
    fn reload_keeps_caret() {
        let mut b = at("a\nb\nc|c\n");
        let ch = b.reload("yeni\na\nb\ncc\n");
        assert_eq!(show(&b), "yeni\na\nb\nc|c\n");
        assert_eq!(ch, vec![0..1]);
        assert!(!b.is_dirty());
        b.undo();
        assert_eq!(b.text(), "a\nb\ncc\n");
        assert!(b.is_dirty());
    }

    /// Rastgele değişiklikler geri alınıp yinelenince aynı metin çıkar.
    #[test]
    fn random_undo_redo() {
        let mut seed = 42u64;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let mut b = Buffer::from_text("fn main() {\n    şey(👩‍💻);\n}\n");
        let first = b.text();
        let mut states = vec![(b.text(), b.carets().to_vec())];
        for _ in 0..2000 {
            let len = b.rope().len_chars();
            let v = b.version();
            match rnd(16) {
                0 => b.set_caret(rnd(len + 1), rnd(2) == 0),
                1 => b.add_caret(rnd(len + 1)),
                2 => b.move_carets(
                    [Motion::Up, Motion::Down, Motion::WordLeft, Motion::Right][rnd(4)],
                    rnd(2) == 0,
                ),
                3 => b.newline(),
                4 => b.backspace_pair(),
                5 => b.delete(),
                6 => b.delete_word_left(),
                7 => b.delete_word_right(),
                8 => b.indent(),
                9 => b.dedent(),
                10 => b.duplicate_lines(),
                11 => b.move_lines(rnd(2) == 0),
                12 => b.paste("x {\n  y\n}"),
                13 => {
                    b.cut_lines();
                }
                _ => b.type_char(['a', '{', '}', 'ğ', ' ', '"'][rnd(6)], true),
            }
            if b.version() != v {
                states.push((b.text(), b.carets().to_vec()));
            }
            for c in b.carets() {
                assert!(c.head <= b.rope().len_chars());
            }
        }
        let last = (b.text(), b.carets().to_vec());
        while b.undo() {
            assert!(states.iter().any(|s| s.0 == b.text()));
        }
        assert_eq!(b.text(), first);
        while b.redo() {}
        assert_eq!(b.text(), last.0);
        let _ = last.1;
    }
}
