//! Önizleme: Markdown, HTML, CSV/TSV, JSON ve görseller.

use crate::f;
use crate::markdown::{self, Action, Out, PLine, target};
use crate::syntax;
use crate::theme::Theme;
use image::RgbaImage;
use ratatui::style::{Color, Modifier, Style};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use unicode_width::UnicodeWidthStr;

/// Önizlenebilen dosya türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Markdown.
    Markdown,
    /// HTML.
    Html,
    /// Ayırıcısı verilen tablo.
    Csv(char),
    /// JSON.
    Json,
}

/// Uzantının önizleme türü.
pub fn kind(ext: &str) -> Option<Kind> {
    Some(match ext {
        "md" | "markdown" => Kind::Markdown,
        "html" | "htm" | "xhtml" => Kind::Html,
        "csv" => Kind::Csv(','),
        "tsv" => Kind::Csv('\t'),
        "json" | "jsonl" | "geojson" | "webmanifest" => Kind::Json,
        _ => return None,
    })
}

/// Uzantı, açılabilen bir görsel türü.
pub fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
}

/// Önizlenecek en büyük metin.
const MAX: usize = 4 << 20;

/// Metni türüne göre önizleme satırlarına çevirir.
pub fn render(k: Kind, text: &str, width: usize, t: &Theme) -> Vec<PLine> {
    if text.len() > MAX {
        return note(
            &f!(
                "Dosya önizleme için büyük ({} MB)",
                "File is too large to preview ({} MB)",
                text.len() >> 20
            ),
            t.dim,
        );
    }
    // Beklenmedik bir belge yalnızca önizlemeyi bozar, editörü kapatmaz.
    GUARDED.set(true);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match k {
        Kind::Markdown => markdown::render_preview(text, width, t),
        Kind::Html => html(text, width, t),
        Kind::Csv(sep) => csv(text, sep, width, t),
        Kind::Json => json(text, t),
    }));
    GUARDED.set(false);
    r.unwrap_or_else(|_| {
        note(
            crate::s!(
                "Bu belgenin önizlemesi çıkarılamadı. Metin düzenlenebilir.",
                "This document could not be previewed. You can still edit it."
            ),
            t.red,
        )
    })
}

thread_local! {
    /// Önizleme hesaplanırken oluşan hata yakalanır; hata kancası ekranı geri yüklememeli.
    pub static GUARDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tek renkli açıklama satırları.
fn note(s: &str, fg: Color) -> Vec<PLine> {
    s.lines()
        .map(|l| PLine { spans: vec![(l.to_string(), Style::new().fg(fg))], ..Default::default() })
        .collect()
}

// ---- JSON ----

/// JSON'u girintili ve renkli gösterir.
fn json(text: &str, t: &Theme) -> Vec<PLine> {
    let mut pretty = String::new();
    // JSONL: her satır ayrı belgedir.
    for v in serde_json::Deserializer::from_str(text).into_iter::<serde_json::Value>() {
        match v {
            Ok(v) => {
                pretty += &serde_json::to_string_pretty(&v).unwrap_or_default();
                pretty.push('\n');
            }
            Err(e) => {
                return note(
                    &f!(
                        "JSON hatası, satır {}, sütun {}:\n{e}",
                        "JSON error, line {}, column {}:\n{e}",
                        e.line(),
                        e.column(); e),
                    t.red,
                );
            }
        }
    }
    let hl = syntax::syntax_by_token("json")
        .map(|s| syntax::highlight_text(&pretty, s, t.syntax))
        .unwrap_or_default();
    pretty
        .lines()
        .enumerate()
        .map(|(i, l)| {
            let mut it = l.chars();
            let mut spans: Vec<(String, Style)> = hl
                .get(i)
                .map(|h| {
                    h.iter()
                        .map(|s| (it.by_ref().take(s.len).collect(), Style::new().fg(s.fg)))
                        .collect()
                })
                .unwrap_or_default();
            spans.push((it.collect(), Style::new().fg(t.fg)));
            PLine { spans, src: 0, actions: Vec::new() }
        })
        .collect()
}

// ---- CSV ----

/// CSV'yi satır ve hücrelere ayırır.
pub fn parse_csv(text: &str, sep: char) -> Vec<Vec<String>> {
    // Türkçe Excel noktalı virgül kullanır; ilk satırda hangisi çoksa o alınır.
    let first = text.lines().next().unwrap_or("");
    let sep = if sep == ',' {
        [',', ';', '\t'].into_iter().max_by_key(|s| (first.matches(*s).count(), *s == ',')).unwrap()
    } else {
        sep
    };
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        let cell = rows.last_mut().unwrap().last_mut().unwrap();
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            c if c == sep && !quoted => rows.last_mut().unwrap().push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            '\r' if !quoted => {}
            '\n' => cell.push(' '),
            c => cell.push(c),
        }
    }
    rows.retain(|r| r.len() > 1 || !r[0].is_empty());
    rows
}

/// CSV'yi tablo olarak gösterir.
fn csv(text: &str, sep: char, width: usize, t: &Theme) -> Vec<PLine> {
    let mut rows = parse_csv(text, sep);
    let total = rows.len();
    rows.truncate(5000);
    let mut o = Out::new(width, t);
    markdown::render_table(&mut o, &rows, 0);
    if total > rows.len() {
        o.lines.extend(note(&f!("… {} satır daha", "… {} more rows", total - rows.len()), t.dim));
    }
    // Tablo yardımcısı Markdown ayracını sayar; CSV'de ayraç satırı yoktur.
    for l in o.lines.iter_mut().filter(|l| l.src > 0) {
        l.src -= 1;
    }
    o.lines
}

// ---- HTML ----

/// HTML parçası.
#[derive(Debug, PartialEq)]
pub enum Tok {
    /// Açılan etiket.
    Open {
        /// Etiketin adı.
        tag: String,
        /// Öznitelikleri.
        attrs: HashMap<String, String>,
        /// `/>` ile kapanıyor.
        closed: bool,
    },
    /// Kapanan etiket.
    Close(String),
    /// Düz yazı.
    Text(String),
}

/// `&amp;` gibi kaçışları çözer.
fn entity(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let r = end.and_then(|e| {
            let n = &rest[1..e];
            let c = match n {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                "copy" => '©',
                "reg" => '®',
                "trade" => '™',
                "hellip" => '…',
                "mdash" => '—',
                "ndash" => '–',
                "laquo" => '«',
                "raquo" => '»',
                "ldquo" => '“',
                "rdquo" => '”',
                "lsquo" => '‘',
                "rsquo" => '’',
                "bull" => '•',
                "middot" => '·',
                "times" => '×',
                "larr" => '←',
                "rarr" => '→',
                "uarr" => '↑',
                "darr" => '↓',
                "euro" => '€',
                "deg" => '°',
                _ => {
                    let d = n.strip_prefix('#')?;
                    let v = match d.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => d.parse().ok()?,
                    };
                    char::from_u32(v).filter(|c| !c.is_control())?
                }
            };
            Some((c, e + 1))
        });
        match r {
            Some((c, n)) => {
                out.push(c);
                rest = &rest[n..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Hoşgörülü ayrıştırma: bozuk HTML de olabildiğince gösterilir. Her parça kaynak satırını taşır.
pub fn tokens(s: &str) -> Vec<(Tok, usize)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut line) = (0, 0);
    while i < s.len() {
        let at = line;
        let start = i;
        if b[i] == b'<' && s[i..].starts_with("<!--") {
            i = s[i..].find("-->").map_or(s.len(), |e| i + e + 3);
        } else if b[i] == b'<' && b.get(i + 1).is_some_and(|c| *c == b'!' || *c == b'?') {
            i = s[i..].find('>').map_or(s.len(), |e| i + e + 1);
        } else if b[i] == b'<'
            && b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/')
        {
            // Tırnak içindeki `>` etiketi kapatmaz.
            let mut q = 0u8;
            let mut e = i + 1;
            while e < b.len() && (q != 0 || b[e] != b'>') {
                match b[e] {
                    c @ (b'"' | b'\'') if q == 0 => q = c,
                    c if c == q => q = 0,
                    _ => {}
                }
                e += 1;
            }
            let body = &s[i + 1..e.min(s.len())];
            i = (e + 1).min(s.len());
            if let Some(n) = body.strip_prefix('/') {
                out.push((Tok::Close(n.trim().to_ascii_lowercase()), at));
            } else {
                let n = body.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(body.len());
                let tag = body[..n].to_ascii_lowercase();
                let closed = body.ends_with('/');
                let attrs = attributes(body[n..].trim_end_matches('/'));
                // Betik ve biçim içeriği metin değildir.
                if matches!(tag.as_str(), "script" | "style" | "template" | "noscript" | "svg")
                    && !closed
                {
                    let end = format!("</{tag}");
                    let k = s[i..].to_ascii_lowercase().find(&end).map_or(s.len(), |k| i + k);
                    let inner = s[i..k].to_string();
                    i = s[k..].find('>').map_or(s.len(), |e| k + e + 1);
                    if tag == "style" {
                        out.push((
                            Tok::Open {
                                tag,
                                attrs: HashMap::from([("css".into(), inner)]),
                                closed: true,
                            },
                            at,
                        ));
                    }
                } else {
                    out.push((Tok::Open { tag, attrs, closed }, at));
                }
            }
        } else {
            i = s[i..]
                .char_indices()
                .skip(1)
                .find(|(_, c)| *c == '<')
                .map_or(s.len(), |(e, _)| i + e);
            out.push((Tok::Text(entity(&s[start..i])), at));
        }
        line += s[start..i].matches('\n').count();
    }
    out
}

/// Etiketin özniteliklerini okur.
fn attributes(s: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let mut r = s.trim_start();
    while !r.is_empty() {
        let n = r.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(r.len());
        let name = r[..n].to_ascii_lowercase();
        r = r[n..].trim_start();
        let mut v = String::new();
        if let Some(x) = r.strip_prefix('=') {
            let x = x.trim_start();
            let (a, b) = match x.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let x = &x[1..];
                    x.find(q).map_or((x, ""), |e| (&x[..e], &x[e + 1..]))
                }
                _ => x.split_at(x.find(char::is_whitespace).unwrap_or(x.len())),
            };
            v = entity(a);
            r = b.trim_start();
        }
        if !name.is_empty() {
            m.entry(name).or_insert(v);
        } else {
            r = r.get(1..).unwrap_or("");
        }
    }
    m
}

/// CSS bildirimleri: (özellik, değer).
type Decl = Vec<(String, String)>;

/// `özellik: değer` listesini okur.
fn declarations(s: &str) -> Decl {
    s.split(';')
        .filter_map(|d| d.split_once(':'))
        .map(|(k, v)| {
            (k.trim().to_ascii_lowercase(), v.replace("!important", "").trim().to_ascii_lowercase())
        })
        .collect()
}

/// Yalnızca basit seçiciler (etiket, `.sınıf`, `#kimlik`, `etiket.sınıf`) uygulanır.
fn stylesheet(css: &str) -> Vec<(String, Decl)> {
    let mut clean = String::new();
    let mut r = css;
    while let Some(i) = r.find("/*") {
        clean += &r[..i];
        r = r[i..].find("*/").map_or("", |e| &r[i + e + 2..]);
    }
    clean += r;
    let mut out = Vec::new();
    let mut rest = clean.as_str();
    while let Some(i) = rest.find('{') {
        let sel = rest[..i].trim();
        let body = &rest[i + 1..];
        if sel.starts_with('@') {
            // `@media` gibi iç içe bloklar atlanır.
            let mut depth = 1;
            let e = body.char_indices().find(|(_, c)| {
                depth += (*c == '{') as i32 - (*c == '}') as i32;
                depth == 0
            });
            rest = e.map_or("", |(e, _)| &body[e + 1..]);
            continue;
        }
        let e = body.find('}').unwrap_or(body.len());
        let d = declarations(&body[..e]);
        for s in sel
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains([' ', '>', ':', '[', '+', '~', '*']))
        {
            out.push((s.to_ascii_lowercase(), d.clone()));
        }
        rest = body.get(e + 1..).unwrap_or("");
    }
    out
}

/// Basit CSS seçicisi bu etikete uyuyor.
fn matches(sel: &str, tag: &str, attrs: &HashMap<String, String>) -> bool {
    let i = sel.find(['.', '#']).unwrap_or(sel.len());
    if i > 0 && sel[..i] != *tag {
        return false;
    }
    let mut r = &sel[i..];
    while !r.is_empty() {
        let e = r[1..].find(['.', '#']).map_or(r.len(), |e| e + 1);
        let n = &r[1..e];
        let ok = if r.starts_with('.') {
            attrs
                .get("class")
                .is_some_and(|c| c.to_ascii_lowercase().split_whitespace().any(|c| c == n))
        } else {
            attrs.get("id").is_some_and(|c| c.eq_ignore_ascii_case(n))
        };
        if !ok {
            return false;
        }
        r = &r[e..];
    }
    true
}

/// CSS rengini çözer: onaltılık, `rgb()` ya da ad.
fn css_color(s: &str) -> Option<Color> {
    let s = s.split_whitespace().next()?;
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return Some(match h.len() {
            3 | 4 => {
                let v = if h.len() == 4 { v >> 4 } else { v };
                Color::Rgb((v >> 8 & 15) as u8 * 17, (v >> 4 & 15) as u8 * 17, (v & 15) as u8 * 17)
            }
            6 => Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8),
            8 => Color::Rgb((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8),
            _ => return None,
        });
    }
    let v = match s {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "lime" => 0x00ff00,
        "blue" => 0x0000ff,
        "navy" => 0x000080,
        "yellow" => 0xffff00,
        "gold" => 0xffd700,
        "orange" => 0xffa500,
        "tomato" => 0xff6347,
        "crimson" => 0xdc143c,
        "purple" => 0x800080,
        "violet" => 0xee82ee,
        "pink" => 0xffc0cb,
        "teal" => 0x008080,
        "cyan" | "aqua" => 0x00ffff,
        "magenta" | "fuchsia" => 0xff00ff,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "brown" => 0xa52a2a,
        "steelblue" => 0x4682b4,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        _ => return None,
    };
    Some(Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// `rgb()` ve `rgba()` değerini çözer.
fn rgb_fn(s: &str) -> Option<Color> {
    let r = s.strip_prefix("rgb")?.trim_start_matches('a').strip_prefix('(')?;
    let mut v = r
        .trim_end_matches(')')
        .split([',', ' ', '/'])
        .filter(|x| !x.is_empty())
        .map(|x| x.trim().parse::<f32>().ok());
    Some(Color::Rgb(v.next()?? as u8, v.next()?? as u8, v.next()?? as u8))
}

/// Zemine göre okunmayan yazı rengini okunur hale getirir (açık sayfa, koyu tema gibi).
fn readable(fg: Color, bg: Color, t: &Theme) -> Color {
    let l = |c| {
        if let Color::Rgb(r, g, b) = c {
            0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32
        } else {
            128.0
        }
    };
    if (l(fg) - l(bg)).abs() > 30.0 {
        return fg;
    }
    if l(bg) > 128.0 {
        if t.dark { t.deep } else { t.fg }
    } else if t.dark {
        t.fg
    } else {
        t.bg
    }
}

/// Açık HTML etiketinin durumu.
struct Frame {
    /// Etiketin adı.
    tag: String,
    /// İçindeki yazının biçimi.
    style: Style,
    /// Bağlantı açtı.
    link: bool,
    /// İçeriği gösterilmez.
    hidden: bool,
    /// Kendi satırında durur.
    block: bool,
    /// İçeriği ortalanır.
    center: bool,
    /// Blok başladığında kaç satır vardı.
    from: usize,
    /// Satır başına ek koydu.
    prefix: bool,
}

/// Kendi satırında duran etiketler.
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "header",
    "footer",
    "main",
    "nav",
    "aside",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "blockquote",
    "pre",
    "figure",
    "figcaption",
    "form",
    "fieldset",
    "legend",
    "details",
    "summary",
    "address",
    "table",
    "body",
    "html",
    "center",
    "title",
];
/// Kapanış etiketi olmayanlar.
const VOID: &[&str] = &[
    "br", "hr", "img", "input", "meta", "link", "source", "wbr", "col", "area", "base", "embed",
    "track", "param",
];

/// HTML'yi önizleme satırlarına çevirir; boşsa açıklama gösterir.
pub fn html(text: &str, width: usize, t: &Theme) -> Vec<PLine> {
    let v = fragment(text, width, t);
    if v.is_empty() {
        return note(crate::s!("Gösterilecek içerik yok", "Nothing to show"), t.dim);
    }
    v
}

/// Metin içi etiketin görünüşü; biçimi olmayan etiket için `None`.
pub fn inline_style(tag: &str, s: Style, t: &Theme) -> Option<Style> {
    Some(match tag {
        "b" | "strong" | "th" | "dt" | "summary" | "legend" => s.add_modifier(Modifier::BOLD),
        "i" | "em" | "cite" | "figcaption" | "address" => s.add_modifier(Modifier::ITALIC),
        "u" | "ins" => s.add_modifier(Modifier::UNDERLINED),
        "s" | "del" | "strike" => s.add_modifier(Modifier::CROSSED_OUT),
        "small" | "sub" | "sup" => s.fg(t.sub),
        "mark" => s.bg(t.yellow).fg(t.deep),
        "code" | "kbd" | "samp" | "tt" => s.fg(t.green).bg(t.deep),
        "a" => s.fg(t.blue).add_modifier(Modifier::UNDERLINED),
        _ => return None,
    })
}

/// HTML etiketi mi; `Vec<String>` gibi sözler etiket sayılmaz.
pub fn known(tag: &str) -> bool {
    /// Kapanışına kadar içi olduğu gibi okunan etiketler.
    const REST: &[&str] = &[
        "span", "font", "abbr", "bdi", "bdo", "big", "button", "data", "dfn", "iframe", "label",
        "map", "object", "picture", "q", "rp", "rt", "ruby", "select", "option", "textarea",
        "time", "var", "video", "audio", "canvas", "tr", "td", "thead", "tbody", "tfoot",
        "caption", "colgroup", "head", "script", "style", "template", "noscript", "svg", "hgroup",
        "progress", "meter",
    ];
    BLOCKS.contains(&tag)
        || VOID.contains(&tag)
        || REST.contains(&tag)
        || inline_style(tag, Style::new(), &crate::theme::DARK).is_some()
}

/// Etiket içeriğini ortalıyor.
pub fn centered(tag: &str, attrs: &HashMap<String, String>) -> bool {
    tag == "center" || attrs.get("align").is_some_and(|a| a.eq_ignore_ascii_case("center"))
}

/// Görselin yerine yazılan söz ve tıklanınca açılacak dosya.
pub fn image(attrs: &HashMap<String, String>) -> (String, Option<Action>) {
    let src = attrs.get("src").filter(|s| !s.starts_with("data:"));
    let name = || {
        let s = src?.split(['?', '#']).next()?;
        s.rsplit('/').find(|p| !p.is_empty()).map(String::from)
    };
    let alt = attrs.get("alt").filter(|a| !a.trim().is_empty()).cloned();
    let label = format!("▣ {}", alt.or_else(name).unwrap_or_default());
    (label.trim_end().into(), src.map(|s| Action::Open(target(s))))
}

/// Satırları ortalar; ortalanmış satırı ikinci kez kaydırmaz.
pub fn center(lines: &mut [PLine], width: usize) {
    for l in lines {
        if let Some((s, st)) = l.spans.first()
            && *st == Style::new()
            && s.chars().all(|c| c == ' ')
        {
            let n = s.len();
            l.spans.remove(0);
            l.actions.iter_mut().for_each(|a| a.0 = a.0.start - n..a.0.end - n);
        }
        let w: usize = l.spans.iter().map(|s| s.0.width()).sum();
        let pad = width.saturating_sub(w) / 2;
        if w > 0 && pad > 0 {
            l.spans.insert(0, (" ".repeat(pad), Style::new()));
            l.actions.iter_mut().for_each(|a| a.0 = a.0.start + pad..a.0.end + pad);
        }
    }
}

/// HTML parçasını çizer; gösterilecek bir şey yoksa boş döner.
pub fn fragment(text: &str, width: usize, t: &Theme) -> Vec<PLine> {
    let toks = tokens(text);
    let sheet: Vec<(String, Decl)> = toks
        .iter()
        .filter_map(|(k, _)| {
            if let Tok::Open { tag, attrs, .. } = k {
                (tag == "style").then(|| stylesheet(attrs.get("css").map_or("", String::as_str)))
            } else {
                None
            }
        })
        .flatten()
        .collect();
    let mut o = Out::new(width, t);
    let base = Style::new().fg(t.fg);
    let mut st: Vec<Frame> = Vec::new();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut table: Vec<Vec<String>> = Vec::new();
    let (mut tables, mut in_cell, mut pre) = (0, false, 0);
    let mut open = false;
    // Birleşen boşluk: önceki metin boşlukla bittiyse yenisi yazılmaz.
    let mut space = true;
    let mut link: Option<Action> = None;
    let close_line = |o: &mut Out, open: &mut bool, space: &mut bool| {
        if std::mem::take(open) {
            o.end();
        }
        *space = true;
    };
    let pop = |o: &mut Out, st: &mut Vec<Frame>, link: &mut Option<Action>| {
        let Some(f) = st.pop() else { return };
        if f.link {
            *link = None;
        }
        if f.prefix {
            o.prefix.pop();
        }
        if f.center {
            let from = f.from.min(o.lines.len());
            center(&mut o.lines[from..], o.width);
        }
    };
    for (k, src) in toks {
        match k {
            Tok::Text(s) => {
                let f = st.last();
                if f.is_some_and(|f| f.hidden) {
                    continue;
                }
                let style = f.map_or(base, |f| f.style);
                if in_cell {
                    if let Some(c) = table.last_mut().and_then(|r| r.last_mut()) {
                        let j = s.split_whitespace().collect::<Vec<_>>().join(" ");
                        if !c.is_empty()
                            && !j.is_empty()
                            && (s.starts_with(char::is_whitespace) || c.ends_with(' '))
                        {
                            c.push(' ');
                        }
                        c.push_str(&j);
                    }
                    continue;
                }
                if tables > 0 {
                    continue;
                }
                if pre > 0 {
                    for (i, l) in s.split('\n').enumerate() {
                        if i > 0 {
                            if !open {
                                o.begin(src);
                            }
                            o.end();
                            open = false;
                        }
                        if !l.is_empty() {
                            if !open {
                                o.begin(src + i);
                                open = true;
                            }
                            o.text(&l.replace('\t', "    "), style, link.as_ref(), src + i);
                        }
                    }
                    continue;
                }
                let mut line = src;
                for part in s.split_inclusive(char::is_whitespace) {
                    let w = part.trim_end_matches(|c: char| c.is_whitespace() && c != '\u{a0}');
                    if !w.is_empty() {
                        if !open {
                            o.begin(line);
                            open = true;
                        }
                        o.text(w, style, link.as_ref(), line);
                        space = false;
                    }
                    if part.len() > w.len() {
                        if open && !space {
                            o.text(" ", style, link.as_ref(), line);
                            space = true;
                        }
                        line += usize::from(part.ends_with('\n'));
                    }
                }
            }
            Tok::Open { tag, attrs, closed } => {
                if matches!(tag.as_str(), "style" | "meta" | "link" | "base") {
                    continue;
                }
                // Kapatılmamış `<li>`, `<p>`, `<td>` yenisi açılınca biter.
                if matches!(tag.as_str(), "li" | "p" | "dt" | "dd" | "option")
                    && st.last().is_some_and(|f| {
                        f.tag == tag
                            || (tag == "li" && f.tag == "p")
                            || (matches!(tag.as_str(), "dt" | "dd")
                                && matches!(f.tag.as_str(), "dt" | "dd"))
                    })
                {
                    close_line(&mut o, &mut open, &mut space);
                    pop(&mut o, &mut st, &mut link);
                }
                let parent = st.last();
                let mut f = Frame {
                    style: parent.map_or(base, |f| f.style),
                    hidden: parent.is_some_and(|f| f.hidden)
                        || matches!(tag.as_str(), "head" | "datalist")
                        || attrs.contains_key("hidden"),
                    link: false,
                    block: BLOCKS.contains(&tag.as_str()),
                    center: centered(&tag, &attrs),
                    from: o.lines.len(),
                    prefix: false,
                    tag: tag.clone(),
                };
                f.style = match tag.as_str() {
                    "pre" => f.style.fg(t.sub),
                    "button" => f.style.bg(t.raised).fg(t.fg).add_modifier(Modifier::BOLD),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => f
                        .style
                        .fg(markdown::heading_color(tag.as_bytes()[1] as usize - 48, t))
                        .add_modifier(Modifier::BOLD),
                    _ => inline_style(&tag, f.style, t).unwrap_or(f.style),
                };
                let mut decls: Vec<&(String, String)> = sheet
                    .iter()
                    .filter(|(s, _)| matches(s, &tag, &attrs))
                    .flat_map(|(_, d)| d)
                    .collect();
                let own = declarations(attrs.get("style").map_or("", String::as_str));
                decls.extend(&own);
                for (p, v) in decls {
                    match p.as_str() {
                        "color" => f.style.fg = css_color(v).or_else(|| rgb_fn(v)).or(f.style.fg),
                        // Sayfa zemini temanın kalır; yalnızca öğelerin zemini boyanır.
                        "background" | "background-color"
                            if !matches!(tag.as_str(), "body" | "html") =>
                        {
                            f.style.bg = css_color(v).or_else(|| rgb_fn(v)).or(f.style.bg)
                        }
                        "font-weight"
                            if v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600) =>
                        {
                            f.style = f.style.add_modifier(Modifier::BOLD)
                        }
                        "font-style" if v == "italic" => {
                            f.style = f.style.add_modifier(Modifier::ITALIC)
                        }
                        "text-decoration" if v.contains("underline") => {
                            f.style = f.style.add_modifier(Modifier::UNDERLINED)
                        }
                        "text-decoration" if v.contains("line-through") => {
                            f.style = f.style.add_modifier(Modifier::CROSSED_OUT)
                        }
                        "display" if v == "none" => f.hidden = true,
                        "display" if v == "block" || v == "flex" || v == "grid" => f.block = true,
                        "text-align" => f.center = v == "center",
                        _ => {}
                    }
                }
                if let Some(fg) = f.style.fg {
                    f.style.fg = Some(readable(fg, f.style.bg.unwrap_or(t.panel), t));
                }
                if f.hidden {
                    if !closed && !VOID.contains(&tag.as_str()) {
                        st.push(f);
                    }
                    continue;
                }
                let style = f.style;
                let mut put = |o: &mut Out, s: &str, style: Style, act: Option<&Action>| {
                    if in_cell {
                        push(&mut table, s);
                        return;
                    }
                    if !open {
                        o.begin(src);
                        open = true;
                    }
                    o.text(s, style, act, src);
                    space = false;
                };
                match tag.as_str() {
                    "br" => {
                        if in_cell {
                            push(&mut table, " ");
                        } else {
                            if !open {
                                o.begin(src);
                            }
                            o.end();
                            open = false;
                            space = true;
                        }
                        continue;
                    }
                    "hr" => {
                        close_line(&mut o, &mut open, &mut space);
                        o.begin(src);
                        let n = o.width.saturating_sub(o.col);
                        o.text(&"─".repeat(n), Style::new().fg(t.faint), None, src);
                        o.end();
                        continue;
                    }
                    "img" => {
                        let (label, act) = image(&attrs);
                        // Bağlantının içindeki görsel bağlantıya götürür.
                        let act = link.clone().or(act);
                        put(&mut o, &label, style.fg(t.mauve), act.as_ref());
                        continue;
                    }
                    "input" => {
                        let v = attrs
                            .get("value")
                            .or(attrs.get("placeholder"))
                            .cloned()
                            .unwrap_or_default();
                        let b = Style::new().bg(t.raised).fg(t.sub);
                        match attrs.get("type").map(String::as_str) {
                            Some("hidden") => {}
                            Some("checkbox") => put(
                                &mut o,
                                if attrs.contains_key("checked") { "[x]" } else { "[ ]" },
                                style.fg(t.teal),
                                None,
                            ),
                            Some("radio") => put(
                                &mut o,
                                if attrs.contains_key("checked") { "(•)" } else { "( )" },
                                style.fg(t.teal),
                                None,
                            ),
                            Some("submit" | "button" | "reset") => put(
                                &mut o,
                                &format!(" {v} "),
                                b.fg(t.fg).add_modifier(Modifier::BOLD),
                                None,
                            ),
                            _ => put(&mut o, &format!(" {v:<18} "), b, None),
                        }
                        continue;
                    }
                    "textarea" => put(&mut o, " ", Style::new().bg(t.raised), None),
                    "button" => put(&mut o, " ", style, None),
                    "select" => put(&mut o, "▾ ", Style::new().fg(t.teal), None),
                    "option" => put(&mut o, "· ", Style::new().fg(t.dim), None),
                    "a" => {
                        link = attrs
                            .get("href")
                            .filter(|h| !h.starts_with("javascript:"))
                            .map(|h| Action::Open(target(h)));
                        f.link = true;
                    }
                    "tr" => table.push(Vec::new()),
                    "td" | "th" => {
                        if let Some(r) = table.last_mut() {
                            r.push(String::new());
                            in_cell = true;
                        }
                        // Hücreler yığına girmez; kapanışı unutulmuş tablo da doğru okunur.
                        continue;
                    }
                    "thead" | "tbody" | "tfoot" | "caption" | "colgroup" => {}
                    _ => {}
                }
                if VOID.contains(&tag.as_str()) || closed {
                    continue;
                }
                if f.block {
                    close_line(&mut o, &mut open, &mut space);
                    if matches!(
                        tag.as_str(),
                        "p" | "h1"
                            | "h2"
                            | "h3"
                            | "h4"
                            | "h5"
                            | "h6"
                            | "blockquote"
                            | "pre"
                            | "table"
                            | "figure"
                            | "fieldset"
                    ) || (matches!(tag.as_str(), "ul" | "ol" | "dl") && lists.is_empty())
                    {
                        o.blank(src);
                    }
                    f.from = o.lines.len();
                    match tag.as_str() {
                        "ul" | "ol" => {
                            lists.push((tag == "ol").then(|| {
                                attrs.get("start").and_then(|s| s.parse().ok()).unwrap_or(1)
                            }))
                        }
                        "li" => {
                            let depth = lists.len().max(1);
                            let b = match lists.last_mut() {
                                Some(Some(n)) => {
                                    *n += 1;
                                    format!("{}. ", *n - 1)
                                }
                                _ => format!("{} ", ["•", "◦", "▪"][(depth - 1) % 3]),
                            };
                            o.prefix.push((
                                b.clone(),
                                " ".repeat(b.width()),
                                Style::new().fg(t.teal),
                            ));
                            o.first = true;
                            f.prefix = true;
                        }
                        "blockquote" => {
                            o.prefix.push(("▎ ".into(), "▎ ".into(), Style::new().fg(t.accent)));
                            f.prefix = true;
                        }
                        "dd" => {
                            o.prefix.push(("  ".into(), "  ".into(), Style::new()));
                            f.prefix = true;
                        }
                        "pre" => pre += 1,
                        "table" => {
                            tables += 1;
                            if tables == 1 {
                                table.clear();
                            }
                        }
                        _ => {}
                    }
                }
                st.push(f);
            }
            Tok::Close(tag) => {
                match tag.as_str() {
                    "td" | "th" => {
                        in_cell = false;
                        continue;
                    }
                    "button" | "textarea" if open && !in_cell => {
                        let s = st.last().map_or(base, |f| f.style);
                        o.text(" ", s, None, src);
                    }
                    "p" if !st.iter().any(|f| f.tag == "p") => continue,
                    _ => {}
                }
                // Eşi olmayan kapanış yok sayılır.
                let Some(i) = st.iter().rposition(|f| f.tag == tag) else { continue };
                while st.len() > i {
                    let f = st.last().unwrap();
                    let (block, name, hidden) = (f.block, f.tag.clone(), f.hidden);
                    if block && !hidden {
                        if name == "table" {
                            tables -= 1;
                            in_cell = false;
                            if tables == 0 {
                                table.retain(|r| !r.is_empty());
                                markdown::render_table(&mut o, &std::mem::take(&mut table), src);
                            }
                        } else {
                            // Boş madde de görünür.
                            if name == "li" && o.first && !open {
                                o.begin(src);
                                open = true;
                            }
                            close_line(&mut o, &mut open, &mut space);
                            match name.as_str() {
                                "pre" => pre -= 1,
                                "ul" | "ol" => {
                                    lists.pop();
                                }
                                "h1" => {
                                    o.begin(src);
                                    let n = o.width.saturating_sub(o.col);
                                    o.text(&"─".repeat(n), Style::new().fg(t.raised), None, src);
                                    o.end();
                                }
                                _ => {}
                            }
                        }
                    }
                    pop(&mut o, &mut st, &mut link);
                }
            }
        }
    }
    if open {
        o.end();
    }
    // Kapanışı eksik tablo ve ortalama da gösterilir.
    table.retain(|r| !r.is_empty());
    if tables > 0 && !table.is_empty() {
        markdown::render_table(&mut o, &table, 0);
    }
    while !st.is_empty() {
        pop(&mut o, &mut st, &mut link);
    }
    o.lines
}

/// Metni tablonun son hücresine ekler.
fn push(t: &mut [Vec<String>], s: &str) {
    if let Some(c) = t.last_mut().and_then(|r| r.last_mut()) {
        c.push_str(s);
    }
}

// ---- görsel ----

/// Sekmede gösterilen görsel.
pub struct Picture {
    /// Dosya.
    pub path: PathBuf,
    /// Çözülmüş görsel ya da hata.
    pub img: Result<RgbaImage, String>,
    /// Asıl boyutu.
    pub size: (u32, u32),
    /// Dosyanın bayt sayısı.
    pub bytes: u64,
    /// Son çizilen boyuta küçültülmüş hali.
    scaled: Option<RgbaImage>,
}

/// Görseli okur; büyükse küçültür.
pub fn load(path: &Path) -> Picture {
    let bytes = std::fs::metadata(path).map_or(0, |m| m.len());
    let img = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| crate::document::io_text(&e))
        .and_then(|r| r.decode().map_err(|e| e.to_string()))
        .map(|i| i.to_rgba8());
    let size = img.as_ref().map_or((0, 0), |i| i.dimensions());
    Picture { path: path.into(), img, size, bytes, scaled: None }
}

impl Picture {
    /// Alana sığan en büyük hal. Her hücre üst üste iki piksel gösterir.
    pub fn fit(&mut self, cols: u16, rows: u16) -> Option<&RgbaImage> {
        let img = self.img.as_ref().ok()?;
        let (w, h) = (img.width().max(1) as f32, img.height().max(1) as f32);
        // Küçük simgeler en çok 2 kat büyütülür; bulanık dev piksel istenmez.
        let k = (cols as f32 / w).min(rows as f32 * 2.0 / h).min(2.0);
        let (nw, nh) = (((w * k) as u32).max(1), ((h * k) as u32).max(1));
        if self.scaled.as_ref().is_none_or(|s| s.dimensions() != (nw, nh)) {
            self.scaled = Some(if k < 1.0 {
                image::imageops::thumbnail(img, nw, nh)
            } else {
                image::imageops::resize(img, nw, nh, image::imageops::FilterType::Nearest)
            });
        }
        self.scaled.as_ref()
    }
}

/// Saydam pikseli zemine karıştırır.
pub fn blend(p: &image::Rgba<u8>, bg: Color) -> Color {
    let Color::Rgb(r, g, b) = bg else { return Color::Rgb(p[0], p[1], p[2]) };
    let a = p[3] as u32;
    let m = |x: u8, y: u8| ((x as u32 * a + y as u32 * (255 - a)) / 255) as u8;
    Color::Rgb(m(p[0], r), m(p[1], g), m(p[2], b))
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

    /// HTML; stil, bağlantı, liste ve tabloyla gösterilir.
    #[test]
    fn html_rendering() {
        let h = r#"<!doctype html><html><head><title>Gizli</title><style>.k{color:#ff0000;font-weight:700} .yok{display:none} @media x{p{color:red}}</style></head>
<body><h1>Baş &amp; son</h1>
<p>Bir   <b>kalın</b>
ve <a href="b.html">bağ</a>.</p><script>if (a<b) {}</script>
<ul><li>bir<li>iki<ol><li>alt</li></ol></ul>
<p class="k yok">görünmez</p><p class=k>kırmızı</p>
<pre>a
  b</pre>
<table><tr><th>x<th>y<tr><td>1<td>uzun</table>
<img src="r.png" alt="resim"><br><input type=checkbox checked> <button>Tamam</button>
<blockquote>alıntı</blockquote></div></body></html>"#;
        let p = html(h, 30, &DARK);
        assert_eq!(
            plain(&p),
            [
                "Baş & son",
                "──────────────────────────────",
                "Bir kalın ve bağ.",
                "",
                "• bir",
                "• iki",
                "  1. alt",
                "",
                "kırmızı",
                "",
                "a",
                "  b",
                "",
                "x │ y",
                "──┼─────",
                "1 │ uzun",
                "▣ resim",
                "[x]  Tamam",
                "",
                "▎ alıntı"
            ]
        );
        assert_eq!(p[2].actions, vec![(13..16, Action::Open(target("b.html")))]);
        assert_eq!(p[2].src, 2);
        let red = &p[8].spans[0].1;
        assert_eq!(red.fg, Some(Color::Rgb(255, 0, 0)));
        assert!(red.add_modifier.contains(Modifier::BOLD));
    }

    /// Yarım kalmış HTML çökme yaratmaz.
    #[test]
    fn broken_html_does_not_crash() {
        for h in [
            "<",
            "<a",
            "<a href=\"x",
            "</p></div>",
            "<p",
            "<!-- ",
            "&#xD800;&",
            "<table><td>a",
            "<li>",
            "<style>a{",
            "<b ğ='ş'>ı</b>",
            "<ul><li><p>a</ul>b",
            "<pre>\n\n",
            "a < b && c > d",
            "<h1></h1>",
            "<script>",
        ] {
            for w in [8, 40] {
                html(h, w, &DARK);
            }
        }
        // Rastgele kesilmiş belge de çözülür.
        let h = "<div class='a'><p>şey <b>x</b></p><table><tr><td>1</td></tr></table></div>";
        for (i, _) in h.char_indices() {
            html(&h[..i], 20, &DARK);
            html(&h[i..], 20, &DARK);
        }
    }

    /// CSV ayırıcısı bulunur, JSON girintilenir.
    #[test]
    fn csv_and_json() {
        assert_eq!(
            parse_csv("a;b\n\"1;2\";\"x \"\"y\"\"\"\r\n", ','),
            [["a", "b"], ["1;2", "x \"y\""]]
        );
        assert_eq!(
            plain(&render(Kind::Csv(','), "ad,yaş\nAli,3\n", 40, &DARK)),
            ["ad  │ yaş", "────┼────", "Ali │ 3"]
        );
        let j = plain(&render(Kind::Json, "{\"b\":1,\"a\":[true]}", 40, &DARK));
        assert_eq!(j, ["{", "  \"b\": 1,", "  \"a\": [", "    true", "  ]", "}"]);
        assert!(plain(&render(Kind::Json, "{\"a\":}", 40, &DARK))[0].contains("satır 1"));
    }

    /// Görsel okunur ve oranı korunur.
    #[test]
    fn image_file() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.png");
        RgbaImage::from_fn(200, 100, |x, _| image::Rgba([x as u8, 0, 0, 255])).save(&p).unwrap();
        let mut pic = load(&p);
        assert_eq!(pic.size, (200, 100));
        assert_eq!(pic.fit(40, 40).unwrap().dimensions(), (40, 20));
        std::fs::write(&p, b"bozuk").unwrap();
        assert!(load(&p).img.is_err());
        assert_eq!(
            blend(&image::Rgba([255, 255, 255, 0]), Color::Rgb(1, 2, 3)),
            Color::Rgb(1, 2, 3)
        );
    }
}
