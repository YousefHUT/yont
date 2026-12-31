//! Bölmeler, sekmeler ve kenar paneli.

use super::editor_view::Scroll;
use super::*;
use crate::s;

impl App {
    /// Editörü ikiye böler ya da iki bölmeyi birleştirir.
    pub(super) fn toggle_split(&mut self) {
        if self.panes.len() > 1 {
            let tail = self.panes.pop().unwrap();
            let first = &mut self.panes[0];
            for t in tail.tabs {
                let dup = matches!(&t, Tab::Doc { id, .. } if first.tabs.iter().any(|x| matches!(x, Tab::Doc { id: i, .. } if i == id)));
                if !dup {
                    first.tabs.push(t);
                }
            }
            self.pane = 0;
            self.tidy_panes();
        } else if let Some(id) = self.current() {
            self.panes.push(Pane {
                tabs: vec![Tab::Doc { id, scroll: Scroll::default() }],
                follow: true,
                ..Default::default()
            });
            self.pane = 1;
        }
    }

    /// Sekmeyi `to` sırasının önüne taşır; kaydırma yeri sekmeyle gider.
    pub fn move_tab(&mut self, from: (usize, usize), to: (usize, usize)) {
        let ((a, i), (b, mut j)) = (from, to);
        if b >= self.panes.len() || self.panes.get(a).is_none_or(|p| i >= p.tabs.len()) {
            return;
        }
        let p = &mut self.panes[a];
        let t = p.tabs.remove(i);
        if a == b {
            j = if j > i { j - 1 } else { j }.min(p.tabs.len());
            p.tabs.insert(j, t);
            p.active = j;
        } else {
            if p.active > i || p.active >= p.tabs.len() {
                p.active = p.active.saturating_sub(1);
            }
            let q = &mut self.panes[b];
            // Dosya orada zaten açıksa ikinci sekme oluşmaz.
            let same = |x: &Tab| matches!((x, &t), (Tab::Doc { id: m, .. }, Tab::Doc { id: n, .. }) if m == n);
            q.active = match q.tabs.iter().position(same) {
                Some(k) => k,
                None => {
                    j = j.min(q.tabs.len());
                    q.tabs.insert(j, t);
                    j
                }
            };
            self.pane = b;
        }
        self.focus = Focus::Editor;
        self.tidy_panes();
        self.sync_find();
    }

    /// Açık dosyanın önizleme sekmesini açar ya da kapatır.
    pub(super) fn toggle_preview(&mut self) {
        let find = |a: &App| {
            a.panes.iter().enumerate().find_map(|(k, p)| {
                Some((k, p.tabs.iter().position(|t| matches!(t, Tab::Preview { .. }))?))
            })
        };
        if let Some((k, i)) = find(self) {
            let keep = self.pane;
            self.panes[k].tabs.remove(i);
            let p = &mut self.panes[k];
            p.active = p.active.min(p.tabs.len().saturating_sub(1));
            self.tidy_panes();
            self.pane = keep.min(self.panes.len() - 1);
            return;
        }
        let Some(id) = self.current() else { return };
        if self.doc(id).is_none_or(|d| crate::preview::kind(&d.d.ext()).is_none()) {
            return self.say(
                Level::Info,
                s!(
                    "Önizleme Markdown, HTML, CSV, JSON ve görseller içindir",
                    "Preview works for Markdown, HTML, CSV, JSON and images"
                ),
            );
        }
        let tab = Tab::Preview { id, scroll: 0 };
        if self.vertical() && !self.layout.as_ref().is_some_and(|l| l.fits_two()) {
            return self.push_tab(tab);
        }
        let other = 1 - self.pane.min(1);
        if self.panes.len() > 1 {
            let p = &mut self.panes[other];
            p.tabs.push(tab);
            p.active = p.tabs.len() - 1;
        } else {
            self.panes.push(Pane { tabs: vec![tab], ..Default::default() });
        }
    }

    /// Paneli açar ve odağı ona verir.
    pub fn show_panel(&mut self, p: Panel) {
        self.panel = p;
        self.space_sel = None;
        self.set_side(true);
        self.focus = Focus::Sidebar;
        (self.search_focus, self.commit_focus) = (false, false);
        if p == Panel::Git {
            self.refresh_git();
        }
    }

    /// Sekmede yazan ad; aynı adlı iki dosyada klasör de görünür.
    pub fn tab_title(&self, pane: usize, i: usize) -> String {
        match &self.panes[pane].tabs[i] {
            Tab::Doc { id, .. } => self.doc(*id).map_or(String::new(), |d| {
                let n = d.d.name();
                // Aynı adlı iki dosya klasörüyle ayırt edilir.
                let twin = self.docs.iter().filter(|o| o.d.name() == n).count() > 1;
                let dir =
                    d.d.path
                        .as_ref()
                        .and_then(|p| p.parent()?.file_name())
                        .map(|d| d.to_string_lossy().into_owned());
                match dir {
                    Some(d) if twin => format!("{d}/{n}"),
                    _ => n,
                }
            }),
            Tab::Preview { id, .. } => {
                format!("◫ {}", self.doc(*id).map_or(String::new(), |d| d.d.name()))
            }
            Tab::View(v) => v.title.clone(),
            Tab::Image(p, _) => format!("▣ {}", shell::name(p)),
            Tab::Hex(h) => format!("▦ {}", shell::name(&h.f.path)),
            Tab::Graph => s!("Graf", "Graph").into(),
        }
    }
}
