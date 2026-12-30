//! Salt okunur sekmeler: fark görünümü, commit içeriği, yardım.

use crate::git::{self, Hunk};
use crate::syntax;
use crate::theme::Theme;
use crate::{f, s};
use ratatui::style::{Color, Modifier, Style};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// Çalışma kopyası ile dizin arasındaki fark.
    Work,
    /// Hazırlanmış değişiklikler.
    Staged,
    /// Dışarıdan gelen değişiklik (AI takibi).
    Change,
    /// Kaydedilmemiş metin ile disk.
    Disk,
    Text,
}

pub struct Line {
    pub spans: Vec<(String, Style)>,
    pub bg: Option<Color>,
    /// Parça başlığı ise sırası.
    pub hunk: Option<usize>,
    /// Yeni dosyadaki satır; tıklayınca oraya gidilir.
    pub at: Option<usize>,
}

pub struct Viewer {
    pub title: String,
    pub path: Option<PathBuf>,
    pub source: Source,
    pub old: Arc<String>,
    pub new: Arc<String>,
    pub hunks: Vec<Hunk>,
    pub lines: Vec<Line>,
    pub scroll: usize,
    pub sel: usize,
}

fn tint(c: Color, bg: Color, k: u16) -> Color {
    match (c, bg) {
        (Color::Rgb(a, b, c), Color::Rgb(x, y, z)) => {
            let m = |p: u8, q: u8| ((p as u16 * k + q as u16 * (100 - k)) / 100) as u8;
            Color::Rgb(m(a, x), m(b, y), m(c, z))
        }
        _ => bg,
    }
}

impl Viewer {
    pub fn diff(
        title: String,
        path: PathBuf,
        source: Source,
        old: Arc<String>,
        new: Arc<String>,
        t: &Theme,
    ) -> Self {
        let hunks = git::hunks(&old, &new);
        let mut v = Self {
            title,
            path: Some(path),
            source,
            old,
            new,
            hunks,
            lines: Vec::new(),
            scroll: 0,
            sel: 0,
        };
        v.build(t);
        v
    }

    pub fn build(&mut self, t: &Theme) {
        let a: Vec<&str> = self.old.lines().collect();
        let b: Vec<&str> = self.new.lines().collect();
        let syn = syntax::syntax_for(self.path.as_deref(), b.first().copied().unwrap_or(""));
        // Çok büyük dosyada renk hesaplanmaz; fark yine gösterilir.
        let hl = |s: &str| {
            syn.filter(|_| s.len() < 300_000)
                .map(|x| syntax::highlight_text(s, x, t.syntax))
                .unwrap_or_default()
        };
        let (ha, hb) = (hl(&self.old), hl(&self.new));
        let w = a.len().max(b.len()).to_string().len().max(3);
        let row = |no: Option<usize>,
                   no2: Option<usize>,
                   sign: &str,
                   c: Color,
                   text: &str,
                   hl: Option<&syntax::Spans>,
                   bg: Option<Color>| {
            let n = |x: Option<usize>| x.map_or(" ".repeat(w), |x| format!("{:>w$}", x + 1));
            let mut spans = vec![
                (format!("{} {} ", n(no), n(no2)), Style::new().fg(t.faint)),
                (format!("{sign} "), Style::new().fg(c)),
            ];
            let text = text.trim_end_matches('\r').replace('\t', "    ");
            match hl.filter(|h| !h.is_empty() && !text.contains("    ")) {
                Some(h) => {
                    let mut it = text.chars();
                    for s in h.iter() {
                        spans.push((
                            it.by_ref().take(s.len).collect(),
                            Style::new().fg(s.fg).add_modifier(s.mods),
                        ));
                    }
                }
                None => spans.push((text, Style::new().fg(t.fg))),
            }
            Line { spans, bg, hunk: None, at: no2 }
        };
        let (red, green) = (tint(t.red, t.bg, 18), tint(t.green, t.bg, 18));
        let mut out = Vec::new();
        let mut shown = 0;
        for (i, h) in self.hunks.iter().enumerate() {
            let from = h.new.start.saturating_sub(3).max(shown);
            // Yakın parçalar arasındaki bağlam bir kez yazılır.
            out.push(Line {
                spans: vec![(
                    f!(
                        "  Parça {}/{} · satır {}",
                        "  Hunk {}/{} · line {}",
                        i + 1,
                        self.hunks.len(),
                        h.new.start + 1
                    ),
                    Style::new().fg(t.accent).add_modifier(Modifier::BOLD),
                )],
                bg: Some(t.panel),
                hunk: Some(i),
                at: Some(h.new.start),
            });
            for l in from..h.new.start {
                let o = h.old.start as isize - (h.new.start - l) as isize;
                out.push(row(
                    Some(o.max(0) as usize),
                    Some(l),
                    " ",
                    t.dim,
                    b.get(l).unwrap_or(&""),
                    hb.get(l),
                    None,
                ));
            }
            for l in h.old.clone() {
                let mut r =
                    row(Some(l), None, "-", t.red, a.get(l).unwrap_or(&""), ha.get(l), Some(red));
                r.at = Some(h.new.start);
                out.push(r);
            }
            for l in h.new.clone() {
                out.push(row(
                    None,
                    Some(l),
                    "+",
                    t.green,
                    b.get(l).unwrap_or(&""),
                    hb.get(l),
                    Some(green),
                ));
            }
            let next = self.hunks.get(i + 1).map_or(b.len(), |n| n.new.start);
            shown = (h.new.end + 3).min(next);
            for (k, l) in (h.new.end..shown).enumerate() {
                out.push(row(Some(h.old.end + k), Some(l), " ", t.dim, b[l], hb.get(l), None));
            }
        }
        if self.hunks.is_empty() {
            out.push(Line {
                spans: vec![(s!("  Fark yok", "  No differences").into(), Style::new().fg(t.dim))],
                bg: None,
                hunk: None,
                at: None,
            });
        }
        self.lines = out;
        self.sel = self.sel.min(self.lines.len() - 1);
    }

    pub fn text(title: String, text: &str, t: &Theme) -> Self {
        let mut diff = false;
        let lines = text
            .lines()
            .map(|l| {
                diff |= l.starts_with("diff --git");
                let c = match l.as_bytes().first() {
                    _ if !diff => t.fg,
                    Some(b'+') => t.green,
                    Some(b'-') => t.red,
                    Some(b'@') => t.accent,
                    Some(b' ') => t.fg,
                    _ => t.dim,
                };
                Line {
                    spans: vec![(format!(" {}", l.replace('\t', "    ")), Style::new().fg(c))],
                    bg: None,
                    hunk: None,
                    at: None,
                }
            })
            .collect();
        Self {
            title,
            path: None,
            source: Source::Text,
            old: Arc::default(),
            new: Arc::default(),
            hunks: Vec::new(),
            lines,
            scroll: 0,
            sel: 0,
        }
    }
}
