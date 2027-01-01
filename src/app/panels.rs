//! Kenar panellerinin satırları. Çizim, tıklama ve klavye hepsi bu listeden çalışır.

use super::overlay::Item;
use super::{Act, App, Panel};
use crate::keymap::Command;
use crate::{f, s};
use crate::{git, project};
use ratatui::style::{Color, Modifier, Style};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Kenar panelinin bir satırı.
#[derive(Default)]
pub struct RowItem {
    /// Soldaki yazılar ve biçimleri.
    pub left: Vec<(String, Style)>,
    /// Sağdaki düğmeler.
    pub right: Vec<(String, Style, Act)>,
    /// Satıra basınca yapılacak iş.
    pub act: Option<Act>,
    /// `Space` ile yapılan iş.
    pub alt: Option<Act>,
    /// `Delete` ile yapılan iş.
    pub del: Option<Act>,
    /// Sağ tık menüsünün ilgili olduğu dosya.
    pub path: Option<PathBuf>,
    /// Satırın zemini; yoksa panelinki.
    pub bg: Option<Color>,
}

/// Geçen süre, ör. `5 dk`.
fn ago(t: Instant) -> String {
    match t.elapsed().as_secs() {
        0..=9 => s!("şimdi", "now").into(),
        s @ 10..=59 => f!("{s} sn", "{s} s"; s),
        s @ 60..=3599 => f!("{} dk", "{} min", s / 60),
        s => f!("{} sa", "{} h", s / 3600),
    }
}

/// Panelin başlıktaki kısa adı.
pub fn name(p: Panel) -> &'static str {
    match p {
        Panel::Files => s!("Proje", "Tree"),
        Panel::Outline => s!("Özet", "Outline"),
        Panel::Search => s!("Ara", "Find"),
        Panel::Git => "Git",
        Panel::Graph => s!("Graf", "Graph"),
        Panel::Changes => s!("Değişim", "Edits"),
        Panel::Problems => s!("Sorunlar", "Problems"),
        Panel::Debug => s!("Ayıkla", "Debug"),
    }
}

/// Özette bir kerede gösterilen satır; süzgeç hepsinde arar.
const OUTLINE_MAX: usize = 2000;

impl App {
    /// Git harfinin rengi.
    pub fn letter_color(&self, c: char) -> Color {
        let t = &self.theme;
        match c {
            '+' | 'A' => t.green,
            'D' | '!' => t.red,
            'R' | 'C' => t.teal,
            _ => t.yellow,
        }
    }

    /// Bölüm başlığı satırı.
    fn head(&self, s: impl Into<String>, right: Vec<(String, Style, Act)>) -> RowItem {
        RowItem {
            left: vec![(s.into(), Style::new().fg(self.theme.accent).add_modifier(Modifier::BOLD))],
            right,
            ..Default::default()
        }
    }

    /// Soluk açıklama satırı.
    fn note(&self, s: impl Into<String>) -> RowItem {
        RowItem { left: vec![(s.into(), Style::new().fg(self.theme.dim))], ..Default::default() }
    }

    /// Satırdaki düğme.
    fn button(&self, s: &str, a: Act) -> (String, Style, Act) {
        (format!(" {s} "), Style::new().fg(self.theme.sub).bg(self.theme.raised), a)
    }

    /// Proje çubuğunun düğmeleri: yazı, açıklama ve iş. İlki oturumdur, kalanlar simgedir.
    pub fn tree_bar(&self) -> Vec<(String, &'static str, Act)> {
        let dir = self.new_dir();
        let session = match &self.session {
            Some(n) => {
                (format!("◈ {n}"), s!("Oturum aç", "Open session"), Act::Cmd(Command::OpenSession))
            }
            None => (
                s!("+Oturum", "+Session").into(),
                s!("Oturumu kaydet", "Save session"),
                Act::Cmd(Command::SaveSession),
            ),
        };
        let hidden = if self.tree.show_hidden { "●" } else { "○" };
        vec![
            session,
            ("+▫".into(), s!("Yeni dosya", "New file"), Act::NewFileIn(dir.clone())),
            // Ağaçta klasörler de `▸` ile gösterilir.
            ("+▸".into(), s!("Yeni klasör", "New folder"), Act::NewDirIn(dir)),
            (
                hidden.into(),
                s!("Gizlileri göster / sakla", "Show / hide hidden files"),
                Act::Cmd(Command::ToggleHidden),
            ),
            (
                "−".into(),
                s!("Tüm klasörleri kapat", "Collapse all folders"),
                Act::Cmd(Command::CollapseAll),
            ),
            ("⌕".into(), s!("Dosyaları süz", "Filter files"), Act::Cmd(Command::FilterTree)),
        ]
    }

    /// Yeni dosyanın oluşacağı klasör: ağaçta seçili olan, yoksa açık dosyanınki, yoksa kök.
    pub(super) fn new_dir(&self) -> PathBuf {
        let sel = self.lists.get(&Panel::Files).map_or(0, |l| l.sel);
        let row = self.tree.rows.get(sel).filter(|_| self.focus == super::Focus::Sidebar);
        let dir = match row {
            Some(r) if r.dir => Some(r.path.clone()),
            Some(r) => r.path.parent().map(Into::into),
            None => self.current_path().and_then(|p| p.parent().map(Into::into)),
        };
        dir.filter(|d| d.starts_with(&self.root)).unwrap_or_else(|| self.root.clone())
    }

    /// Kutunun başlığına, kök değilse hangi klasörde çalışılacağını ekler.
    pub fn titled(&self, title: &str, dir: &Path) -> String {
        let rel = self.rel(dir);
        if rel.is_empty() { title.into() } else { format!("{title} · {rel}/") }
    }

    /// Panelin satırları.
    pub fn rows(&self, p: Panel) -> Vec<RowItem> {
        match p {
            Panel::Files => self.file_rows(),
            Panel::Outline => self.outline_rows(),
            Panel::Search => self.search_rows(),
            Panel::Git => self.git_rows(),
            Panel::Graph => self.graph_rows(),
            Panel::Changes => self.change_rows(),
            Panel::Problems => self.problem_rows(),
            Panel::Debug => self.debug_rows(),
        }
    }

    /// Klasör açık değilken gösterilen başlangıç satırları.
    fn start_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        let mut v = vec![
            self.note(s!("Açık klasör yok", "No folder open")),
            RowItem {
                right: vec![
                    self.button(s!("Klasör aç", "Open folder"), Act::Cmd(Command::AddWorkspace)),
                    self.button("SSH", Act::Cmd(Command::Ssh)),
                ],
                ..Default::default()
            },
        ];
        if !self.saved.is_empty() {
            v.push(self.head(s!("Oturumlar", "Sessions"), Vec::new()));
        }
        v.extend(self.saved.iter().take(8).map(|(n, dirs, _)| RowItem {
            left: vec![
                (format!("◈ {n}"), Style::new().fg(t.teal)),
                (
                    // Dar panele tam yol sığmaz; klasör adları yeter.
                    dirs.split(", ").fold("  ".into(), |s: String, d| {
                        let gap = if s.len() > 2 { ", " } else { "" };
                        s + gap + &super::shell::name(Path::new(d))
                    }),
                    Style::new().fg(t.faint),
                ),
            ],
            act: Some(Act::OpenSession(n.clone(), None)),
            del: Some(Act::AskDeleteSession(n.clone())),
            ..Default::default()
        }));
        // Uzak klasörün durup durmadığı bağlanmadan bilinmez.
        let known = |p: &PathBuf| crate::remote::parse(p).is_some() || p.is_dir();
        let recent: Vec<&PathBuf> = self.state.recent.iter().filter(|p| known(p)).take(8).collect();
        if !recent.is_empty() {
            v.push(self.head(s!("Son açılanlar", "Recent"), Vec::new()));
        }
        v.extend(recent.into_iter().map(|p| RowItem {
            left: vec![(super::menus::short(p), Style::new().fg(t.fg))],
            act: Some(Act::AddSpace(p.clone())),
            ..Default::default()
        }));
        v
    }

    /// Proje panelinin satırları.
    fn file_rows(&self) -> Vec<RowItem> {
        if self.empty {
            return self.start_rows();
        }
        if self.folded {
            return Vec::new();
        }
        let t = &self.theme;
        let cur = self.current_path();
        let fl = &self.filer;
        let found = fl.filter.as_ref().is_some_and(|q| !q.trim().is_empty());
        if found && self.tree.rows.is_empty() {
            return vec![self.note(s!("Eşleşme yok", "No matches"))];
        }
        let dirty: std::collections::HashSet<&Path> = self
            .docs
            .iter()
            .filter(|d| d.d.is_dirty())
            .filter_map(|d| d.d.path.as_deref())
            .collect();
        let errors = |p: &Path| {
            self.problems.get(p).map_or(0, |v| v.iter().filter(|d| d.severity == 1).count())
        };
        let cut = |p: &Path| {
            fl.clip.as_ref().is_some_and(|(v, c)| *c && v.iter().any(|x| p.starts_with(x)))
        };
        // Klasör, içindeki değişikliğin rengini taşır.
        let mut dirs: std::collections::HashSet<&Path> = Default::default();
        for p in self.git_letters.keys() {
            dirs.extend(p.ancestors().skip(1).take_while(|a| a.starts_with(&self.root)));
        }
        self.tree
            .rows
            .iter()
            .map(|r| {
                let l = self.git_letters.get(&r.path).copied();
                let fg = match l {
                    Some(c) => self.letter_color(c),
                    None if r.dir && dirs.contains(r.path.as_path()) => t.yellow,
                    None if r.dir => t.blue,
                    None => t.fg,
                };
                let mut st = Style::new().fg(fg);
                if cur.as_deref() == Some(&r.path) {
                    st = st.add_modifier(Modifier::BOLD);
                }
                if cut(&r.path) {
                    st = st.fg(t.faint).add_modifier(Modifier::ITALIC);
                }
                let mark = if r.dir { if r.open { "▾ " } else { "▸ " } } else { "  " };
                // Git harfinin solunda kaydedilmemiş dosyanın ve hataların işareti durur.
                let mut right = Vec::new();
                let e = if r.dir { 0 } else { errors(&r.path) };
                if e > 0 {
                    right.push((format!("{e} "), Style::new().fg(t.red), Act::None));
                }
                if dirty.contains(r.path.as_path()) {
                    right.push(("● ".into(), Style::new().fg(t.accent), Act::None));
                }
                right.extend(
                    l.map(|c| (format!("{c} "), Style::new().fg(self.letter_color(c)), Act::None)),
                );
                let mut left = vec![
                    (format!("{}{mark}", "  ".repeat(r.depth)), Style::new().fg(t.dim)),
                    (r.name.clone(), st),
                ];
                if found && let Some(d) = r.path.parent() {
                    left.push((format!("  {}", self.rel(d)), Style::new().fg(t.faint)));
                }
                let over = fl.over.as_ref().is_some_and(|d| r.path.starts_with(d));
                let bg = (over || fl.marked.contains(&r.path)).then_some(t.select);
                RowItem {
                    left,
                    right,
                    bg,
                    act: Some(if r.dir {
                        Act::ToggleDir(r.path.clone())
                    } else {
                        Act::Open(r.path.clone(), None)
                    }),
                    alt: None,
                    del: Some(Act::AskDelete(r.path.clone())),
                    path: Some(r.path.clone()),
                }
            })
            .collect()
    }

    /// Süzgeçten geçen tanımlar: (sıra, girdi).
    pub fn outline_shown(&self) -> Vec<(usize, &crate::outline::Entry)> {
        let q = self.outline_query.to_lowercase();
        let Some(d) = self.current().and_then(|id| self.doc(id)) else { return Vec::new() };
        d.outline
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || e.name.to_lowercase().contains(&q))
            .take(OUTLINE_MAX)
            .collect()
    }

    /// Özet panelinin satırları.
    fn outline_rows(&self) -> Vec<RowItem> {
        use crate::outline::{self, Kind};
        let t = &self.theme;
        let color = |k: Kind| match k {
            Kind::Func => t.blue,
            Kind::Type | Kind::Group => t.yellow,
            Kind::Enum => t.orange,
            Kind::Trait => t.mauve,
            Kind::Module => t.teal,
            Kind::Const => t.green,
            Kind::Heading(n) => crate::markdown::heading_color(n as usize, t),
        };
        let q = &self.outline_query;
        let mut v = vec![if q.is_empty() {
            self.note(s!("Yazınca süzer", "Type to filter"))
        } else {
            RowItem {
                left: vec![(format!("⌕ {q}"), Style::new().fg(t.accent))],
                ..Default::default()
            }
        }];
        let Some(d) = self.current().and_then(|id| self.doc(id)) else {
            return vec![self.note(s!("Bir dosya aç", "Open a file"))];
        };
        let here = outline::at(&d.outline, d.d.buffer.line_col(d.d.buffer.primary().head).0);
        let shown = self.outline_shown();
        if shown.is_empty() {
            v.push(self.note(if q.is_empty() {
                s!("Bu dosyada tanım yok", "No definitions in this file")
            } else {
                s!("Eşleşme yok", "No matches")
            }));
        }
        // İçerdeki satırın çizgisi, bağlı olduğu tanımın rengindedir.
        let mut above: Vec<Color> = Vec::new();
        v.extend(shown.into_iter().map(|(i, e)| {
            let c = color(e.kind);
            above.truncate(e.depth);
            let mut left: Vec<_> = (0..e.depth)
                .map(|k| ("▏ ".to_string(), Style::new().fg(*above.get(k).unwrap_or(&t.faint))))
                .collect();
            above.resize(e.depth, t.faint);
            above.push(c);
            let mut st = Style::new().fg(if matches!(e.kind, Kind::Heading(_)) { c } else { t.fg });
            if here == Some(i) {
                st = st.fg(t.accent).add_modifier(Modifier::BOLD);
            }
            if !matches!(e.kind, Kind::Heading(_)) {
                left.push((format!("{} ", e.kind.letter()), Style::new().fg(c)));
            }
            left.push((e.name.clone(), st));
            let no = Style::new().fg(if here == Some(i) { t.accent } else { t.faint });
            RowItem {
                left,
                right: vec![(format!("{}", e.line + 1), no, Act::None)],
                act: Some(Act::Goto(e.line)),
                ..Default::default()
            }
        }));
        v
    }

    /// Arama panelinin satırları.
    fn search_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        let s = &self.search;
        let mut v = Vec::new();
        let mut n = 0;
        let mut last = "";
        for h in &s.hits {
            if h.path != last {
                last = &h.path;
                n += 1;
                let (dir, name) = h.path.rsplit_once('/').unwrap_or(("", &h.path));
                v.push(RowItem {
                    left: vec![
                        (name.to_string(), Style::new().fg(t.blue).add_modifier(Modifier::BOLD)),
                        (format!("  {dir}"), Style::new().fg(t.dim)),
                    ],
                    act: Some(Act::Open(self.root.join(&h.path), None)),
                    path: Some(self.root.join(&h.path)),
                    ..Default::default()
                });
            }
            let c: Vec<char> = h.text.chars().collect();
            // Eşleşme dar panelde de görünsün diye satır onun az öncesinden başlar.
            let ws = c.iter().take_while(|c| c.is_whitespace()).count();
            let from = h.col.saturating_sub(12).max(ws).min(h.col).min(c.len());
            let end = (h.col + h.len).min(c.len()).max(from);
            let mid = h.col.min(c.len());
            let part =
                |a: usize, b: usize| c[a.min(b)..b].iter().collect::<String>().replace('\t', " ");
            v.push(RowItem {
                left: vec![
                    (format!("{:>4} ", h.line + 1), Style::new().fg(t.faint)),
                    (
                        format!("{}{}", if from > ws { "…" } else { "" }, part(from, mid)),
                        Style::new().fg(t.sub),
                    ),
                    (part(mid, end), Style::new().fg(t.bg).bg(t.yellow)),
                    (part(end, c.len()), Style::new().fg(t.sub)),
                ],
                act: Some(Act::Open(self.root.join(&h.path), Some((h.line, h.col)))),
                path: Some(self.root.join(&h.path)),
                ..Default::default()
            });
        }
        let limit =
            if s.hits.len() >= project::MAX_HITS { s!(" (sınır)", " (limit)") } else { "" };
        let head = if s.error {
            s!("Geçersiz düzenli ifade", "Invalid regular expression").to_string()
        } else if s.q.text.chars().count() < 2 {
            s!("En az 2 karakter yaz", "Type at least 2 characters").into()
        } else if !s.done {
            f!("Aranıyor… {}", "Searching… {}", s.hits.len())
        } else if s.hits.is_empty() {
            s!("Sonuç yok", "No results").into()
        } else {
            f!("{n} dosyada {} sonuç{limit}", "{} results in {n} files{limit}", s.hits.len(); n, limit)
        };
        v.insert(0, self.note(head));
        v
    }

    /// Git panelinin satırları.
    fn git_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        let Some(g) = &self.git else {
            let e = self.git_error.as_deref().unwrap_or(s!("Okunuyor…", "Reading…"));
            if e.contains("not a git repository") {
                let mut r =
                    self.note(s!("Burası bir Git deposu değil.", "This is not a Git repository."));
                r.right = Vec::new();
                let b = RowItem {
                    right: vec![self.button(
                        s!("Depo oluştur (git init)", "Create repository (git init)"),
                        Act::RunInTerminal("git init".into()),
                    )],
                    ..Default::default()
                };
                return vec![r, b];
            }
            return vec![self.note(e)];
        };
        let mut v = Vec::new();
        let sync = match (g.upstream, g.ahead, g.behind) {
            (false, ..) => s!(" (uzak dal yok)", " (no upstream)").to_string(),
            (_, 0, 0) => String::new(),
            (_, a, b) => format!(" ↑{a} ↓{b}"),
        };
        v.push(RowItem {
            left: vec![
                (format!("⎇ {}", g.branch), Style::new().fg(t.mauve).add_modifier(Modifier::BOLD)),
                (sync, Style::new().fg(t.dim)),
            ],
            act: Some(Act::Cmd(Command::SwitchBranch)),
            ..Default::default()
        });
        v.push(RowItem {
            right: vec![
                self.button("Commit", Act::Cmd(Command::Commit)),
                self.button("Pull", Act::Cmd(Command::GitPull)),
                self.button("Push", Act::Cmd(Command::GitPush)),
            ],
            left: self
                .git_busy
                .map(|b| (format!("{b}… "), Style::new().fg(t.orange)))
                .into_iter()
                .collect(),
            ..Default::default()
        });
        let row = |e: &git::Entry, staged: bool| {
            let (dir, name) = e.path.rsplit_once('/').unwrap_or(("", &e.path));
            let c = if staged { e.index } else { e.letter() };
            let paths: Vec<String> =
                std::iter::once(e.path.clone()).chain(e.from.clone().filter(|_| staged)).collect();
            let toggle = if staged { Act::Unstage(paths) } else { Act::Stage(paths) };
            let mut right = Vec::new();
            if !staged {
                right.push((" ↶ ".into(), Style::new().fg(t.red), Act::AskDiscard(e.path.clone())));
            }
            right.push((
                if staged { " − " } else { " + " }.into(),
                Style::new().fg(t.green).add_modifier(Modifier::BOLD),
                toggle.clone(),
            ));
            let open = if e.conflict() || (e.untracked() && g.top.join(&e.path).is_file()) {
                Act::Open(g.top.join(&e.path), None)
            } else {
                Act::GitDiff(e.path.clone(), staged)
            };
            RowItem {
                left: vec![
                    (format!(" {c} "), Style::new().fg(self.letter_color(c))),
                    (name.to_string(), Style::new().fg(t.fg)),
                    (format!("  {dir}"), Style::new().fg(t.faint)),
                ],
                right,
                act: Some(open),
                alt: Some(toggle),
                del: (!staged).then(|| Act::AskDiscard(e.path.clone())),
                path: Some(g.top.join(&e.path)),
                bg: None,
            }
        };
        let staged: Vec<_> = g.entries.iter().filter(|e| e.staged()).collect();
        let work: Vec<_> = g.entries.iter().filter(|e| e.unstaged()).collect();
        let all = |v: &[&git::Entry]| {
            v.iter()
                .flat_map(|e| std::iter::once(e.path.clone()).chain(e.from.clone()))
                .collect::<Vec<_>>()
        };
        if !staged.is_empty() {
            v.push(self.head(
                f!("Hazır ({})", "Staged ({})", staged.len()),
                vec![self.button("−", Act::Unstage(all(&staged)))],
            ));
            v.extend(staged.iter().map(|e| row(e, true)));
        }
        if !work.is_empty() {
            v.push(self.head(
                f!("Değişen ({})", "Changed ({})", work.len()),
                vec![self.button("+", Act::Stage(all(&work)))],
            ));
            v.extend(work.iter().map(|e| row(e, false)));
        }
        if g.entries.is_empty() {
            v.push(self.note(s!("Değişiklik yok", "No changes")));
        }
        if !g.log.is_empty() {
            v.push(self.head(s!("Son commit'ler", "Recent commits"), Vec::new()));
            v.extend(g.log.iter().map(|(id, s, when)| RowItem {
                left: vec![
                    (format!(" {s}"), Style::new().fg(t.sub)),
                    (format!("  {}", git::ago(when)), Style::new().fg(t.faint)),
                ],
                act: Some(Act::ShowCommit(id.clone())),
                ..Default::default()
            }));
            if g.log.len() >= self.log_size {
                v.push(RowItem {
                    left: vec![(s!(" Daha eski…", " Older…").into(), Style::new().fg(t.accent))],
                    act: Some(Act::OlderCommits),
                    ..Default::default()
                });
            }
        }
        v
    }

    /// Graf panelinin satırları.
    fn graph_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        if self.empty {
            return self.start_rows();
        }
        if !self.graph_ready {
            let mut v = vec![self.note(self.graph_note())];
            if !self.graph_started() {
                v.push(RowItem {
                    right: vec![self.button(s!("Grafı kur", "Build the graph"), Act::BuildGraph)],
                    ..Default::default()
                });
            }
            return v;
        }
        let mut v = Vec::new();
        match self.graph.graphify {
            Some(true) => v.push(self.note(s!("graphify katmanı açık", "graphify layer is on"))),
            Some(false) => v.push(self.note(s!(
                "graphify katmanı eski, /graphify --update ile yenilenir",
                "graphify layer is outdated, refresh with /graphify --update"
            ))),
            None => {}
        }
        if let Some(f) = self.graph_file() {
            let back = (!self.graph_history.is_empty())
                .then(|| self.button(s!("‹ geri", "‹ back"), Act::GraphBack));
            v.push(RowItem {
                left: vec![(
                    format!("● {f}"),
                    Style::new().fg(t.mauve).add_modifier(Modifier::BOLD),
                )],
                right: back.into_iter().collect(),
                act: Some(Act::Open(self.root.join(&f), None)),
                ..Default::default()
            });
            v.push(RowItem {
                right: vec![
                    self.button(s!("Aç", "Open"), Act::GraphOpen),
                    self.button(s!("Kopyala", "Copy"), Act::ContextOf(f.clone(), false)),
                    self.button(s!("Terminale", "To terminal"), Act::ContextOf(f.clone(), true)),
                ],
                ..Default::default()
            });
            let (ins, outs) = self.graph.neighbors(&f);
            for (title, list) in [
                (s!("Bunu kullananlar", "Used by"), ins),
                (s!("Bunun kullandıkları", "Uses"), outs),
            ] {
                v.push(self.head(format!("{title} ({})", list.len()), Vec::new()));
                for n in list {
                    let name = n.file.rsplit('/').next().unwrap_or(&n.file).to_string();
                    v.push(RowItem {
                        left: vec![
                            (if n.guess { " ┄ " } else { " ─ " }.into(), Style::new().fg(t.faint)),
                            (name, Style::new().fg(if n.guess { t.sub } else { t.fg })),
                            (format!("  {}", n.why), Style::new().fg(t.dim)),
                        ],
                        act: Some(Act::GraphCenter(n.file.clone())),
                        alt: Some(Act::Open(self.root.join(&n.file), None)),
                        path: Some(self.root.join(&n.file)),
                        ..Default::default()
                    });
                }
            }
        }
        let hubs = self.graph.hubs(12);
        if !hubs.is_empty() {
            v.push(self.head(s!("En bağlantılı dosyalar", "Most connected files"), Vec::new()));
            v.extend(hubs.into_iter().map(|(f, n)| RowItem {
                left: vec![
                    (format!(" {n:>3} "), Style::new().fg(t.orange)),
                    (f.clone(), Style::new().fg(t.fg)),
                ],
                act: Some(Act::GraphCenter(f.clone())),
                alt: Some(Act::Open(self.root.join(&f), None)),
                path: Some(self.root.join(&f)),
                ..Default::default()
            }));
        }
        v
    }

    /// Değişimler panelinin satırları.
    fn change_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        if self.changes.is_empty() {
            return vec![
                self.note(s!("Dışarıdan değişiklik yok.", "No outside changes.")),
                self.note(s!(
                    "AI aracın ya da başka bir program dosya değiştirince burada görünür.",
                    "Files changed by your AI tool or other programs appear here."
                )),
            ];
        }
        let mut v = vec![self.head(
            f!("{} dosya değişti", "Changed files: {}", self.changes.len()),
            vec![self.button(s!("Hepsi görüldü", "Mark all seen"), Act::SeenAll)],
        )];
        v.extend(self.changes.iter().map(|c| {
            let r = self.rel(&c.path);
            let (dir, name) = r.rsplit_once('/').unwrap_or(("", &r));
            RowItem {
                left: vec![
                    (
                        if c.deleted { " ✕ " } else { " ◆ " }.into(),
                        Style::new().fg(if c.deleted { t.red } else { t.mauve }),
                    ),
                    (name.to_string(), Style::new().fg(t.fg)),
                    (format!("  {} {dir}", ago(c.at)), Style::new().fg(t.faint)),
                ],
                right: vec![(" ✓ ".into(), Style::new().fg(t.green), Act::Seen(c.path.clone()))],
                act: Some(Act::ShowChange(c.path.clone())),
                alt: Some(Act::Seen(c.path.clone())),
                path: Some(c.path.clone()),
                ..Default::default()
            }
        }));
        v
    }

    /// Sorunlar panelinin satırları.
    fn problem_rows(&self) -> Vec<RowItem> {
        let t = &self.theme;
        let mut v: Vec<RowItem> = self
            .lsp_error
            .iter()
            .map(|e| RowItem {
                left: vec![(e.clone(), Style::new().fg(t.red))],
                act: Some(Act::CopyText(e.clone())),
                ..Default::default()
            })
            .collect();
        for (p, d) in &self.problems {
            v.push(RowItem {
                left: vec![(self.rel(p), Style::new().fg(t.blue).add_modifier(Modifier::BOLD))],
                act: Some(Act::Open(p.clone(), None)),
                ..Default::default()
            });
            for x in d {
                v.push(RowItem {
                    left: vec![
                        (" ● ".into(), Style::new().fg(self.severity(x.severity))),
                        (format!("{} ", x.start.line + 1), Style::new().fg(t.faint)),
                        (x.message.lines().next().unwrap_or("").to_string(), Style::new().fg(t.fg)),
                    ],
                    act: Some(Act::Open(p.clone(), Some((x.start.line, x.start.utf16)))),
                    ..Default::default()
                });
            }
        }
        if v.is_empty() {
            v.push(self.note(if self.lsp.is_empty() {
                s!("Çalışan dil sunucusu yok", "No language server is running")
            } else {
                s!("Sorun yok", "No problems")
            }));
        }
        v
    }

    /// Sorunun önem rengi: 1 hata, 2 uyarı, 3 bilgi.
    pub fn severity(&self, s: u8) -> Color {
        match s {
            1 => self.theme.red,
            2 => self.theme.yellow,
            3 => self.theme.blue,
            _ => self.theme.teal,
        }
    }

    /// Satırın sağ tık menüsü.
    pub fn row_menu(&self, r: &RowItem) -> Vec<Item> {
        if self.panel == Panel::Files && !self.empty {
            return self.file_menu(r.path.as_deref());
        }
        let mut v = Vec::new();
        if let Some(p) = &r.path {
            let rel = self.rel(p);
            if p.is_file() {
                v.push(Item::new(s!("Aç", "Open"), "", Act::Open(p.clone(), None)));
                v.push(Item::new(
                    s!("AI bağlamını kopyala", "Copy AI context"),
                    "",
                    Act::ContextOf(rel.clone(), false),
                ));
                v.push(Item::new(
                    s!("AI bağlamını terminale yapıştır", "Paste AI context into terminal"),
                    "",
                    Act::ContextOf(rel.clone(), true),
                ));
            }
            v.push(Item::new(s!("Yolu kopyala", "Copy path"), "", Act::CopyText(rel)));
        }
        v
    }

    /// Ağacın sağ tık menüsü; `p` yoksa boş yere basılmıştır.
    fn file_menu(&self, p: Option<&Path>) -> Vec<Item> {
        let sep = || Item::new(super::menus::SEPARATOR, "", Act::None);
        let dir = match p {
            Some(p) if p.is_dir() => p.to_path_buf(),
            Some(p) => p.parent().unwrap_or(&self.root).to_path_buf(),
            None => self.root.clone(),
        };
        let n = self.picked().len().max(1);
        let many = p.is_some() && n > 1;
        let mut v = Vec::new();
        if let Some(p) = p.filter(|p| p.is_file() && !many) {
            v.push(Item::new(s!("Aç", "Open"), "Enter", Act::Open(p.into(), None)));
            v.push(Item::new(
                s!("Yan bölmede aç", "Open in the other pane"),
                "",
                Act::OpenBeside(p.into()),
            ));
            v.push(sep());
        }
        if !many {
            v.push(Item::new(s!("Yeni dosya…", "New file…"), "", Act::NewFileIn(dir.clone())));
            v.push(Item::new(s!("Yeni klasör…", "New folder…"), "", Act::NewDirIn(dir.clone())));
            v.push(sep());
        }
        if p.is_some() {
            let of = |one: &str| if many { format!("{one} ({n})") } else { one.into() };
            v.push(Item::new(of(s!("Kes", "Cut")), "Ctrl+X", Act::FileClip(true)));
            v.push(Item::new(of(s!("Kopyala", "Copy")), "Ctrl+C", Act::FileClip(false)));
        }
        if self.filer.clip.is_some() {
            v.push(Item::new(s!("Yapıştır", "Paste"), "Ctrl+V", Act::FilePaste(dir.clone())));
        }
        if let Some(p) = p {
            v.push(Item::new(s!("Çoğalt", "Duplicate"), "Ctrl+D", Act::FileDuplicate));
            if !many {
                v.push(Item::new(
                    s!("Yeniden adlandır…", "Rename…"),
                    "F2",
                    Act::RenamePath(p.into()),
                ));
            }
            v.push(Item::new(s!("Sil…", "Delete…"), "Delete", Act::AskDeletePicked));
            v.push(sep());
            if !many {
                let rel = self.rel(p);
                v.push(Item::new(s!("Yolu kopyala", "Copy path"), "", Act::CopyText(rel.clone())));
                v.push(Item::new(
                    s!("Tam yolu kopyala", "Copy full path"),
                    "",
                    Act::CopyText(p.display().to_string()),
                ));
                if p.is_file() {
                    v.push(Item::new(
                        s!("AI bağlamını kopyala", "Copy AI context"),
                        "",
                        Act::ContextOf(rel.clone(), false),
                    ));
                    v.push(Item::new(
                        s!("AI bağlamını terminale yapıştır", "Paste AI context into terminal"),
                        "",
                        Act::ContextOf(rel, true),
                    ));
                }
            }
        }
        if let (None, Some(l)) = (p, &self.far.link) {
            v.push(Item::new(
                s!("Bağlanma yolunu değiştir…", "Change how to connect…"),
                "",
                Act::SshAsk(l.host.clone()),
            ));
        }
        if !many {
            v.push(Item::new(
                s!("Burada terminal aç", "Open terminal here"),
                "",
                Act::TerminalIn(dir.clone()),
            ));
            v.push(Item::new(
                s!("Dosya yöneticisinde göster", "Show in file manager"),
                "",
                Act::ShowFolder(dir),
            ));
            v.push(Item::new(
                s!("Gizlileri göster / sakla", "Show / hide hidden files"),
                "",
                Act::Cmd(Command::ToggleHidden),
            ));
        }
        v
    }
}
