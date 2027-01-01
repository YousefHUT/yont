//! Salt okunur sekmeler: fark görünümü, commit içeriği, yardım.

use super::Act;
use crate::git::{self, Commit, Hunk};
use crate::syntax;
use crate::theme::Theme;
use crate::{f, s};
use ratatui::style::{Color, Modifier, Style};
use std::path::PathBuf;
use std::sync::Arc;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Sığmayan yolun başını keser; dosya adı görünür kalır.
fn tail(s: &str, max: usize) -> String {
    if s.width() <= max {
        return s.into();
    }
    let mut n = 1;
    let keep: Vec<char> = s
        .chars()
        .rev()
        .take_while(|c| {
            n += c.width().unwrap_or(0);
            n <= max
        })
        .collect();
    std::iter::once('…').chain(keep.into_iter().rev()).collect()
}

/// Görünümün neyi gösterdiği.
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
    /// Geçmişteki bir commit.
    Commit,
    /// Düz metin.
    Text,
    /// Hata ayıklanan programın makine kodu.
    Code,
}

/// Görünümün bir satırı.
#[derive(Clone)]
pub struct Line {
    /// Yazılar ve biçimleri.
    pub spans: Vec<(String, Style)>,
    /// Satırın zemini.
    pub bg: Option<Color>,
    /// Parça başlığı ise sırası.
    pub hunk: Option<usize>,
    /// Yeni dosyadaki satır; tıklayınca oraya gidilir.
    pub at: Option<usize>,
    /// Satıra basınca yapılacak iş.
    pub act: Option<Act>,
}

/// Fark, commit ya da salt okunur metin sekmesi.
pub struct Viewer {
    /// Sekmede görünen ad.
    pub title: String,
    /// İlgili dosya.
    pub path: Option<PathBuf>,
    /// Neyin gösterildiği.
    pub source: Source,
    /// Eski metin.
    pub old: Arc<String>,
    /// Yeni metin.
    pub new: Arc<String>,
    /// Değişiklik parçaları.
    pub hunks: Vec<Hunk>,
    /// Çizilecek satırlar.
    pub lines: Vec<Line>,
    /// Üstteki satır.
    pub scroll: usize,
    /// Seçili satır.
    pub sel: usize,
    /// Commit sayfası: bilgiler ve açık dosyanın sırası (yoksa dosya listesi).
    pub commit: Option<(Arc<Commit>, Option<usize>)>,
    /// Listeden dosyaya geçerken bırakılan yer.
    pub back: (usize, usize),
    /// Son istenen dosya; geç gelen eski sonuçlar buna bakılarak atılır.
    pub wanted: Option<usize>,
    /// Dosya listesinin kurulduğu genişlik.
    width: usize,
    /// Yazınca süzülen sayfanın süzgeci.
    pub filter: Option<Filter>,
}

/// Başlıklı satırlardan oluşan sayfanın süzgeci.
pub struct Filter {
    /// Yazılan sözcükler.
    pub query: String,
    /// Süzülmemiş satırlar.
    all: Vec<Line>,
}

/// Rengi zemine karıştırır; `k` yüzde olarak rengin payıdır.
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
    /// İki metnin farkını gösteren sekme.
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
            commit: None,
            back: (0, 0),
            wanted: None,
            width: 0,
            filter: None,
        };
        v.build(t);
        v
    }

    /// Satırları temaya ve genişliğe göre kurar.
    pub fn build(&mut self, t: &Theme) {
        if self.listing() {
            let w = std::mem::take(&mut self.width).max(20);
            return self.build_commit(w, t);
        }
        let a: Vec<&str> = self.old.lines().collect();
        let b: Vec<&str> = self.new.lines().collect();
        let syn = syntax::syntax_for(self.path.as_deref(), b.first().copied().unwrap_or(""));
        // Çok büyük dosyada renk hesaplanmaz; fark yine gösterilir.
        let hl = |s: &str| {
            syn.filter(|_| s.len() < 300_000)
                .map(|x| syntax::highlight_text(s, x, t))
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
            // Sekme açılınca renk aralıkları kayar; o satır düz yazılır.
            let tab = text.contains('\t');
            let text = text.trim_end_matches('\r').replace('\t', "    ");
            match hl.filter(|h| !h.is_empty() && !tab) {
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
            Line { spans, bg, hunk: None, at: no2, act: None }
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
                act: None,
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
                act: None,
            });
        }
        self.lines = out;
        self.sel = self.sel.min(self.lines.len() - 1);
    }

    /// Commit sayfasının dosya listesi mi açık.
    pub fn listing(&self) -> bool {
        matches!(self.commit, Some((_, None)))
    }

    /// Commit sayfası.
    pub fn commit(c: Arc<Commit>, t: &Theme) -> Self {
        let mut v = Self::text(c.short.clone(), "", t);
        (v.source, v.commit) = (Source::Commit, Some((c, None)));
        v.build_commit(80, t);
        v.sel = v.lines.iter().position(|l| matches!(l.act, Some(Act::CommitFile(_)))).unwrap_or(0);
        v
    }

    /// Listeyi genişliğe göre dizer; genişlik değişmediyse bir şey yapmaz.
    pub fn build_commit(&mut self, width: usize, t: &Theme) {
        let Some((c, None)) = &self.commit else { return };
        if self.width == width && !self.lines.is_empty() {
            return;
        }
        let line = |spans| Line { spans, bg: None, hunk: None, at: None, act: None };
        let copy = Some(Act::CopyText(c.id.clone()));
        let (dim, bold) = (Style::new().fg(t.dim), Modifier::BOLD);
        let mut out = vec![
            line(vec![
                (format!(" {}", c.short), Style::new().fg(t.yellow).add_modifier(bold)),
                (format!("  {}", c.author), Style::new().fg(t.accent)),
                (format!("  {}  ({})", c.date, git::ago(&c.time)), dim),
                (s!("   ⧉ kopyala", "   ⧉ copy").into(), Style::new().fg(t.accent)),
            ]),
            line(Vec::new()),
        ];
        for (i, l) in c.message.lines().enumerate() {
            let st = if i == 0 {
                Style::new().fg(t.fg).add_modifier(bold)
            } else {
                Style::new().fg(t.sub)
            };
            out.extend(
                crate::markdown::wrap(l, width.saturating_sub(3).max(10))
                    .into_iter()
                    .map(|l| line(vec![(format!(" {l}"), st)])),
            );
        }
        let sum = |f: fn(&(usize, usize)) -> usize| {
            c.files.iter().filter_map(|x| x.count.as_ref()).map(f).sum::<usize>()
        };
        out.push(line(Vec::new()));
        out.push(line(vec![
            (
                f!(" {} dosya", " Files: {}", c.files.len()),
                Style::new().fg(t.accent).add_modifier(bold),
            ),
            (format!("   +{}", sum(|c| c.0)), Style::new().fg(t.green)),
            (format!("  −{}", sum(|c| c.1)), Style::new().fg(t.red)),
        ]));
        let digits = |f: fn(&(usize, usize)) -> usize| {
            c.files
                .iter()
                .filter_map(|x| x.count.as_ref())
                .map(f)
                .max()
                .unwrap_or(0)
                .to_string()
                .len()
        };
        let (da, dd) = (digits(|c| c.0), digits(|c| c.1));
        let most = c.files.iter().filter_map(|x| x.count).map(|c| c.0 + c.1).max().unwrap_or(1);
        // Geniş pencerede değişimin büyüklüğü çubukla da görünür.
        let bar = if width >= 64 { 10 } else { 0 };
        let room = width.saturating_sub(4 + da + dd + 7 + bar).max(8);
        for (i, f) in c.files.iter().enumerate() {
            let color = match f.letter {
                'A' => t.green,
                'D' => t.red,
                'R' | 'C' => t.blue,
                _ => t.yellow,
            };
            let name = match &f.from {
                Some(o) => format!("{o} → {}", f.path),
                None => f.path.clone(),
            };
            let name = tail(&name, room);
            let gap = " ".repeat(room - name.width());
            let mut spans = vec![
                (format!(" {} ", f.letter), Style::new().fg(color).add_modifier(bold)),
                (name, Style::new().fg(t.fg)),
            ];
            match f.count {
                Some((a, d)) => {
                    spans.push((
                        format!("{gap} {:>w$}", format!("+{a}"), w = da + 1),
                        Style::new().fg(t.green),
                    ));
                    spans.push((
                        format!(" {:>w$}", format!("−{d}"), w = dd + 1),
                        Style::new().fg(t.red),
                    ));
                    if bar > 0 {
                        let n = |x: usize| (x * 8).div_ceil(most).min(8);
                        let a = n(a).min(8);
                        spans.push((format!(" {}", "▪".repeat(a)), Style::new().fg(t.green)));
                        spans.push(("▪".repeat(n(d).min(8 - a)), Style::new().fg(t.red)));
                    }
                }
                None => spans.push((format!("{gap} {}", s!("ikili dosya", "binary")), dim)),
            }
            out.push(Line { act: Some(Act::CommitFile(Some(i))), ..line(spans) });
        }
        out[0].act = copy;
        self.lines = out;
        self.width = width;
        self.sel = self.sel.min(self.lines.len() - 1);
    }

    /// Salt okunur metin sekmesi; fark metniyse renklendirilir.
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
                    act: None,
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
            commit: None,
            back: (0, 0),
            wanted: None,
            width: 0,
            filter: None,
        }
    }

    /// Sayfayı yazınca süzülür yapar. Girintisiz satırlar, altındakilerin başlığıdır.
    pub fn filtered(mut self) -> Self {
        self.filter = Some(Filter { query: String::new(), all: self.lines.clone() });
        self
    }

    /// Süzgeci değiştirir ve uyan satırları başlıklarıyla gösterir.
    pub fn search(&mut self, edit: impl FnOnce(&mut String)) {
        let Some(f) = &mut self.filter else { return };
        edit(&mut f.query);
        let words: Vec<String> = f.query.split_whitespace().map(str::to_lowercase).collect();
        (self.scroll, self.sel) = (0, 0);
        if words.is_empty() {
            self.lines = f.all.clone();
            return;
        }
        let text = |l: &Line| l.spans.iter().map(|s| s.0.as_str()).collect::<String>();
        let (mut out, mut head, mut shown) = (Vec::new(), None, false);
        for l in &f.all {
            let t = text(l);
            // Her satır bir boşlukla başlar; fazlası girintidir.
            if !t.starts_with("   ") {
                (head, shown) = (Some(l).filter(|_| !t.trim().is_empty()), false);
                continue;
            }
            let all = head.map(text).unwrap_or_default() + &t;
            let all = all.to_lowercase();
            if !words.iter().all(|w| all.contains(w.as_str())) {
                continue;
            }
            if let Some(h) = head.filter(|_| !std::mem::replace(&mut shown, true)) {
                out.push(h.clone());
            }
            out.push(l.clone());
        }
        self.lines = out;
    }
}
