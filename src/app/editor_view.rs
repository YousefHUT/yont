//! Metin alanının geometrisi ve çizimi: kaydırma, satır bölme, seçim, işaretler.

use crate::git::Hunk;
use crate::syntax::Spans;
use crate::text::{Buffer, Caret, words};
use crate::theme::Theme;
use ratatui::buffer::Buffer as Cells;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Görünümün kaydırma yeri.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scroll {
    /// Üstteki belge satırı.
    pub line: usize,
    /// Bölünmüş satırın kaçıncı parçası.
    pub row: usize,
    /// Yatay kaydırma, sütunla.
    pub col: usize,
}

/// Ekrandaki bir satır; uzun belge satırı birkaç parçaya bölünebilir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// Belge satırı.
    pub line: usize,
    /// Satır içi karakter aralığı.
    pub start: usize,
    /// Parçanın bittiği sütun.
    pub end: usize,
    /// Belge satırının ilk parçası; satır numarası burada görünür.
    pub first: bool,
}

/// Metnin ekrandaki yerleşimi.
#[derive(Debug, Clone, Default)]
pub struct Geometry {
    /// Metnin çizildiği alan.
    pub text: Rect,
    /// Satır numarası sütununun genişliği.
    pub gutter: u16,
    /// Ekrandaki satırlar.
    pub rows: Vec<Row>,
    /// Kaydırma yeri.
    pub scroll: Scroll,
    /// Uzun satırlar bölünüyor.
    pub wrap: bool,
}

/// Satırı genişliğe göre kelime sınırından böler; her parçanın başlangıç karakteri.
pub fn wrap_starts(line: &str, width: usize, tab: usize) -> Vec<usize> {
    let mut out = vec![0];
    if line.len() < width {
        return out;
    }
    let width = width.max(4);
    let (mut chars, mut col, mut brk) = (0, 0, None::<(usize, usize)>);
    let mut row = 0;
    for g in line.graphemes(true) {
        let w = words::cell_width(g, col, tab);
        // Satır sonundaki boşluk taşabilir; erken bölmeye yol açmaz.
        if col + w > width && g != " " {
            // Son boşluktan böl; satırda boşluk yoksa tam sınırdan.
            match brk.filter(|(c, _)| *c > row) {
                Some((c, at)) => {
                    row = c;
                    col -= at;
                }
                None => {
                    row = chars;
                    col = 0;
                }
            }
            out.push(row);
            brk = None;
        }
        chars += g.chars().count();
        col += w;
        if g == " " || g == "\t" || g == "-" || g == "/" {
            brk = Some((chars, col));
        }
    }
    out
}

/// Satırın ekran parçalarının başladığı sütunlar.
fn starts(b: &Buffer, line: usize, width: usize, wrap: bool) -> Vec<usize> {
    if wrap { wrap_starts(&b.line(line), width, b.indent.width) } else { vec![0] }
}

/// Sütunun düştüğü parça.
fn row_of(starts: &[usize], col: usize) -> usize {
    starts.partition_point(|s| *s <= col) - 1
}

/// Verilen satır parçasından `n` parça yukarı çıkar.
fn up(
    b: &Buffer,
    mut line: usize,
    mut row: usize,
    mut n: usize,
    width: usize,
    wrap: bool,
) -> (usize, usize) {
    while n > 0 {
        if row >= n {
            return (line, row - n);
        }
        n -= row + 1;
        if line == 0 {
            return (0, 0);
        }
        line -= 1;
        row = starts(b, line, width, wrap).len() - 1;
    }
    (line, row)
}

/// Görünümü `delta` ekran satırı kaydırır.
pub fn scroll_by(b: &Buffer, s: &mut Scroll, delta: isize, width: usize, wrap: bool) {
    if delta < 0 {
        (s.line, s.row) = up(b, s.line, s.row, -delta as usize, width, wrap);
        return;
    }
    for _ in 0..delta {
        if s.row + 1 < starts(b, s.line, width, wrap).len() {
            s.row += 1;
        } else if s.line + 1 < b.len_lines() {
            s.line += 1;
            s.row = 0;
        }
    }
}

/// İmleç görünür kalacak kadar kaydırır.
pub fn follow(b: &Buffer, s: &mut Scroll, area: Rect, wrap: bool) {
    let (w, h) = (area.width as usize, area.height as usize);
    if h == 0 || w == 0 {
        return;
    }
    let (line, col) = b.line_col(b.primary().head);
    let st = starts(b, line, w, wrap);
    let row = row_of(&st, col);
    let margin = 3.min(h.saturating_sub(1) / 4);
    let low = up(b, line, row, h.saturating_sub(1 + margin), w, wrap);
    let high = up(b, line, row, margin, w, wrap);
    let mut cur = (s.line, s.row);
    if cur < low {
        // Uzak sıçramada imleç ortalanır; yakında yalnızca gerektiği kadar kayar.
        cur = if line > s.line + 2 * h { up(b, line, row, h / 2, w, wrap) } else { low };
    }
    if cur > high {
        cur = if s.line > line + h { up(b, line, row, h / 2, w, wrap) } else { high };
    }
    (s.line, s.row) = cur;
    if wrap {
        s.col = 0;
    } else {
        let v = words::visual_col(&b.line(line), col, b.indent.width);
        let pad = 5.min(w / 4);
        if v < s.col + pad {
            s.col = v.saturating_sub(pad);
        }
        if v + pad >= s.col + w {
            s.col = v + pad + 1 - w;
        }
        if v + pad < w {
            s.col = 0;
        }
    }
}

/// Satır numarası sütununun gereken genişliği.
pub fn gutter_width(b: &Buffer, numbers: bool) -> u16 {
    if numbers { b.len_lines().to_string().len().max(2) as u16 + 3 } else { 2 }
}

/// Alana sığan satırları hesaplar.
pub fn geometry(b: &Buffer, area: Rect, s: Scroll, wrap: bool, numbers: bool) -> Geometry {
    let gutter = gutter_width(b, numbers).min(area.width / 2);
    // Sağdaki sütun kaydırma çubuğudur.
    let text = Rect { x: area.x + gutter, width: area.width.saturating_sub(gutter + 1), ..area };
    let mut rows = Vec::with_capacity(area.height as usize);
    let (mut line, mut skip) = (s.line.min(b.len_lines() - 1), s.row);
    while rows.len() < area.height as usize && line < b.len_lines() {
        let len = words::line_len(b.rope(), line);
        let st = starts(b, line, text.width as usize, wrap);
        for i in skip.min(st.len() - 1)..st.len() {
            if rows.len() == area.height as usize {
                break;
            }
            rows.push(Row {
                line,
                start: st[i],
                end: st.get(i + 1).copied().unwrap_or(len),
                first: i == 0,
            });
        }
        skip = 0;
        line += 1;
    }
    Geometry { text, gutter, rows, scroll: s, wrap }
}

impl Geometry {
    /// Ekran konumundaki karakter indeksi. Metin dışına basılırsa en yakın yer.
    pub fn pos_at(&self, b: &Buffer, x: u16, y: u16) -> usize {
        let Some(last) = self.rows.last() else { return 0 };
        let i = y.saturating_sub(self.text.y) as usize;
        let r = self.rows.get(i).unwrap_or(last);
        if i >= self.rows.len() {
            return b.pos_at(r.line, r.end);
        }
        let part: String = b.line(r.line).chars().skip(r.start).take(r.end - r.start).collect();
        let col = x.saturating_sub(self.text.x) as usize + self.scroll.col;
        let mut c = words::char_at_col(&part, col, b.indent.width);
        // Bölünmüş satırın sonuna basılınca imleç alt parçaya düşmesin.
        let split = self.rows.get(i + 1).is_some_and(|n| n.line == r.line)
            || r.end < words::line_len(b.rope(), r.line);
        if split && c == r.end - r.start && c > 0 {
            c = words::prev_grapheme(&ropey::Rope::from_str(&part), c);
        }
        b.pos_at(r.line, r.start + c)
    }

    /// Metin konumunun ekrandaki yeri; görünmüyorsa `None`.
    pub fn screen_of(&self, b: &Buffer, pos: usize) -> Option<(u16, u16)> {
        let (line, col) = b.line_col(pos);
        let i =
            self.rows.iter().rposition(|r| r.line == line && r.start <= col && (col <= r.end))?;
        let r = self.rows[i];
        let part: String = b.line(line).chars().skip(r.start).take(col - r.start).collect();
        let v =
            words::visual_col(&part, col - r.start, b.indent.width).checked_sub(self.scroll.col)?;
        (v <= self.text.width as usize).then(|| (self.text.x + v as u16, self.text.y + i as u16))
    }
}

/// Bölünmüş satırlarda yukarı/aşağı hareket görsel satıra göredir.
pub fn visual_move(b: &mut Buffer, width: usize, down: bool, extend: bool) {
    let tab = b.indent.width;
    let carets = b
        .carets()
        .iter()
        .map(|c| {
            let (line, col) = b.line_col(c.head);
            let st = starts(b, line, width, true);
            let row = row_of(&st, col);
            let slice = |l: usize, st: &[usize], r: usize| -> String {
                let end = st.get(r + 1).copied().unwrap_or(usize::MAX);
                b.line(l).chars().skip(st[r]).take(end - st[r]).collect()
            };
            let goal = c
                .goal
                .unwrap_or_else(|| words::visual_col(&slice(line, &st, row), col - st[row], tab));
            let (l2, st2, r2) = if down {
                if row + 1 < st.len() {
                    (line, st, row + 1)
                } else if line + 1 < b.len_lines() {
                    (line + 1, starts(b, line + 1, width, true), 0)
                } else {
                    return end_caret(c, b.rope().len_chars(), extend, goal);
                }
            } else if row > 0 {
                (line, st, row - 1)
            } else if line > 0 {
                let s = starts(b, line - 1, width, true);
                let n = s.len() - 1;
                (line - 1, s, n)
            } else {
                return end_caret(c, 0, extend, goal);
            };
            let part = slice(l2, &st2, r2);
            let mut k = words::char_at_col(&part, goal, tab);
            if r2 + 1 < st2.len() && k == part.chars().count() && k > 0 {
                k -= 1;
            }
            end_caret(c, b.pos_at(l2, st2[r2] + k), extend, goal)
        })
        .collect();
    b.set_carets(carets);
}

/// Dikey hareketten sonraki imleç; `goal` istenen sütunu korur.
fn end_caret(c: &Caret, head: usize, extend: bool, goal: usize) -> Caret {
    Caret { head, anchor: if extend { c.anchor } else { head }, goal: Some(goal) }
}

/// Metnin üstüne binen renkler: (karakter aralığı, biçim değişikliği).
pub struct Layer {
    /// Renklenecek karakterler.
    pub range: Range<usize>,
    /// Zemin rengi.
    pub bg: Option<Color>,
    /// Yazı rengi.
    pub fg: Option<Color>,
    /// Alt çizgi rengi.
    pub underline: Option<Color>,
}

/// Editörü çizmek için gerekenler.
pub struct Paint<'a> {
    /// Geçerli tema.
    pub theme: &'a Theme,
    /// Satırın kod renkleri.
    pub spans: &'a dyn Fn(usize) -> Option<Spans>,
    /// Seçim ve arama gibi üst renkler.
    pub layers: Vec<Layer>,
    /// Son commit'e göre değişen parçalar.
    pub hunks: &'a [Hunk],
    /// Bu oturumda ya da dışarıdan değişen satırlar.
    pub marks: &'a [Range<usize>],
    /// Satır başındaki uyarı işareti rengi.
    pub signs: &'a dyn Fn(usize) -> Option<Color>,
    /// Hata ayıklama işareti: satırın simgesi, rengi ve durulan satır olup olmadığı.
    pub stops: &'a dyn Fn(usize) -> Option<(&'static str, Color, bool)>,
    /// Satır numaraları çizilir.
    pub numbers: bool,
    /// Girinti çizgileri çizilir.
    pub guides: bool,
    /// Klavye bu bölmede.
    pub focused: bool,
    /// Kaydırma çubuğu çizilir.
    pub scrollbar: bool,
}

/// Metni, satır numaralarını ve işaretleri çizer.
pub fn draw(cells: &mut Cells, area: Rect, b: &Buffer, g: &Geometry, p: &Paint) {
    let t = p.theme;
    let tab = b.indent.width;
    let caret_line = b.line_col(b.primary().head).0;
    cells.set_style(area, Style::new().bg(t.bg).fg(t.fg));
    let mut heads: Vec<usize> = b.carets().iter().map(|c| c.head).collect();
    heads.pop();
    let mut prev_indent = 0;
    for y in 0..area.height {
        let sy = area.y + y;
        let Some(r) = g.rows.get(y as usize) else {
            if g.gutter > 2 {
                cells.set_string(area.x + g.gutter - 3, sy, "·", Style::new().fg(t.raised));
            }
            continue;
        };
        let cur = r.line == caret_line && p.focused;
        let stop = (p.stops)(r.line);
        let bg = match stop {
            Some((_, c, true)) => mix(c, t.bg, 22),
            _ if cur => t.panel,
            _ => t.bg,
        };
        cells.set_style(Rect { y: sy, height: 1, ..area }, Style::new().bg(bg));
        // Kenar: işaret, satır numarası, Git çubuğu.
        let marked = p.marks.iter().any(|m| m.contains(&r.line));
        if r.first {
            if let Some((s, c, _)) = stop {
                cells.set_string(area.x, sy, s, Style::new().fg(c));
            } else if let Some(c) = (p.signs)(r.line) {
                cells.set_string(area.x, sy, "●", Style::new().fg(c));
            } else if marked {
                cells.set_string(area.x, sy, "◆", Style::new().fg(t.mauve));
            }
            if p.numbers && g.gutter > 3 {
                let n = format!("{:>w$}", r.line + 1, w = g.gutter as usize - 3);
                let fg = if cur {
                    t.accent
                } else if marked {
                    t.mauve
                } else {
                    t.faint
                };
                cells.set_string(area.x + 1, sy, n, Style::new().fg(fg));
            }
        }
        if g.gutter >= 2 {
            let hunk = p.hunks.iter().find(|h| {
                h.new.contains(&r.line)
                    || (h.new.is_empty() && h.new.start == r.line + 1)
                    || (h.new.is_empty() && h.new.start == 0 && r.line == 0)
            });
            if let Some(h) = hunk {
                let (s, c) = if h.new.is_empty() {
                    ("▁", t.red)
                } else if h.old.is_empty() {
                    ("▎", t.green)
                } else {
                    ("▎", t.blue)
                };
                cells.set_string(
                    area.x + g.gutter - 2 + u16::from(p.numbers),
                    sy,
                    s,
                    Style::new().fg(c),
                );
            }
        }
        // Metin.
        let line = b.line(r.line);
        let base = b.rope().line_to_char(r.line);
        let spans = (p.spans)(r.line);
        let mut span_i = 0;
        let mut span_end = spans.as_ref().and_then(|s| s.first()).map_or(usize::MAX, |s| s.len);
        let mut chars = 0;
        let mut col = 0;
        let right = g.scroll.col + g.text.width as usize;
        let indent_cols = crate::text::indent::columns(crate::text::indent::leading(&line), tab);
        let blank = line.trim().is_empty();
        let guide_to = if blank { prev_indent } else { indent_cols };
        if !blank {
            prev_indent = indent_cols;
        }
        let row_layers: Vec<&Layer> = p
            .layers
            .iter()
            .filter(|l| l.range.start <= base + r.end && l.range.end >= base + r.start)
            .collect();
        let text_hits = |i: usize| row_layers.iter().filter(move |l| l.range.contains(&i));
        for gr in line.graphemes(true) {
            let n = gr.chars().count();
            let w = if chars < r.start { 0 } else { words::cell_width(gr, col, tab) };
            while let Some(s) = spans.as_ref()
                && chars >= span_end
                && span_i + 1 < s.len()
            {
                span_i += 1;
                span_end += s[span_i].len;
            }
            if chars >= r.start {
                if chars >= r.end || col >= right {
                    break;
                }
                let mut st = Style::new().fg(t.fg).bg(bg);
                if let Some(s) = spans.as_ref().and_then(|s| s.get(span_i))
                    && chars < span_end
                {
                    st = st.fg(s.fg).add_modifier(s.mods);
                }
                for l in text_hits(base + chars) {
                    if let Some(c) = l.bg {
                        st = st.bg(c);
                    }
                    if let Some(c) = l.fg {
                        st = st.fg(c);
                    }
                    if let Some(c) = l.underline {
                        st = st.fg(c).add_modifier(Modifier::UNDERLINED);
                    }
                }
                if heads.contains(&(base + chars)) && p.focused {
                    st = st.bg(t.accent).fg(t.bg);
                }
                for k in 0..w {
                    let v = col + k;
                    if v < g.scroll.col || v >= right {
                        continue;
                    }
                    let c = &mut cells[(g.text.x + (v - g.scroll.col) as u16, sy)];
                    c.reset();
                    c.set_style(st);
                    if k == 0 {
                        let ctl = gr.chars().next().filter(|c| c.is_control() && *c != '\t');
                        if gr == "\t" {
                            c.set_symbol(" ");
                        } else if ctl.is_some() {
                            c.set_symbol("␍").set_fg(t.faint);
                        } else if v + w <= right {
                            c.set_symbol(gr);
                        }
                    }
                }
            }
            chars += n;
            col += w;
        }
        // Seçim satır sonunu da kapsıyorsa bir hücre boyanır.
        if r.end == line.chars().count() && col >= g.scroll.col && col < right {
            let x = g.text.x + (col - g.scroll.col) as u16;
            if let Some(c) = text_hits(base + r.end).find_map(|l| l.bg) {
                cells[(x, sy)].set_bg(c);
            }
            if heads.contains(&(base + r.end)) && p.focused {
                cells[(x, sy)].set_bg(t.accent);
            }
        }
        if p.guides && r.first && g.scroll.col == 0 {
            for v in (tab..guide_to.max(1)).step_by(tab.max(1)) {
                if v < g.text.width as usize {
                    let c = &mut cells[(g.text.x + v as u16, sy)];
                    if c.symbol() == " " {
                        c.set_symbol("│").set_fg(t.raised);
                    }
                }
            }
            if guide_to > 0 {
                let c = &mut cells[(g.text.x, sy)];
                if c.symbol() == " " {
                    c.set_symbol("│").set_fg(t.raised);
                }
            }
        }
    }
    if p.scrollbar {
        scrollbar(
            cells,
            Rect { x: area.right() - 1, width: 1, ..area },
            b.len_lines(),
            g.scroll.line,
            area.height as usize,
            t,
        );
    }
}

/// Kaydırma çubuğunu çizer; içerik sığıyorsa çizmez.
pub fn scrollbar(cells: &mut Cells, r: Rect, total: usize, top: usize, view: usize, t: &Theme) {
    if total <= view || r.height == 0 {
        return;
    }
    let h = r.height as usize;
    let size = (view * h / total).max(1);
    let at = (top * (h - size)).div_ceil((total - view).max(1)).min(h - size);
    for i in at..at + size {
        cells[(r.x, r.y + i as u16)].set_symbol("▐").set_fg(t.select);
    }
}

/// Kodun kuş bakışı görünümü: her hücre 4 satırı ve yaklaşık 8 sütunu Braille noktalarıyla gösterir.
/// Çizilen ilk satırı döndürür.
#[allow(clippy::too_many_arguments)]
pub fn minimap(
    c: &mut Cells,
    r: Rect,
    b: &Buffer,
    hl: &[Spans],
    view: (usize, usize),
    marks: &[Range<usize>],
    hits: &[Range<usize>],
    t: &Theme,
) -> usize {
    /// Braille karakterindeki noktaların bitleri: satır, sütun.
    const BITS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    let n = b.len_lines();
    let cap = r.height as usize * 4;
    let rows = view.1 - view.0 + 1;
    // Uzun dosyada minimap da kaydırma oranında ilerler.
    let top = if n <= cap {
        0
    } else {
        (view.0 * (n - cap) / n.saturating_sub(rows).max(1)).min(n - cap) / 4 * 4
    };
    let dots = r.width as usize * 2;
    let step = (100 / dots).max(2);
    let tab = b.indent.width;
    let mut hit_lines: Vec<usize> = Vec::new();
    if !hits.is_empty() {
        let (from, to) = (b.pos_at(top, 0), b.pos_at((top + cap).min(n - 1), usize::MAX >> 1));
        hit_lines = hits
            .iter()
            .filter(|h| h.start >= from && h.start <= to)
            .map(|h| b.line_col(h.start).0)
            .collect();
    }
    let bg_of = |l: usize| {
        let lines = l..l + 4;
        let blend = |a: Color, k| mix(a, t.bg, k);
        if hit_lines.iter().any(|h| lines.contains(h)) {
            blend(t.yellow, 45)
        } else if marks.iter().any(|m| m.start < lines.end && m.end > lines.start) {
            blend(t.mauve, 35)
        } else if lines.start <= view.1 && lines.end > view.0 {
            t.raised
        } else {
            t.bg
        }
    };
    let mut bits = vec![0u8; r.width as usize];
    let mut cols: Vec<Option<Color>> = vec![None; r.width as usize];
    for y in 0..r.height as usize {
        let first = top + y * 4;
        bits.fill(0);
        cols.fill(None);
        for (k, bit) in BITS.iter().enumerate() {
            let l = first + k;
            if l >= n {
                break;
            }
            let spans = hl.get(l);
            let (mut si, mut end) =
                (0, spans.and_then(|s| s.first()).map_or(usize::MAX, |s| s.len));
            let mut col = 0;
            for (i, ch) in b.rope().line(l).chars().enumerate().take(dots * step) {
                while let Some(s) = spans
                    && i >= end
                    && si + 1 < s.len()
                {
                    si += 1;
                    end += s[si].len;
                }
                let dot = col / step;
                if dot >= dots {
                    break;
                }
                col += if ch == '\t' { tab } else { 1 };
                if !ch.is_whitespace() {
                    bits[dot / 2] |= bit[dot % 2];
                    let slot = &mut cols[dot / 2];
                    if slot.is_none() {
                        *slot = spans.and_then(|s| s.get(si)).map(|s| s.fg);
                    }
                }
            }
        }
        let bg = if first < n { bg_of(first) } else { t.bg };
        for x in 0..r.width as usize {
            let cell = &mut c[(r.x + x as u16, r.y + y as u16)];
            cell.reset();
            cell.set_bg(bg);
            if bits[x] != 0 {
                let ch = char::from_u32(0x2800 + bits[x] as u32).unwrap_or(' ');
                cell.set_char(ch).set_fg(mix(cols[x].unwrap_or(t.fg), t.bg, 70));
            }
        }
    }
    top
}

/// İki rengi karıştırır; `k` yüzde olarak ilk rengin payıdır.
pub fn mix(a: Color, b: Color, k: u16) -> Color {
    match (a, b) {
        (Color::Rgb(a, b, c), Color::Rgb(x, y, z)) => {
            let m = |p: u8, q: u8| ((p as u16 * k + q as u16 * (100 - k)) / 100) as u8;
            Color::Rgb(m(a, x), m(b, y), m(c, z))
        }
        _ => b,
    }
}

/// Çubukta tıklanan yerin karşılığı olan üst satır.
pub fn scrollbar_line(r: Rect, y: u16, total: usize, view: usize) -> usize {
    let h = (r.height as usize).saturating_sub(1).max(1);
    (y.saturating_sub(r.y) as usize).min(h) * total.saturating_sub(view) / h
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimap imleci izleyerek kayar ve satırları noktalarla gösterir.
    #[test]
    fn minimap_scroll_and_dots() {
        let area = Rect::new(0, 0, 10, 5);
        let mut c = Cells::empty(area);
        let t = &crate::theme::DARK;
        let b = Buffer::from_text(&"abcdefgh\n".repeat(200));
        assert_eq!(minimap(&mut c, area, &b, &[], (0, 9), &[], &[], t), 0);
        assert_eq!((c[(0, 0)].symbol(), c[(1, 0)].symbol()), ("⣿", " "));
        assert_eq!(c[(9, 0)].bg, t.raised);
        assert_eq!(c[(9, 4)].bg, t.bg);
        let top =
            minimap(&mut c, area, &b, &[], (191, 200), std::slice::from_ref(&(196..197)), &[], t);
        assert!((180..=184).contains(&top), "{top}");
        assert_ne!(c[(9, ((196 - top) / 4) as u16)].bg, t.raised);
    }

    /// Uzun satır kelime sınırından, kelime sığmıyorsa ortasından bölünür.
    #[test]
    fn wrapping() {
        assert_eq!(wrap_starts("bir iki üç dört", 8, 4), [0, 8]);
        assert_eq!(wrap_starts("bir iki üç dört", 7, 4), [0, 8]);
        assert_eq!(wrap_starts("bir iki üç dört", 6, 4), [0, 4, 11]);
        assert_eq!(wrap_starts("abcdefghij", 4, 4), [0, 4, 8]);
        assert_eq!(wrap_starts("kısa", 80, 4), [0]);
    }

    /// Ekrandaki her karakterden metne, metinden ekrana dönüş aynı yeri verir.
    #[test]
    fn screen_text_round_trip() {
        for (text, wrap) in [
            ("fn a() {\n\tş漢字 👩‍💻 x\n}\n", false),
            ("çok uzun bir satır daha uzun 漢字 kelime\nikinci satır da böyle uzun\n", true),
        ] {
            let b = Buffer::from_text(text);
            let area = Rect::new(3, 2, 24, 12);
            let g = geometry(&b, area, Scroll::default(), wrap, true);
            let mut pos = 0;
            while pos <= b.rope().len_chars() {
                if let Some((x, y)) = g.screen_of(&b, pos) {
                    assert_eq!(g.pos_at(&b, x, y), pos, "{pos} {x},{y}");
                } else {
                    panic!("{pos} görünmüyor");
                }
                if pos == b.rope().len_chars() {
                    break;
                }
                pos = words::next_grapheme(b.rope(), pos);
            }
        }
    }

    /// İmleç nereye giderse gitsin görünür kalır.
    #[test]
    fn caret_stays_visible() {
        let text: String =
            (0..300).map(|i| format!("satır {i} uzunca bir yazı burada\n")).collect();
        let mut b = Buffer::from_text(&text);
        let area = Rect::new(0, 0, 20, 10);
        for wrap in [false, true] {
            let mut s = Scroll::default();
            for line in [0, 5, 9, 12, 200, 199, 150, 299, 0] {
                b.set_caret(b.pos_at(line, 25), false);
                let g0 = geometry(&b, area, s, wrap, true);
                follow(&b, &mut s, g0.text, wrap);
                let g = geometry(&b, area, s, wrap, true);
                assert!(g.screen_of(&b, b.primary().head).is_some(), "{wrap} {line} {s:?}");
            }
        }
    }

    /// Bölünmüş satırda yukarı ve aşağı, ekrandaki satıra göre gider.
    #[test]
    fn visual_movement() {
        let mut b = Buffer::from_text("bir iki üç dört\nx");
        b.set_caret(1, false);
        visual_move(&mut b, 8, true, false);
        assert_eq!(b.primary().head, 9);
        visual_move(&mut b, 8, true, false);
        visual_move(&mut b, 8, true, false);
        assert_eq!(b.primary().head, 17);
        visual_move(&mut b, 8, false, false);
        assert_eq!(b.primary().head, 9);
    }
}
