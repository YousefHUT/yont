//! Markdown: canlı biçim, bağlantılar, görev kutusu, liste ve tablo yardımları, önizleme.

use crate::preview::{self, Tok};
use crate::syntax::{self, Span};
use crate::theme::Theme;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Color, Modifier, Style};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Bağlantının gösterdiği yer.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// `[[Dosya#Başlık]]` bağlantısı.
    Wiki {
        /// Dosyanın adı.
        file: String,
        /// Dosyadaki başlık.
        heading: Option<String>,
    },
    /// Dosya yolu bağlantısı.
    Path {
        /// Dosyanın yolu.
        file: String,
        /// Dosyadaki başlık.
        heading: Option<String>,
    },
    /// Web adresi.
    Url(String),
}

/// Satır içi biçimin türü.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// Biçim işaretinin kendisi, ör. `**`.
    Marker,
    /// Kalın.
    Bold,
    /// İtalik.
    Italic,
    /// Üstü çizili.
    Strike,
    /// Kod.
    Code,
    /// Bağlantı.
    Link(Target),
}

/// `dosya#başlık` metnini ikiye ayırır.
fn split_heading(s: &str) -> (String, Option<String>) {
    match s.split_once('#') {
        Some((f, h)) => (f.trim().into(), Some(h.trim().into())),
        None => (s.trim().into(), None),
    }
}

/// Bağlantı metnini çözer.
pub fn target(s: &str) -> Target {
    let s = s.trim().trim_start_matches('<').trim_end_matches('>');
    let s = s.split(" \"").next().unwrap_or(s);
    if s.contains("://") || s.starts_with("mailto:") {
        return Target::Url(s.into());
    }
    let (file, heading) = split_heading(&s.replace("%20", " "));
    Target::Path { file, heading }
}

/// Satır içi öğeler: karakter aralığı ve türü. Aralıklar iç içe olabilir.
fn inline(line: &[char]) -> Vec<(Range<usize>, Kind)> {
    let mut out = Vec::new();
    let find = |from: usize, pat: &str| {
        let p: Vec<char> = pat.chars().collect();
        (from..line.len().saturating_sub(p.len() - 1)).find(|&i| line[i..i + p.len()] == p[..])
    };
    let text = |r: Range<usize>| line[r].iter().collect::<String>();
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        let rest = &line[i..];
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == '`' {
            let n = rest.iter().take_while(|c| **c == '`').count();
            if let Some(e) = find(i + n, &"`".repeat(n)) {
                out.push((i..i + n, Kind::Marker));
                out.push((i + n..e, Kind::Code));
                out.push((e..e + n, Kind::Marker));
                i = e + n;
                continue;
            }
            i += n;
            continue;
        }
        if rest.starts_with(&['[', '['])
            && let Some(e) = find(i + 2, "]]")
        {
            let body = text(i + 2..e);
            let (file, heading) = split_heading(body.split('|').next().unwrap_or(""));
            out.push((i..i + 2, Kind::Marker));
            out.push((i + 2..e, Kind::Link(Target::Wiki { file, heading })));
            out.push((e..e + 2, Kind::Marker));
            i = e + 2;
            continue;
        }
        if c == '['
            && let Some(m) = find(i + 1, "](")
            && let Some(e) = find(m + 2, ")")
        {
            out.push((i..i + 1, Kind::Marker));
            out.push((i + 1..m, Kind::Link(target(&text(m + 2..e)))));
            out.push((m..e + 1, Kind::Marker));
            i = e + 1;
            continue;
        }
        if rest.starts_with(&['h', 't', 't', 'p']) && (i == 0 || !line[i - 1].is_alphanumeric()) {
            let mut e = i + rest
                .iter()
                .take_while(|c| !c.is_whitespace() && !"<>\"|".contains(**c))
                .count();
            while e > i && ".,;:!?)'".contains(line[e - 1]) {
                e -= 1;
            }
            let u = text(i..e);
            if u.contains("://") {
                out.push((i..e, Kind::Link(Target::Url(u))));
                i = e;
                continue;
            }
        }
        let mut hit = false;
        for (m, k) in [
            ("**", Kind::Bold),
            ("__", Kind::Bold),
            ("~~", Kind::Strike),
            ("*", Kind::Italic),
            ("_", Kind::Italic),
        ] {
            let n = m.len();
            let mc = m.chars().next().unwrap();
            if rest.iter().take_while(|c| **c == mc).count() < n
                || rest.get(n).is_none_or(|c| c.is_whitespace())
            {
                continue;
            }
            // `snake_case` içindeki alt çizgi biçim değildir.
            if mc == '_' && i > 0 && line[i - 1].is_alphanumeric() {
                continue;
            }
            let Some(e) = (i + n + 1..line.len()).find(|&e| {
                line[e..].iter().take_while(|c| **c == mc).count() >= n
                    && !line[e - 1].is_whitespace()
                    && (mc != '_' || line.get(e + n).is_none_or(|c| !c.is_alphanumeric()))
            }) else {
                continue;
            };
            out.push((i..i + n, Kind::Marker));
            out.push((i + n..e, k));
            for (r, k) in inline(&line[i + n..e]) {
                out.push((r.start + i + n..r.end + i + n, k));
            }
            out.push((e..e + n, Kind::Marker));
            i = e + n;
            hit = true;
            break;
        }
        if !hit {
            i += 1;
        }
    }
    out
}

/// Satır kod bloğu sınırıysa dilin adı.
pub fn fence(line: &str) -> Option<&str> {
    let t = line.trim_start();
    (t.starts_with("```") || t.starts_with("~~~")).then(|| t.trim_start_matches(['`', '~']).trim())
}

/// Her satırın kod bloğu içinde olup olmadığı (çitlerin kendisi dahil değil).
pub fn code_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<bool> {
    let mut inside = false;
    lines
        .map(|l| {
            if fence(l).is_some() {
                inside = !inside;
                false
            } else {
                inside
            }
        })
        .collect()
}

/// Başlık düzeyinin rengi.
pub fn heading_color(level: usize, t: &Theme) -> Color {
    [t.red, t.orange, t.yellow, t.green, t.blue, t.mauve][(level - 1).min(5)]
}

/// Satırın başlık düzeyi, 1–6.
fn heading_level(line: &str) -> Option<usize> {
    let n = line.chars().take_while(|c| *c == '#').count();
    ((1..=6).contains(&n) && line[n..].starts_with([' ', '\t'])).then_some(n)
}

/// Liste maddesinin başındaki işaret.
struct ListMark {
    /// Girintisi.
    indent: usize,
    /// Girinti dahil işaretin uzunluğu (karakter), arkadaki boşluk dahil.
    len: usize,
    /// Numaralı listede sayı.
    number: Option<u64>,
    /// Görev kutusunun yeri ve işaretli olup olmadığı.
    task: Option<(usize, bool)>,
    /// Yeni maddede yinelenecek işaret.
    text: String,
}

/// Satırdaki liste işaretini bulur.
fn list_mark(line: &str) -> Option<ListMark> {
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let b = &line[line.char_indices().nth(indent)?.0..];
    let digits = b.chars().take_while(char::is_ascii_digit).count();
    let (mark, number) = if b.starts_with(['-', '*', '+']) {
        (1, None)
    } else if digits > 0 && digits < 9 && b[digits..].starts_with(['.', ')']) {
        (digits + 1, b[..digits].parse().ok())
    } else {
        return None;
    };
    if !b[mark..].starts_with(' ') {
        return None;
    }
    let text = b[..mark + 1].to_string();
    let after = &b[mark + 1..];
    let task = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|p| after.starts_with(p) || after == p.trim_end())
        .then(|| (indent + mark + 2, !after.starts_with("[ ]")));
    Some(ListMark { indent, len: indent + mark + 1, number, task, text })
}

/// Kod bloğu dışındaki satırın biçimi. İşaretler silikleşir ama yerinde kalır.
pub fn style_line(line: &str, t: &Theme) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut st = vec![(t.fg, Modifier::empty()); chars.len()];
    let mut start = 0;
    if fence(line).is_some() {
        st.fill((t.dim, Modifier::empty()));
        start = chars.len();
    } else if let Some(l) = heading_level(line) {
        st.fill((heading_color(l, t), Modifier::BOLD));
        st[..l].fill((t.faint, Modifier::empty()));
        start = l;
    } else if line.trim_start().starts_with('>') {
        let n = line.chars().take_while(|c| c.is_whitespace() || *c == '>').count();
        st.fill((t.sub, Modifier::ITALIC));
        st[..n].fill((t.accent, Modifier::empty()));
        start = n;
    } else if matches!(line.trim(), "---" | "***" | "___") {
        st.fill((t.faint, Modifier::empty()));
        start = chars.len();
    } else if let Some(m) = list_mark(line) {
        st[m.indent..m.len].fill((t.teal, Modifier::BOLD));
        start = m.len;
        if let Some((at, done)) = m.task {
            st[at - 1..at + 2].fill((if done { t.green } else { t.yellow }, Modifier::BOLD));
            start = at + 2;
            if done {
                st[start..].fill((t.dim, Modifier::CROSSED_OUT));
            }
        }
    } else if line.trim_start().starts_with('|') {
        for (i, c) in chars.iter().enumerate() {
            if matches!(c, '|') || line.chars().all(|c| "|-: \t".contains(c)) {
                st[i].0 = t.faint;
            }
        }
    }
    for (r, k) in inline(&chars[start..]) {
        for s in &mut st[r.start + start..r.end + start] {
            match k {
                Kind::Marker => *s = (t.faint, Modifier::empty()),
                Kind::Bold => s.1 |= Modifier::BOLD,
                Kind::Italic => s.1 |= Modifier::ITALIC,
                Kind::Strike => s.1 |= Modifier::CROSSED_OUT,
                Kind::Code => s.0 = t.green,
                Kind::Link(_) => *s = (t.blue, s.1 | Modifier::UNDERLINED),
            }
        }
    }
    let mut out: Vec<Span> = Vec::new();
    for (fg, mods) in st {
        match out.last_mut() {
            Some(l) if l.fg == fg && l.mods == mods => l.len += 1,
            _ => out.push(Span { len: 1, fg, mods }),
        }
    }
    out
}

/// Sütundaki bağlantı. `[metin](hedef)` içinde hedefin üstü de sayılır.
pub fn link_at(line: &str, col: usize) -> Option<Target> {
    let chars: Vec<char> = line.chars().collect();
    let v = inline(&chars);
    v.iter().enumerate().find_map(|(i, (r, k))| {
        let Kind::Link(t) = k else { return None };
        let end = v
            .get(i + 1)
            .filter(|(n, k)| *k == Kind::Marker && n.start == r.end)
            .map_or(r.end, |(n, _)| n.end);
        (r.start.saturating_sub(1) <= col && col < end).then(|| t.clone())
    })
}

/// Satırdaki bağlantılar.
pub fn links(line: &str) -> Vec<Target> {
    let chars: Vec<char> = line.chars().collect();
    inline(&chars)
        .into_iter()
        .filter_map(|(_, k)| if let Kind::Link(t) = k { Some(t) } else { None })
        .collect()
}

/// Bağlantının gösterdiği proje dosyası. `from` ve sonuç köke göre yoldur.
pub fn resolve<'a>(t: &Target, from: &str, files: &'a [String]) -> Option<&'a String> {
    match t {
        Target::Url(_) => None,
        Target::Wiki { file, .. } | Target::Path { file, .. } if file.is_empty() => {
            files.iter().find(|f| *f == from)
        }
        Target::Wiki { file, .. } => {
            let want = file.to_lowercase();
            let ok = |f: &String| {
                let l = f.to_lowercase();
                let stem = l.rsplit_once('.').map_or(l.as_str(), |(s, _)| s);
                [l.as_str(), stem].iter().any(|s| *s == want || s.ends_with(&format!("/{want}")))
            };
            files.iter().filter(|f| ok(f)).min_by_key(|f| (!f.ends_with(".md"), f.len()))
        }
        Target::Path { file, .. } => {
            let mut parts: Vec<&str> =
                if file.starts_with('/') { Vec::new() } else { from.split('/').collect() };
            parts.pop();
            for p in file.split('/') {
                match p {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    p => parts.push(p),
                }
            }
            let full = parts.join("/");
            files.iter().find(|f| **f == full)
        }
    }
}

/// Başlıklar: (satır, metin, düzey).
pub fn headings(text: &str) -> Vec<(usize, String, usize)> {
    let code = code_lines(text.lines());
    text.lines()
        .enumerate()
        .filter(|(i, _)| !code[*i])
        .filter_map(|(i, l)| {
            heading_level(l).map(|n| (n, l[n..].trim().trim_end_matches('#').trim().to_string(), i))
        })
        .collect()
}

/// Başlığın bağlantılarda kullanılan biçimi.
fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Başlığın bulunduğu satır.
pub fn heading_line(text: &str, h: &str) -> Option<usize> {
    let want = slug(h);
    headings(text).into_iter().find(|(_, t, _)| slug(t) == want).map(|(_, _, l)| l)
}

/// Görev kutusunun yeni işareti: (karakter konumu, karakter).
pub fn toggle_task(line: &str) -> Option<(usize, char)> {
    list_mark(line)?.task.map(|(at, done)| (at, if done { ' ' } else { 'x' }))
}

/// Listede Enter'ın ne yapacağı.
#[derive(Debug, PartialEq)]
pub enum Continue {
    /// Yeni satırın başına yazılacak işaret.
    Prefix(String),
    /// Boş madde: bu kadar karakter silinir, liste biter.
    Clear(usize),
}

/// İmlecin satırı listeyse Enter'ın yapacağı iş.
pub fn continue_list(line: &str, col: usize) -> Option<Continue> {
    if let Some(m) = list_mark(line) {
        if col < m.len {
            return None;
        }
        let used = m.task.map_or(m.len, |(at, _)| at + 3);
        if line.chars().skip(used).all(char::is_whitespace) {
            return Some(Continue::Clear(line.chars().count()));
        }
        let mark = match m.number {
            Some(n) => format!(
                "{}{} ",
                n + 1,
                m.text.trim_start_matches(|c: char| c.is_ascii_digit()).trim_end()
            ),
            None => m.text,
        };
        let ind: String = line.chars().take(m.indent).collect();
        return Some(Continue::Prefix(format!(
            "{ind}{mark}{}",
            if m.task.is_some() { "[ ] " } else { "" }
        )));
    }
    let q: String = line.chars().take_while(|c| *c == '>' || *c == ' ').collect();
    if q.contains('>') && col >= q.len() {
        return Some(if q.len() == line.len() {
            Continue::Clear(q.len())
        } else {
            Continue::Prefix(q)
        });
    }
    None
}

/// Tablo satırının hücreleri.
fn cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').filter(|s| !s.ends_with('\\')).unwrap_or(t);
    let mut out = vec![String::new()];
    let (mut esc, mut code) = (false, false);
    for c in t.chars() {
        if c == '|' && !esc && !code {
            out.push(String::new());
            continue;
        }
        if c == '`' {
            code = !code;
        }
        esc = c == '\\' && !esc;
        out.last_mut().unwrap().push(c);
    }
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

/// Tablo satırlarını eşit genişliğe getirir. İkinci satır ayraç değilse tablo sayılmaz.
pub fn align_table(lines: &[String]) -> Option<Vec<String>> {
    let rows: Vec<Vec<String>> = lines.iter().map(|l| cells(l)).collect();
    let sep = rows.get(1)?;
    if !sep.iter().all(|c| c.contains('-') && c.chars().all(|c| c == '-' || c == ':')) {
        return None;
    }
    let n = rows.iter().map(Vec::len).max()?;
    let w: Vec<usize> = (0..n)
        .map(|i| {
            rows.iter()
                .enumerate()
                .filter(|(r, _)| *r != 1)
                .map(|(_, r)| r.get(i).map_or(0, |c| c.width()))
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect();
    let ind: String = lines[0].chars().take_while(|c| c.is_whitespace()).collect();
    Some(
        rows.iter()
            .enumerate()
            .map(|(r, row)| {
                let body: Vec<String> = (0..n)
                    .map(|i| {
                        let s = sep.get(i).map_or("-", String::as_str);
                        let (l, rt) = (s.starts_with(':'), s.ends_with(':') && s.len() > 1);
                        if r == 1 {
                            return format!(
                                "{}{}{}",
                                if l { ":" } else { "-" },
                                "-".repeat(w[i] - 2),
                                if rt { ":" } else { "-" }
                            );
                        }
                        let c = row.get(i).map_or("", String::as_str);
                        let pad = w[i] - c.width();
                        let left = if l && rt {
                            pad / 2
                        } else if rt {
                            pad
                        } else {
                            0
                        };
                        format!("{}{c}{}", " ".repeat(left), " ".repeat(pad - left))
                    })
                    .collect();
                format!("{ind}| {} |", body.join(" | "))
            })
            .collect(),
    )
}

// ---- önizleme ----

/// Önizlemede tıklanabilen iş.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Bağlantıyı açar.
    Open(Target),
    /// Kaynak satırındaki görev kutusu.
    Task(usize),
}

/// Önizlemenin bir satırı.
#[derive(Debug, Clone, Default)]
pub struct PLine {
    /// Yazılar ve biçimleri.
    pub spans: Vec<(String, Style)>,
    /// Kaynaktaki satır; önizleme bununla editörü izler.
    pub src: usize,
    /// Tıklanabilir sütunlar ve yaptıkları iş.
    pub actions: Vec<(Range<usize>, Action)>,
}

/// Önizleme satırlarını genişliğe göre kuran yardımcı.
pub struct Out<'a> {
    /// Biten satırlar.
    pub lines: Vec<PLine>,
    /// Kullanılabilir sütun sayısı.
    pub width: usize,
    /// Satır başı ekleri: (ilk satır, devam satırları, biçim).
    pub prefix: Vec<(String, String, Style)>,
    /// Sıradaki satır maddenin ilk satırı; işareti gösterir.
    pub first: bool,
    /// Yazılmakta olan satır.
    pub cur: PLine,
    /// Yazılmakta olan satırın sütunu.
    pub col: usize,
    /// Renkler.
    t: &'a Theme,
}

impl<'a> Out<'a> {
    /// Boş çıktı.
    pub fn new(width: usize, t: &'a Theme) -> Self {
        Self {
            lines: Vec::new(),
            width: width.max(8),
            prefix: Vec::new(),
            first: false,
            cur: PLine::default(),
            col: 0,
            t,
        }
    }
    /// Kaynaktaki `src` satırına ait yeni satır başlatır.
    pub fn begin(&mut self, src: usize) {
        self.cur = PLine { src, ..Default::default() };
        self.col = 0;
        let n = self.prefix.len();
        for i in 0..n {
            let (f, r, s) = self.prefix[i].clone();
            let p = if self.first && i == n - 1 { f } else { r };
            self.col += p.width();
            self.cur.spans.push((p, s));
        }
        self.first = false;
    }
    /// Satırı bitirir.
    pub fn end(&mut self) {
        self.lines.push(std::mem::take(&mut self.cur));
        self.col = 0;
    }
    /// Araya tek boş satır koyar.
    pub fn blank(&mut self, src: usize) {
        if self
            .lines
            .last()
            .is_some_and(|l| l.spans.iter().any(|s| !s.0.trim_matches([' ', '▎', '─']).is_empty()))
        {
            let f = std::mem::replace(&mut self.first, false);
            self.begin(src);
            self.end();
            self.first = f;
        }
    }
    /// Metni gerektiğinde bölerek yazar.
    pub fn text(&mut self, s: &str, style: Style, act: Option<&Action>, src: usize) {
        let base: usize = self.prefix.iter().map(|p| p.1.width()).sum();
        for w in s.split_word_bounds() {
            let n = w.width();
            if self.col + n > self.width && self.col > base {
                self.end();
                self.begin(src);
                if w.trim().is_empty() {
                    continue;
                }
            }
            for part in chunks(
                w,
                self.width.saturating_sub(self.col).max(1),
                self.width.saturating_sub(base).max(1),
            ) {
                let n = part.width();
                if self.col + n > self.width && self.col > base {
                    self.end();
                    self.begin(src);
                }
                if let Some(a) = act {
                    match self.cur.actions.last_mut() {
                        Some((r, b)) if b == a && r.end == self.col => r.end += n,
                        _ => self.cur.actions.push((self.col..self.col + n, a.clone())),
                    }
                }
                self.col += n;
                match self.cur.spans.last_mut() {
                    Some(l) if l.1 == style => l.0.push_str(part),
                    _ => self.cur.spans.push((part.into(), style)),
                }
            }
        }
    }
}

/// Satıra sığmayan uzun sözcüğü böler.
fn chunks(w: &str, first: usize, rest: usize) -> Vec<&str> {
    if w.width() <= first.max(rest) {
        return vec![w];
    }
    let (mut out, mut start, mut n, mut lim) = (Vec::new(), 0, 0, first);
    for (i, g) in w.grapheme_indices(true) {
        if n + g.width() > lim && i > start {
            out.push(&w[start..i]);
            (start, n, lim) = (i, 0, rest);
        }
        n += g.width();
    }
    out.push(&w[start..]);
    out
}

/// Markdown metnini önizleme satırlarına çevirir.
pub fn render_preview(text: &str, width: usize, t: &Theme) -> Vec<PLine> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let line_of = |b: usize| starts.partition_point(|s| *s <= b) - 1;
    let mut o = Out::new(width, t);
    // `[[bağ]]` CommonMark'ta yoktur; normal bağa çevrilmeden, metin olayında tanınır.
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut style = vec![Style::new().fg(t.fg)];
    let mut link: Option<Action> = None;
    let mut outer: Option<Action> = None;
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut code: Option<(String, String)> = None;
    let mut table: Vec<Vec<String>> = Vec::new();
    let (mut in_cell, mut meta, mut open) = (false, false, false);
    let mut html: Option<String> = None;
    // Arasında Markdown bulunan etiketler (`<div align="center">`): ad, ortalı mı, ilk satır.
    let mut around: Vec<(String, bool, usize)> = Vec::new();
    // Metin içinde açılıp henüz kapanmamış etiketler; her biri `style`'a bir biçim ekler.
    let mut tags: Vec<String> = Vec::new();
    for (ev, r) in Parser::new_ext(text, opts).into_offset_iter() {
        let src = line_of(r.start);
        let cur = *style.last().unwrap();
        // Sıkı listede paragraf olayı gelmez; satır ilk metinde açılır.
        if !open
            && !in_cell
            && code.is_none()
            && !meta
            && matches!(
                ev,
                Event::Text(_)
                    | Event::Code(_)
                    | Event::TaskListMarker(_)
                    | Event::Start(
                        Tag::Link { .. } | Tag::Strong | Tag::Emphasis | Tag::Image { .. }
                    )
            )
        {
            o.begin(src);
            open = true;
        }
        let close = |o: &mut Out, open: &mut bool| {
            if std::mem::take(open) {
                o.end();
            }
        };
        // Kapanışı unutulan etiket sonraki paragrafa taşmaz.
        if matches!(
            ev,
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::TableCell)
        ) {
            for t in tags.drain(..) {
                style.pop();
                if t == "a" {
                    link = None;
                }
            }
        }
        match ev {
            Event::Start(Tag::HtmlBlock) => html = Some(String::new()),
            Event::Html(s) => html.get_or_insert_default().push_str(&s),
            Event::End(TagEnd::HtmlBlock) => {
                close(&mut o, &mut open);
                let s = html.take().unwrap_or_default();
                let from = o.lines.len();
                html_block(&mut o, &s, src, t, lists.is_empty());
                let mut own: Vec<(String, bool)> = Vec::new();
                for (k, _) in preview::tokens(&s) {
                    match k {
                        // `<p>` boş satırda kendiliğinden biter.
                        Tok::Open { tag, attrs, closed }
                            if !closed && tag != "p" && preview::known(&tag) =>
                        {
                            let mid = preview::centered(&tag, &attrs);
                            own.push((tag, mid));
                        }
                        Tok::Close(tag) => {
                            if let Some(i) = own.iter().rposition(|x| x.0 == tag) {
                                own.truncate(i);
                            } else if let Some(i) = around.iter().rposition(|x| x.0 == tag) {
                                for (_, _, from) in around.drain(i..).filter(|x| x.1) {
                                    preview::center(&mut o.lines[from..], o.width);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                around.extend(own.into_iter().map(|(t, mid)| (t, mid, from)));
            }
            Event::InlineHtml(s) => {
                let raw = match preview::tokens(&s).into_iter().next().map(|k| k.0) {
                    Some(Tok::Open { tag, attrs, .. }) if preview::known(&tag) => {
                        if in_cell {
                            match tag.as_str() {
                                "br" => push_cell(&mut table, " "),
                                "img" => push_cell(&mut table, &preview::image(&attrs).0),
                                _ => {}
                            }
                        } else if tag == "br" {
                            if !open {
                                o.begin(src);
                            }
                            o.end();
                            open = false;
                        } else if tag == "img" {
                            if !std::mem::replace(&mut open, true) {
                                o.begin(src);
                            }
                            let (label, act) = preview::image(&attrs);
                            let act = link.clone().or(act);
                            o.text(&label, cur.fg(t.mauve), act.as_ref(), src);
                        } else if let Some(st) = preview::inline_style(&tag, cur, t) {
                            if tag == "a" {
                                link = attrs.get("href").map(|h| Action::Open(target(h)));
                            }
                            style.push(st);
                            tags.push(tag);
                        }
                        false
                    }
                    Some(Tok::Close(tag)) if preview::known(&tag) => {
                        if let Some(i) = tags.iter().rposition(|x| *x == tag) {
                            for t in tags.drain(i..) {
                                style.pop();
                                if t == "a" {
                                    link = None;
                                }
                            }
                        }
                        false
                    }
                    // Açıklama satırı.
                    None => false,
                    _ => true,
                };
                // `Vec<String>` gibi HTML olmayan söz yazıldığı gibi kalır.
                if raw && in_cell {
                    push_cell(&mut table, &s);
                } else if raw {
                    if !std::mem::replace(&mut open, true) {
                        o.begin(src);
                    }
                    o.text(&s, cur, link.as_ref(), src);
                }
            }
            Event::Start(tag) => match tag {
                Tag::Paragraph => {
                    close(&mut o, &mut open);
                    if lists.is_empty() || !o.first {
                        o.blank(src);
                    }
                }
                Tag::Heading { level, .. } => {
                    close(&mut o, &mut open);
                    o.blank(src);
                    let n = level as usize;
                    style.push(Style::new().fg(heading_color(n, t)).add_modifier(Modifier::BOLD));
                    o.begin(src);
                    open = true;
                    if n > 2 {
                        o.text(
                            &format!("{} ", "›".repeat(n - 2)),
                            Style::new().fg(t.faint),
                            None,
                            src,
                        );
                    }
                }
                Tag::BlockQuote(_) => {
                    close(&mut o, &mut open);
                    o.blank(src);
                    o.prefix.push(("▎ ".into(), "▎ ".into(), Style::new().fg(t.accent)));
                    style.push(cur.fg(t.sub).add_modifier(Modifier::ITALIC));
                }
                Tag::CodeBlock(k) => {
                    close(&mut o, &mut open);
                    o.blank(src);
                    let lang = if let CodeBlockKind::Fenced(l) = k {
                        l.split([',', ' ']).next().unwrap_or("").to_string()
                    } else {
                        String::new()
                    };
                    code = Some((lang, String::new()));
                }
                Tag::List(n) => {
                    close(&mut o, &mut open);
                    if lists.is_empty() {
                        o.blank(src);
                    }
                    lists.push(n);
                }
                Tag::Item => {
                    close(&mut o, &mut open);
                    let depth = lists.len();
                    let b = match lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            format!("{}. ", *n - 1)
                        }
                        _ => format!("{} ", ["•", "◦", "▪"][(depth.max(1) - 1) % 3]),
                    };
                    let pad = " ".repeat(b.width());
                    o.prefix.push((b, pad, Style::new().fg(t.teal)));
                    o.first = true;
                }
                Tag::Emphasis => style.push(cur.add_modifier(Modifier::ITALIC)),
                Tag::Strong => style.push(cur.add_modifier(Modifier::BOLD)),
                Tag::Strikethrough => style.push(cur.add_modifier(Modifier::CROSSED_OUT)),
                Tag::Link { dest_url, link_type, .. } => {
                    let tg = if matches!(link_type, pulldown_cmark::LinkType::WikiLink { .. }) {
                        let (file, heading) = split_heading(&dest_url);
                        Target::Wiki { file, heading }
                    } else {
                        target(&dest_url)
                    };
                    link = Some(Action::Open(tg));
                    style.push(cur.fg(t.blue).add_modifier(Modifier::UNDERLINED));
                }
                Tag::Image { dest_url, .. } => {
                    // Bağlantının içindeki görsel bağlantıya götürür.
                    outer = link.clone();
                    link.get_or_insert_with(|| Action::Open(target(&dest_url)));
                    style.push(cur.fg(t.mauve));
                    o.text("▣ ", cur.fg(t.mauve), link.as_ref(), src);
                }
                Tag::Table(_) => {
                    close(&mut o, &mut open);
                    o.blank(src);
                    table.clear();
                }
                Tag::TableHead | Tag::TableRow => table.push(Vec::new()),
                Tag::TableCell => {
                    in_cell = true;
                    if let Some(r) = table.last_mut() {
                        r.push(String::new());
                    }
                }
                Tag::MetadataBlock(_) => meta = true,
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Heading(l) => {
                    style.pop();
                    close(&mut o, &mut open);
                    if l <= HeadingLevel::H2 {
                        o.begin(src);
                        let n = o.width.saturating_sub(o.col);
                        o.text(&"─".repeat(n), Style::new().fg(t.raised), None, src);
                        o.end();
                    }
                }
                TagEnd::Paragraph => close(&mut o, &mut open),
                TagEnd::BlockQuote(_) => {
                    close(&mut o, &mut open);
                    style.pop();
                    o.prefix.pop();
                }
                TagEnd::CodeBlock => {
                    if let Some((lang, body)) = code.take() {
                        let hl = syntax::syntax_by_token(&lang)
                            .filter(|_| !lang.is_empty())
                            .map(|s| syntax::highlight_text(&body, s, t.syntax));
                        let bg = Style::new().bg(t.deep).fg(t.fg);
                        for (i, l) in body.lines().enumerate() {
                            o.begin(src + 1 + i);
                            let l = l.replace('\t', "    ");
                            let max = o.width.saturating_sub(o.col + 2);
                            let mut row: Vec<(String, Style)> = vec![(" ".into(), bg)];
                            let mut used = 0;
                            let mut it = l.graphemes(true);
                            let spans = hl
                                .as_ref()
                                .and_then(|h| h.get(i))
                                .map_or(vec![(usize::MAX, t.fg)], |s| {
                                    s.iter().map(|s| (s.len, s.fg)).collect()
                                });
                            'l: for (n, fg) in spans {
                                let mut k = 0;
                                let mut part = String::new();
                                while k < n {
                                    let Some(g) = it.next() else { break };
                                    if used + g.width() > max {
                                        row.push((part, bg.fg(fg)));
                                        break 'l;
                                    }
                                    used += g.width();
                                    k += g.chars().count();
                                    part.push_str(g);
                                }
                                row.push((part, bg.fg(fg)));
                            }
                            row.push((" ".repeat(max.saturating_sub(used) + 1), bg));
                            o.cur.spans.extend(row);
                            o.end();
                        }
                    }
                }
                TagEnd::List(_) => {
                    close(&mut o, &mut open);
                    lists.pop();
                }
                TagEnd::Item => {
                    // Boş madde de görünür.
                    if o.first {
                        o.begin(src);
                        open = true;
                    }
                    close(&mut o, &mut open);
                    o.prefix.pop();
                }
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                    style.pop();
                }
                TagEnd::Link => {
                    style.pop();
                    link = None;
                }
                TagEnd::Image => {
                    style.pop();
                    link = outer.take();
                }
                TagEnd::TableCell => in_cell = false,
                TagEnd::Table => render_table(&mut o, &std::mem::take(&mut table), src),
                TagEnd::MetadataBlock(_) => meta = false,
                _ => {}
            },
            Event::Text(s) if code.is_some() => code.as_mut().unwrap().1.push_str(&s),
            Event::Text(_) if meta => {}
            Event::Text(s) if in_cell => push_cell(&mut table, &s),
            Event::Code(s) if in_cell => push_cell(&mut table, &s),
            Event::Text(s) => o.text(&s, cur, link.as_ref(), src),
            Event::Code(s) => o.text(&s, cur.fg(t.green).bg(t.deep), link.as_ref(), src),
            Event::TaskListMarker(done) => {
                let s = Style::new()
                    .fg(if done { t.green } else { t.yellow })
                    .add_modifier(Modifier::BOLD);
                o.text(if done { "[x]" } else { "[ ]" }, s, Some(&Action::Task(src)), src);
                o.text(" ", cur, None, src);
            }
            // `<br>`den sonraki satır sonu yeni satırın başına boşluk bırakmaz.
            Event::SoftBreak if !open => {}
            Event::SoftBreak => o.text(" ", cur, None, src),
            Event::HardBreak => {
                close(&mut o, &mut open);
                o.begin(src + 1);
                open = true;
            }
            Event::Rule => {
                close(&mut o, &mut open);
                o.blank(src);
                o.begin(src);
                let n = o.width.saturating_sub(o.col);
                o.text(&"─".repeat(n), Style::new().fg(t.faint), None, src);
                o.end();
            }
            _ => {}
        }
    }
    if open {
        o.end();
    }
    for (_, _, from) in around.into_iter().filter(|x| x.1) {
        preview::center(&mut o.lines[from..], o.width);
    }
    o.lines
}

/// HTML bloğunu bulunduğu listenin ya da alıntının içine çizer.
fn html_block(o: &mut Out, s: &str, src: usize, t: &Theme, gap: bool) {
    let used: usize = o.prefix.iter().map(|p| p.1.width()).sum();
    let mut lines = preview::fragment(s, o.width.saturating_sub(used), t);
    let foreign =
        |k: &Tok| matches!(k, Tok::Open { tag, .. } | Tok::Close(tag) if !preview::known(tag));
    if lines.is_empty() && preview::tokens(s).iter().any(|k| foreign(&k.0)) {
        // HTML olmayan etiket (`<Bilesen>`) kaybolmaz, yazıldığı gibi gösterilir.
        lines = s
            .lines()
            .enumerate()
            .map(|(i, l)| PLine {
                spans: vec![(l.chars().take(o.width - used).collect(), Style::new().fg(t.dim))],
                src: i,
                ..Default::default()
            })
            .collect();
    }
    if gap && !lines.is_empty() {
        o.blank(src);
    }
    for l in lines {
        o.begin(src + l.src);
        let at = o.col;
        o.cur.spans.extend(l.spans);
        o.cur.actions.extend(l.actions.into_iter().map(|(r, a)| (r.start + at..r.end + at, a)));
        o.end();
    }
}

/// Metni tablonun son hücresine ekler.
fn push_cell(t: &mut [Vec<String>], s: &str) {
    if let Some(c) = t.last_mut().and_then(|r| r.last_mut()) {
        c.push_str(s);
    }
}

/// Tabloyu genişliğe sığdırarak yazar.
pub fn render_table(o: &mut Out, rows: &[Vec<String>], src: usize) {
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    if n == 0 {
        return;
    }
    let mut w: Vec<usize> = (0..n)
        .map(|i| rows.iter().map(|r| r.get(i).map_or(0, |c| c.width())).max().unwrap_or(0).max(1))
        .collect();
    let avail = o.width.saturating_sub(3 * (n - 1)).max(n);
    // En geniş sütun küçülür; dar sütunlar okunur kalır.
    while w.iter().sum::<usize>() > avail {
        let i = (0..n).max_by_key(|i| w[*i]).unwrap();
        if w[i] <= 1 {
            break;
        }
        w[i] -= 1;
    }
    let faint = Style::new().fg(o.t.faint);
    for (ri, r) in rows.iter().enumerate() {
        let wrapped: Vec<Vec<String>> =
            (0..n).map(|i| wrap(r.get(i).map_or("", String::as_str), w[i])).collect();
        let st = Style::new()
            .fg(if ri == 0 { o.t.accent } else { o.t.fg })
            .add_modifier(if ri == 0 { Modifier::BOLD } else { Modifier::empty() });
        for l in 0..wrapped.iter().map(Vec::len).max().unwrap_or(1) {
            o.begin(src + if ri == 0 { 0 } else { ri + 1 });
            for i in 0..n {
                let c = wrapped[i].get(l).map_or("", String::as_str);
                if i > 0 {
                    o.cur.spans.push((" │ ".into(), faint));
                }
                o.cur
                    .spans
                    .push((format!("{c}{}", " ".repeat(w[i].saturating_sub(c.width()))), st));
            }
            o.end();
        }
        if ri == 0 {
            o.begin(src + 1);
            o.cur
                .spans
                .push((w.iter().map(|n| "─".repeat(*n)).collect::<Vec<_>>().join("─┼─"), faint));
            o.end();
        }
    }
}

/// Metni sözcük sınırlarından böler.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut n = 0;
    for w in s.split_word_bounds() {
        for p in chunks(w, width.saturating_sub(n).max(1), width.max(1)) {
            if n + p.width() > width && n > 0 {
                out.push(String::new());
                n = 0;
                if p.trim().is_empty() {
                    continue;
                }
            }
            out.last_mut().unwrap().push_str(p);
            n += p.width();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::DARK;

    /// Satırların biçimsiz metni.
    fn plain(l: &[PLine]) -> Vec<String> {
        l.iter()
            .map(|l| {
                l.spans.iter().map(|s| s.0.as_str()).collect::<String>().trim_end().to_string()
            })
            .collect()
    }

    /// Renklendirme satırın karakter sayısını değiştirmez.
    #[test]
    fn styling_keeps_length() {
        for l in [
            "# Başlık **k**",
            "- [x] iş `kod`",
            "a [b](c.md) [[d#e|f]] https://x.y/z.",
            "snake_case_ad",
            "> alıntı",
            "",
            "| a | b |",
            "* *",
            "`",
            "**",
            "- [ ]",
        ] {
            let s = style_line(l, &DARK);
            assert_eq!(s.iter().map(|s| s.len).sum::<usize>(), l.chars().count(), "{l}");
        }
        assert_eq!(style_line("snake_case_ad", &DARK).len(), 1);
        assert!(
            style_line("a **k** b", &DARK)
                .iter()
                .any(|s| s.mods.contains(Modifier::BOLD) && s.len == 1)
        );
    }

    /// Bağlantı türleri imlecin yerine göre bulunur.
    #[test]
    fn links() {
        let l = "bak [[Not#Alt Başlık|ad]] ve [m](../a/b%20c.md#x) https://a.b/c.";
        assert_eq!(
            link_at(l, 7),
            Some(Target::Wiki { file: "Not".into(), heading: Some("Alt Başlık".into()) })
        );
        assert_eq!(
            link_at(l, 35),
            Some(Target::Path { file: "../a/b c.md".into(), heading: Some("x".into()) })
        );
        assert_eq!(link_at(l, 60), Some(Target::Url("https://a.b/c".into())));
        assert_eq!(link_at(l, 1), None);
        let files: Vec<String> =
            ["a/b c.md", "docs/Not.md", "docs/x.md", "src/not.rs"].map(String::from).to_vec();
        assert_eq!(resolve(&link_at(l, 7).unwrap(), "docs/x.md", &files).unwrap(), "docs/Not.md");
        assert_eq!(resolve(&link_at(l, 35).unwrap(), "docs/x.md", &files).unwrap(), "a/b c.md");
        assert_eq!(
            heading_line("# A\n```\n# Alt başlık\n```\n## Alt Başlık!\n", "Alt başlık"),
            Some(4)
        );
    }

    /// Görev kutusu, liste sürdürme ve tablo hizalama.
    #[test]
    fn tasks_lists_tables() {
        assert_eq!(toggle_task("  - [ ] iş"), Some((5, 'x')));
        assert_eq!(toggle_task("1. [x] iş"), Some((4, ' ')));
        assert_eq!(toggle_task("- iş"), None);
        assert_eq!(continue_list("  - [x] iş", 9), Some(Continue::Prefix("  - [ ] ".into())));
        assert_eq!(continue_list("9. iş", 5), Some(Continue::Prefix("10. ".into())));
        assert_eq!(continue_list("- ", 2), Some(Continue::Clear(2)));
        assert_eq!(continue_list("> a", 3), Some(Continue::Prefix("> ".into())));
        assert_eq!(continue_list("düz", 3), None);
        let t = ["|a|çok uzun|", "|:-|-:|", "|漢|1|"].map(String::from);
        assert_eq!(
            align_table(&t).unwrap(),
            ["| a   | çok uzun |", "| :-- | -------: |", "| 漢  |        1 |"]
        );
        assert_eq!(align_table(&["|a|".into(), "|b|".into()]), None);
    }

    /// Markdown önizlemesinin satırları.
    #[test]
    fn preview_tab() {
        let md = "# Ad\n\nBir **iki** üç dört beş altı\n\n- [ ] iş\n- b\n  1. c\n\n> al\n\n```rust\nfn a() {}\n```\n\n| x | y |\n|---|---|\n| 1 | 2 |\n";
        let p = render_preview(md, 20, &DARK);
        assert_eq!(
            plain(&p),
            [
                "Ad",
                "────────────────────",
                "Bir iki üç dört beş",
                "altı",
                "",
                "• [ ] iş",
                "• b",
                "  1. c",
                "",
                "▎ al",
                "",
                " fn a() {}",
                "",
                "x │ y",
                "──┼──",
                "1 │ 2"
            ]
        );
        assert_eq!(p[5].actions, vec![(2..5, Action::Task(4))]);
        assert_eq!(p[11].src, 11);
        for w in 8..60 {
            for l in render_preview(md, w, &DARK) {
                assert!(l.spans.iter().map(|s| s.0.width()).sum::<usize>() <= w + 1, "{w}: {l:?}");
            }
        }
    }

    /// Markdown içindeki HTML etiketleri işlenir.
    #[test]
    fn html_tags() {
        let show = |md: &str| plain(&render_preview(md, 30, &DARK));
        // Logo: etiket görünmez, ortalanır, tıklanınca görsel açılır.
        let md = "<p align=\"center\">\n  <img src=\"assets/y.svg\" alt=\"yont logosu\" width=\"96\">\n</p>\n\nmetin\n";
        let p = render_preview(md, 30, &DARK);
        assert_eq!(plain(&p), ["        ▣ yont logosu", "", "metin"]);
        assert_eq!(p[0].actions, vec![(8..21, Action::Open(target("assets/y.svg")))]);
        assert_eq!((p[0].src, p[2].src), (1, 4));
        // Arasında Markdown olan ortalı blok.
        assert_eq!(
            show("<div align=\"center\">\n\n### Ad\n\n<b>alt</b> **x**\n\n</div>\n\nsol\n"),
            ["             › Ad", "", "            alt x", "", "sol"]
        );
        // Metin içi etiketler, satır sonu, tablo, liste.
        let p = render_preview(
            "a <b>k</b> <kbd>F1</kbd><br>\nyeni <a href=\"b.md\">bağ</a>\n",
            30,
            &DARK,
        );
        assert_eq!(plain(&p), ["a k F1", "yeni bağ"]);
        assert!(p[0].spans.iter().any(|s| s.0 == "k" && s.1.add_modifier.contains(Modifier::BOLD)));
        assert_eq!(p[1].actions, vec![(5..8, Action::Open(target("b.md")))]);
        assert_eq!(
            show("| x |\n|---|\n| a<br>b <img src=\"p/r.png\"> |\n"),
            ["x", "───────────", "a b ▣ r.png"]
        );
        assert_eq!(show("- bir\n\n  <b>iki</b>\n"), ["• bir", "", "  iki"]);
        assert_eq!(
            show("<details>\n<summary>Aç</summary>\n\niç\n\n</details>\n"),
            ["Aç", "", "iç"]
        );
        for md in [
            "[![r](a.png)](b.md)\n",
            "<a href=\"b.md\"><img src=\"a.png\" alt=\"r\"></a>\n",
            "x\n<a href=\"b.md\"><img src=\"a.png\" alt=\"r\"></a>\n",
        ] {
            let p = render_preview(md, 30, &DARK);
            let acts: Vec<_> = p.iter().flat_map(|l| &l.actions).map(|a| &a.1).collect();
            assert_eq!(acts, [&Action::Open(target("b.md"))], "{md}");
        }
        // Yorum gizlenir; HTML olmayan söz, kapanmamış etiket ve kod kaybolmaz.
        assert_eq!(
            show("<!-- gizli -->\n\nVec<String> <b>son\n\nsonra\n"),
            ["Vec<String> son", "", "sonra"]
        );
        assert_eq!(show("<table><tr><td>hücre\n\nson\n"), ["hücre", "─────", "son"]);
        assert_eq!(show("<Bilesen>\n"), ["<Bilesen>"]);
        assert_eq!(show("`<b>x</b>`\n\n```html\n<p>y</p>\n```\n"), ["<b>x</b>", "", " <p>y</p>"]);
    }

    /// Bozuk HTML karışımları çökme yaratmaz.
    #[test]
    fn malformed_html_does_not_crash() {
        let parts = [
            "<div align=center>",
            "</div>",
            "<b>",
            "</b>",
            "**",
            "\n\n",
            "ş",
            "<td>",
            "<table>",
            "</a>",
            "<a href=x>",
            "<br>",
            "- ",
            "> ",
            "<img",
            " src='ü'>",
            "<p>",
            "|a|\n|-|\n",
            "`",
            "<!--",
        ];
        let mut n = 7u64;
        for _ in 0..3000 {
            let md: String = (0..14)
                .map(|_| {
                    n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    parts[(n >> 33) as usize % parts.len()]
                })
                .collect();
            for w in [8, 33] {
                render_preview(&md, w, &DARK);
            }
        }
    }
}
