//! Grafem ve kelime sınırları. Bütün konumlar `Rope` içindeki karakter indeksidir.

use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Kelime hareketinde karakterin türü.
#[derive(PartialEq, Clone, Copy)]
pub enum Class {
    /// Boşluk.
    Space,
    /// Harf, rakam ya da alt çizgi.
    Word,
    /// Diğer işaretler.
    Punct,
}

/// Karakterin türü.
pub fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' || is_mark(c) {
        Class::Word
    } else {
        Class::Punct
    }
}

/// Önceki harfe eklenen işaretler (ör. `i̇` içindeki nokta) kelimeyi bölmez.
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x200d | 0xfe0f)
}

/// Karakter kelimeye ait.
pub fn is_word(c: char) -> bool {
    class(c) == Class::Word
}

/// Satır sonu hariç satır uzunluğu (karakter).
pub fn line_len(rope: &Rope, line: usize) -> usize {
    let l = rope.line(line);
    let mut n = l.len_chars();
    if n > 0 && l.char(n - 1) == '\n' {
        n -= 1;
        if n > 0 && l.char(n - 1) == '\r' {
            n -= 1;
        }
    }
    n
}

/// Satır sonu hariç satır metni.
pub fn line_text(rope: &Rope, line: usize) -> String {
    rope.line(line).slice(..line_len(rope, line)).to_string()
}

/// Soldaki görünen karakterin başı.
pub fn prev_grapheme(rope: &Rope, pos: usize) -> usize {
    if pos == 0 {
        return 0;
    }
    let line = rope.char_to_line(pos);
    let start = rope.line_to_char(line);
    if pos == start {
        return start - 1 - usize::from(start >= 2 && rope.char(start - 2) == '\r');
    }
    let text = rope.slice(start..pos).to_string();
    let last = text.graphemes(true).next_back().map_or(1, |g| g.chars().count());
    pos - last
}

/// Sağdaki görünen karakterin sonu.
pub fn next_grapheme(rope: &Rope, pos: usize) -> usize {
    let len = rope.len_chars();
    if pos >= len {
        return len;
    }
    let line = rope.char_to_line(pos);
    let end = rope.line_to_char(line) + line_len(rope, line);
    if pos >= end {
        return if line + 1 < rope.len_lines() { rope.line_to_char(line + 1) } else { len };
    }
    // Çok uzun satırın tamamını kopyalamamak için kısa bir pencere yeterlidir.
    let text = rope.slice(pos..end.min(pos + 64)).to_string();
    pos + text.graphemes(true).next().map_or(1, |g| g.chars().count())
}

/// Önceki kelimenin başı.
pub fn word_left(rope: &Rope, pos: usize) -> usize {
    let mut p = pos;
    while p > 0 && class(rope.char(p - 1)) == Class::Space {
        p -= 1;
        // Satır başına gelince dur; kelime silme önceki satırın sözcüğünü yutmasın.
        if rope.char(p) == '\n' {
            return if p + 1 == pos { prev_grapheme(rope, pos) } else { p + 1 };
        }
    }
    if p == 0 {
        return 0;
    }
    let k = class(rope.char(p - 1));
    while p > 0 && class(rope.char(p - 1)) == k {
        p -= 1;
    }
    p
}

/// Sonraki kelimenin sonu.
pub fn word_right(rope: &Rope, pos: usize) -> usize {
    let len = rope.len_chars();
    let mut p = pos;
    while p < len && class(rope.char(p)) == Class::Space {
        if rope.char(p) == '\n' {
            return if p == pos { p + 1 } else { p };
        }
        p += 1;
    }
    if p == len {
        return len;
    }
    let k = class(rope.char(p));
    while p < len && class(rope.char(p)) == k {
        p += 1;
    }
    p
}

/// İmlecin üzerindeki kelimenin aralığı.
pub fn word_at(rope: &Rope, pos: usize) -> (usize, usize) {
    let len = rope.len_chars();
    let (mut a, mut b) = (pos.min(len), pos.min(len));
    while a > 0 && is_word(rope.char(a - 1)) {
        a -= 1;
    }
    while b < len && is_word(rope.char(b)) {
        b += 1;
    }
    (a, b)
}

/// Bir grafemin ekranda kapladığı hücre sayısı.
pub fn cell_width(g: &str, col: usize, tab: usize) -> usize {
    if g == "\t" {
        return tab - col % tab;
    }
    if g.chars().all(|c| c.is_control()) {
        return 1;
    }
    g.width().clamp(1, 2)
}

/// Satırdaki karakter indeksinin görsel sütunu.
pub fn visual_col(line: &str, char_col: usize, tab: usize) -> usize {
    let (mut chars, mut col) = (0, 0);
    for g in line.graphemes(true) {
        if chars >= char_col {
            break;
        }
        chars += g.chars().count();
        col += cell_width(g, col, tab);
    }
    col
}

/// Görsel sütuna en yakın grafem sınırının karakter indeksi.
pub fn char_at_col(line: &str, target: usize, tab: usize) -> usize {
    let (mut chars, mut col) = (0, 0);
    for g in line.graphemes(true) {
        let w = cell_width(g, col, tab);
        if col + w > target {
            // Geniş karakterin sağ yarısına basılırsa sonrasına geç.
            return if w > 1 && target - col >= w.div_ceil(2) && g != "\t" {
                chars + g.chars().count()
            } else {
                chars
            };
        }
        chars += g.chars().count();
        col += w;
    }
    chars
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Birleşik emoji ve harfler tek karakter sayılır.
    #[test]
    fn grapheme_boundaries() {
        let r = Rope::from_str("a👩‍💻i̇b");
        let e = next_grapheme(&r, 1);
        assert_eq!(e, 4);
        assert_eq!(prev_grapheme(&r, 4), 1);
        assert_eq!(next_grapheme(&r, 4), 6);
    }

    /// Kelime hareketi satır başlarında ve noktalamada durur.
    #[test]
    fn word_boundaries() {
        let r = Rope::from_str("let şöyle_bir = x;\n  son");
        assert_eq!(word_right(&r, 0), 3);
        assert_eq!(word_right(&r, 3), 13);
        assert_eq!(word_left(&r, 13), 4);
        assert_eq!(word_left(&r, 19), 18);
        assert_eq!(word_left(&r, 21), 19);
        assert_eq!(word_right(&r, 18), 19);
    }

    /// Sekme ve geniş karakterlerde sütun hesabı geri döner.
    #[test]
    fn visual_column_round_trip() {
        let s = "\tağ漢字x";
        assert_eq!(visual_col(s, 1, 4), 4);
        assert_eq!(visual_col(s, 5, 4), 10);
        for c in 0..=6 {
            assert_eq!(char_at_col(s, visual_col(s, c, 4), 4), c);
        }
    }
}
