//! Üst menü, tema ve dil listeleri, klasör seçici.

use super::layout::Mode;
use super::overlay::{Item, Kind, Overlay, Picker};
use super::shell::name;
use super::{Act, App, Level, Panel};
use crate::keymap::Command as C;
use crate::sessions::Sessions;
use crate::text::Buffer;
use crate::{config, f, s, theme};
use std::path::{Path, PathBuf};
use unicode_width::UnicodeWidthStr;

pub const SEPARATOR: &str = "─";

pub fn titles() -> [&'static str; 3] {
    [s!("Dosya", "File"), s!("Düzen", "Edit"), s!("Görünüm", "View")]
}

/// Paneli açıp kapatan düğme ile menü adlarının toplam genişliği.
pub fn width() -> u16 {
    3 + titles().iter().map(|t| t.width() as u16 + 2).sum::<u16>()
}

/// Ev klasörünü `~` ile kısaltır.
pub fn short(p: &Path) -> String {
    match p.strip_prefix(config::home()) {
        Ok(r) if r.as_os_str().is_empty() => "~".into(),
        Ok(r) => format!("~/{}", r.display()),
        Err(_) => p.display().to_string(),
    }
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !name(p).starts_with('.'))
        .collect();
    v.sort_by_key(|p| name(p).to_lowercase());
    v
}

fn folder_items(dir: &Path) -> Vec<Item> {
    subdirs(dir)
        .into_iter()
        .map(|p| {
            Item::new(name(&p), if p.join(".git").exists() { "git" } else { "" }, Act::Browse(p))
        })
        .collect()
}

/// Yazılan yola göre klasörler: `~/Projeler/yo` → `~/Projeler` içindeki "yo" ile eşleşenler.
pub fn typed_folders(q: &str) -> Vec<Item> {
    let full = match q.strip_prefix('~') {
        Some(r) => format!("{}{r}", config::home().display()),
        None => q.to_string(),
    };
    // Ayraç klasörde kalır: `/` ve `C:\` onsuz başka bir yeri gösterir.
    let (dir, rest) =
        full.rfind(std::path::is_separator).map_or((&*full, ""), |i| full.split_at(i + 1));
    let mut v: Vec<Item> = folder_items(Path::new(dir))
        .into_iter()
        .filter(|i| i.label.to_lowercase().contains(&rest.to_lowercase()))
        .collect();
    let p = PathBuf::from(&full);
    if p.is_dir() {
        v.insert(0, open_item(&p));
    }
    v
}

fn open_item(p: &Path) -> Item {
    Item::new(
        f!("✓ Bu klasörü aç: {}", "✓ Open this folder: {}", short(p)),
        "",
        Act::AddSpace(p.into()),
    )
}

impl App {
    fn entry(&self, c: C) -> Item {
        let (g, t) = c.parts();
        let t = if c == C::Terminal { g } else { t };
        Item::new(format!("  {t}"), self.keys.label(c), Act::Cmd(c))
    }

    fn check(&self, c: C, on: bool) -> Item {
        let mut i = self.entry(c);
        if on {
            i.label.replace_range(..2, "✓ ");
        }
        i
    }

    fn menu_items(&self, i: usize) -> Vec<Item> {
        let sep = || Item::new(SEPARATOR, "", Act::None);
        let e = |c| self.entry(c);
        match i {
            0 => {
                let mut v = vec![
                    e(C::NewTab),
                    e(C::FindFile),
                    e(C::Open),
                    sep(),
                    e(C::Save),
                    e(C::SaveAs),
                    e(C::SaveAll),
                    e(C::OpenExternal),
                    sep(),
                    e(C::AddWorkspace),
                ];
                if self.spaces.len() > 1 {
                    v.push(e(C::NextWorkspace));
                }
                if !self.empty {
                    v.push(e(C::CloseWorkspace));
                }
                v.extend([sep(), e(C::OpenSession)]);
                if !self.empty {
                    v.push(e(C::SaveSession));
                }
                v.extend([sep(), e(C::OpenConfig), e(C::CloseTab), e(C::Quit)]);
                v
            }
            1 => vec![
                e(C::Undo),
                e(C::Redo),
                sep(),
                e(C::Cut),
                e(C::Copy),
                e(C::Paste),
                e(C::SelectAll),
                sep(),
                e(C::Find),
                e(C::Replace),
                e(C::ProjectSearch),
                sep(),
                e(C::ToggleComment),
                e(C::Restructure),
                e(C::IndentSettings),
            ],
            _ => {
                let wrap = self.current().and_then(|i| self.doc(i)).is_some_and(|d| d.d.wrap);
                let preview = self
                    .panes
                    .iter()
                    .flat_map(|p| &p.tabs)
                    .any(|t| matches!(t, super::Tab::Preview { .. }));
                let p = |c, k| self.check(c, self.panel_shown() && self.panel == k);
                let full = self.vertical().then(|| self.check(C::FullPanels, self.full_panels()));
                let mut v = vec![
                    e(C::ToggleTheme),
                    e(C::Language),
                    sep(),
                    self.check(C::Sidebar, self.panel_shown()),
                    self.check(C::Minimap, self.minimap),
                    self.check(C::ToggleWrap, wrap),
                    self.check(C::Preview, preview),
                    self.check(C::Split, self.panes.len() > 1),
                    self.check(C::Terminal, self.term_open),
                    sep(),
                    p(C::ShowFiles, Panel::Files),
                    p(C::ShowSearch, Panel::Search),
                    p(C::ShowGit, Panel::Git),
                    p(C::ShowGraph, Panel::Graph),
                    p(C::ShowChanges, Panel::Changes),
                    p(C::ShowProblems, Panel::Problems),
                    sep(),
                    e(C::Palette),
                    e(C::Help),
                ];
                // Yalnızca dikey pencerede işe yarar.
                v.splice(4..4, full);
                v
            }
        }
    }

    /// Menü adlarının başladığı sütun: önlerinde kenar paneli düğmesi varsa ondan sonra.
    pub fn menu_at(&self) -> u16 {
        if self.vertical() && self.full_panels() { 0 } else { 3 }
    }

    pub fn open_menu(&mut self, i: usize) {
        let mobile = self.layout.as_ref().is_some_and(|l| l.mode == Mode::Mobile);
        let x = if mobile && !self.full_panels() {
            0
        } else {
            self.menu_at() + titles().iter().take(i).map(|t| t.width() as u16 + 2).sum::<u16>()
        };
        let items = self.menu_items(i);
        self.menu((x, 1), items);
        if let Some(Overlay::Pick(p)) = &mut self.overlay {
            p.menu = Some(i);
        }
    }

    /// Telefon düzeninde menüler tek düğmenin altındadır.
    pub fn open_mobile_menu(&mut self) {
        let mut v: Vec<Item> = titles()
            .iter()
            .enumerate()
            .map(|(i, t)| Item::new(format!("{t}  ›"), "", Act::Menu(i)))
            .collect();
        v.push(Item::new(C::Sidebar.parts().1, self.keys.label(C::Sidebar), Act::Cmd(C::Sidebar)));
        v.push(Item::new(s!("Komutlar", "Commands"), "", Act::Cmd(C::Palette)));
        self.menu((0, 1), v);
    }

    /// Alt çubuğa sığmayan paneller; liste çubuğun hemen üstünde açılır.
    pub fn more_menu(&mut self) {
        let p = |c, k| self.check(c, self.panel_shown() && self.panel == k);
        let mut v = vec![
            p(C::ShowChanges, Panel::Changes),
            p(C::ShowGraph, Panel::Graph),
            p(C::ShowProblems, Panel::Problems),
            Item::new(SEPARATOR, "", Act::None),
            self.entry(C::Palette),
        ];
        if self.full_panels() {
            v.insert(3, self.check(C::Terminal, self.term_open));
        }
        let y = self.size.1.saturating_sub(v.len() as u16 + 3);
        let x =
            self.layout.as_ref().and_then(|l| l.nav).map_or(0, |n| n.right().saturating_sub(12));
        self.menu((x, y), v);
    }

    pub fn theme_menu(&mut self) {
        let cur = self.theme.id;
        let items = theme::ALL
            .iter()
            .map(|t| {
                Item::new(
                    t.name,
                    if t.dark { s!("koyu", "dark") } else { s!("açık", "light") },
                    Act::Theme(t.id),
                )
            })
            .collect();
        let mut p = Picker::list(s!("Tema", "Theme"), items);
        p.kind = Kind::Themes(cur);
        p.sel = theme::ALL.iter().position(|t| t.id == cur).unwrap_or(0);
        self.overlay = Some(Overlay::Pick(p));
    }

    pub fn language_menu(&mut self) {
        let cur = self.state.lang.clone().unwrap_or_else(|| self.cfg.dil.clone());
        let items = crate::lang::ALL
            .iter()
            .copied()
            .chain([("oto", s!("Sistem dili", "System language"))])
            .map(|(k, n)| {
                Item::new(n, if k == cur { s!("şu anki", "current") } else { "" }, Act::Lang(k))
            })
            .collect();
        self.overlay = Some(Overlay::Pick(Picker::list(s!("Dil", "Language"), items)));
    }

    pub fn apply_theme(&mut self, id: &str) {
        let t = theme::by_name(id);
        if t.id == self.theme.id {
            return;
        }
        self.theme = t;
        self.high.send(crate::syntax::Req::Theme(t.syntax));
        for x in &mut self.terms {
            x.set_colors(t.fg, t.deep);
        }
        for tab in self.panes.iter_mut().flat_map(|p| &mut p.tabs) {
            if let super::Tab::View(v) = tab
                && v.source != super::viewer::Source::Text
            {
                v.build(&t);
            }
        }
    }

    /// Tema listesinde gezinirken seçili tema hemen uygulanır.
    pub fn try_theme(&mut self) {
        let id = match &self.overlay {
            Some(Overlay::Pick(p)) if matches!(p.kind, Kind::Themes(_)) => {
                match p.shown.get(p.sel).map(|i| &i.0.act) {
                    Some(Act::Theme(id)) => *id,
                    _ => return,
                }
            }
            _ => return,
        };
        self.apply_theme(id);
    }

    /// Açık kutuyu seçim yapmadan kapatır; denenen tema eskisine döner.
    pub fn cancel_overlay(&mut self) {
        if let Some(Overlay::Pick(p)) = self.overlay.take()
            && let Kind::Themes(id) = p.kind
        {
            self.apply_theme(id);
        }
    }

    pub fn browse(&mut self, dir: &Path, start: bool) {
        let mut items = vec![open_item(dir)];
        if start {
            let open: Vec<&PathBuf> = self.spaces.iter().map(|s| &s.2).collect();
            let recent: Vec<Item> = self
                .state
                .recent
                .iter()
                .filter(|p| !open.contains(p) && p.is_dir())
                .take(5)
                .map(|p| Item::new(short(p), s!("son açılan", "recent"), Act::AddSpace(p.clone())))
                .collect();
            items.extend(recent);
        }
        if let Some(p) = dir.parent() {
            items.push(Item::new("..", short(p), Act::Browse(p.into())));
        }
        items.extend(folder_items(dir));
        let mut p = Picker::list(s!("Çalışma alanı ekle", "Add workspace"), items);
        p.kind = Kind::Folders;
        // İlk açılışta üst klasör yanlışlıkla eklenmesin diye seçim listeden başlar.
        let first = p.shown.iter().position(|(i, _)| !i.label.starts_with(['✓', '.']));
        p.sel = first.filter(|_| start).unwrap_or(0);
        p.query = Buffer::from_text("");
        self.overlay = Some(Overlay::Pick(p));
    }

    pub fn session_menu(&mut self) {
        self.saved = Sessions::load().list();
        if self.saved.is_empty() {
            return self.say(
                Level::Info,
                s!(
                    "Kayıtlı oturum yok. Dosya > Oturumu kaydet ile oluştur.",
                    "No saved sessions. Create one with File > Save session."
                ),
            );
        }
        let items = self
            .saved
            .iter()
            .map(|(n, dirs, used)| {
                let mut d = format!("{dirs}  {}", crate::git::ago(&used.to_string()));
                if self.session.as_ref() == Some(n) {
                    d = f!("{d} · açık", "{d} · open"; d);
                }
                Item::new(n.clone(), d, Act::OpenSession(n.clone(), None))
            })
            .collect();
        let mut p = Picker::list(s!("Oturum aç", "Open session"), items);
        p.kind = Kind::Sessions;
        self.overlay = Some(Overlay::Pick(p));
    }

    pub fn dirty_names(&self) -> Vec<String> {
        self.docs.iter().filter(|d| d.d.is_dirty()).map(|d| d.d.name()).collect()
    }

    pub fn save_dirty(&mut self) -> bool {
        let ids: Vec<u64> = self.docs.iter().filter(|d| d.d.is_dirty()).map(|d| d.d.id).collect();
        ids.into_iter().all(|i| self.save(i, false))
    }

    /// Çalışma alanını kapatır; kaydedilmemiş dosya varsa sorar.
    pub fn ask_close(&mut self) {
        if self.empty {
            return;
        }
        let v = self.dirty_names();
        if v.is_empty() && self.terms.is_empty() {
            self.save_session();
            self.close = true;
            return;
        }
        let n = name(&self.root);
        let mut t = f!("{n} çalışma alanı kapatılsın mı?", "Close the workspace {n}?"; n);
        if !self.terms.is_empty() {
            t += &f!(
                "\n{} terminal ve içinde çalışanlar da kapanır.",
                "\n{} terminals and what runs in them will close too.",
                self.terms.len()
            );
        }
        if v.is_empty() {
            return self.confirm(
                t,
                vec![
                    (s!("Kapat", "Close"), Act::CloseSpaceNow(false)),
                    (s!("Vazgeç", "Cancel"), Act::None),
                ],
            );
        }
        t += &f!("\nKaydedilmemiş: {}", "\nUnsaved: {}", v.join(", "));
        self.confirm(
            t,
            vec![
                (s!("Kaydet ve kapat", "Save and close"), Act::CloseSpaceNow(true)),
                (s!("Kaydetmeden kapat", "Close without saving"), Act::CloseSpaceNow(false)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    pub fn open_external(&mut self, p: &Path) {
        if self.docs.iter().any(|d| d.d.path.as_deref() == Some(p) && d.d.is_dirty()) {
            self.say(
                Level::Info,
                s!(
                    "Kaydedilmemiş değişiklikler dışarıda görünmez",
                    "Unsaved changes will not show outside"
                ),
            );
        }
        match super::actions::launch(p.as_os_str()) {
            Ok(()) => {}
            Err(_) => self.say(
                Level::Bad,
                s!("Varsayılan program başlatılamadı", "Could not start the default program"),
            ),
        }
    }
}
