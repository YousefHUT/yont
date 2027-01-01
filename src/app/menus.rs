//! Üst menü, tema ve dil listeleri, klasör seçici.

use super::overlay::{Item, Kind, Overlay, Picker};
use super::shell::name;
use super::{Act, App, Level, Panel};
use crate::keymap::Command as C;
use crate::sessions::Sessions;
use crate::text::Buffer;
use crate::{config, f, s, theme};
use std::path::{Path, PathBuf};
use unicode_width::UnicodeWidthStr;

/// Menüde ayırıcı çizgi olan satırın adı.
pub const SEPARATOR: &str = "─";

/// Üst menülerin adları.
pub fn titles() -> [&'static str; 4] {
    [s!("Dosya", "File"), s!("Düzen", "Edit"), s!("Görünüm", "View"), s!("Araçlar", "Tools")]
}

/// Paneli açıp kapatan düğme ile menü adlarının toplam genişliği.
pub fn width() -> u16 {
    3 + titles().iter().map(|t| t.width() as u16 + 2).sum::<u16>()
}

/// Ev klasörünü `~` ile kısaltır.
pub fn short(p: &Path) -> String {
    if let Some(l) = crate::remote::label(p) {
        return l;
    }
    match p.strip_prefix(config::home()) {
        Ok(r) if r.as_os_str().is_empty() => "~".into(),
        Ok(r) => format!("~/{}", r.display()),
        Err(_) => p.display().to_string(),
    }
}

/// Klasörün gizli olmayan alt klasörleri.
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

/// Klasör seçicide gösterilen alt klasörler.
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

/// "Bu klasörü aç" satırı.
fn open_item(p: &Path) -> Item {
    Item::new(
        f!("✓ Bu klasörü aç: {}", "✓ Open this folder: {}", short(p)),
        "",
        Act::AddSpace(p.into()),
    )
}

impl App {
    /// Komutun menü satırı.
    fn entry(&self, c: C) -> Item {
        let (g, t) = c.parts();
        let t = if c == C::Terminal { g } else { t };
        Item::new(format!("  {t}"), self.keys.label(c), Act::Cmd(c))
    }

    /// Açık olduğunda ✓ gösteren menü satırı.
    fn check(&self, c: C, on: bool) -> Item {
        let mut i = self.entry(c);
        if on {
            i.label.replace_range(..2, "✓ ");
        }
        i
    }

    /// Üst menünün satırları.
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
                    e(C::Ssh),
                ];
                if self.spaces.len() > 1 {
                    v.push(e(C::NextWorkspace));
                }
                if !self.empty {
                    v.push(e(C::CloseWorkspace));
                }
                v.extend([sep(), e(C::OpenSession), e(C::BlankSession)]);
                if !self.empty {
                    v.push(e(C::SaveSession));
                }
                if self.session.is_some() {
                    v.push(e(C::RenameSession));
                }
                v.extend([
                    sep(),
                    e(C::Private),
                    e(C::Settings),
                    e(C::Manage),
                    e(C::CloseTab),
                    e(C::Quit),
                ]);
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
            3 => {
                // Bu satırlar başka konulardandır; grubunun adı da yazar.
                let full =
                    |c: C| Item::new(format!("  {}", c.text()), self.keys.label(c), Act::Cmd(c));
                let term = s!("Yeni terminal", "New terminal");
                let debug = if self.debugging() { C::DebugStop } else { C::Debug };
                vec![
                    e(C::Run),
                    e(C::RunPick),
                    e(debug),
                    sep(),
                    Item::new(format!("  {term}"), "", Act::Cmd(C::NewTerminal)),
                    full(C::SerialMonitor),
                    full(C::PythonEnv),
                    full(C::AsmArch),
                    full(C::Server),
                    sep(),
                    e(C::Docker),
                    e(C::Ports),
                    e(C::TextTools),
                    e(C::Notes),
                    e(C::AllNotes),
                    sep(),
                    e(C::CopyContext),
                    e(C::ShowGraph),
                    sep(),
                    e(C::Tools),
                ]
            }
            _ => {
                let wrap = self.current().and_then(|i| self.doc(i)).is_some_and(|d| d.d.wrap);
                let preview = self.tab().is_some_and(|t| t.peek() != super::PeekMode::Off);
                let p = |c, k| self.check(c, self.side() && self.panel == k);
                let full = self.vertical().then(|| self.check(C::FullMenu, self.full_menu()));
                let mut v = vec![
                    e(C::ToggleTheme),
                    e(C::Language),
                    sep(),
                    self.check(C::Sidebar, self.side()),
                    self.check(C::Minimap, self.minimap),
                    self.check(C::VimMode, self.vim_on()),
                    self.check(C::ToggleWrap, wrap),
                    self.check(C::Preview, preview),
                    e(C::OpenHex),
                    self.check(C::Split, self.panes.len() > 1),
                    self.check(C::Terminal, self.term_open),
                    sep(),
                    p(C::ShowFiles, Panel::Files),
                    p(C::ShowOutline, Panel::Outline),
                    p(C::ShowSearch, Panel::Search),
                    p(C::ShowGit, Panel::Git),
                    p(C::ShowGraph, Panel::Graph),
                    p(C::ShowChanges, Panel::Changes),
                    p(C::ShowProblems, Panel::Problems),
                    p(C::ShowDebug, Panel::Debug),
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
        if self.vertical() && !self.full_menu() { 0 } else { 3 }
    }

    /// Üst menüyü açar.
    pub fn open_menu(&mut self, i: usize) {
        let x = self.menu_at() + titles().iter().take(i).map(|t| t.width() as u16 + 2).sum::<u16>();
        let items = self.menu_items(i);
        self.menu((x, 1), items);
        if let Some(Overlay::Pick(p)) = &mut self.overlay {
            p.menu = Some(i);
        }
    }

    /// Tema listesini açar.
    pub fn theme_menu(&mut self) {
        let cur = self.theme.id;
        let all = theme::all();
        let items = all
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
        p.sel = all.iter().position(|t| t.id == cur).unwrap_or(0);
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Dil listesini açar.
    pub fn language_menu(&mut self) {
        let cur = self.state.lang.clone().unwrap_or_else(|| self.cfg.language.clone());
        let cur = if cur == "oto" { "auto".into() } else { cur };
        let items = crate::lang::ALL
            .iter()
            .copied()
            .chain([("auto", s!("Sistem dili", "System language"))])
            .map(|(k, n)| {
                Item::new(n, if k == cur { s!("şu anki", "current") } else { "" }, Act::Lang(k))
            })
            .collect();
        self.overlay = Some(Overlay::Pick(Picker::list(s!("Dil", "Language"), items)));
    }

    /// Temayı bütün görünümlere uygular.
    pub fn apply_theme(&mut self, id: &str) {
        let t = theme::by_name(id);
        if t == self.theme {
            return;
        }
        self.theme = t;
        self.high.send(crate::syntax::Req::Theme(t));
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

    /// Klasör seçiciyi açar; `start` ilk ekranda son klasörleri de gösterir.
    pub fn browse(&mut self, dir: &Path, start: bool) {
        let mut items = vec![open_item(dir)];
        if start {
            let open: Vec<&PathBuf> = self.spaces.iter().map(|s| &s.2).collect();
            let recent: Vec<Item> = self
                .state
                .recent
                .iter()
                .filter(|p| !open.contains(p) && (crate::remote::parse(p).is_some() || p.is_dir()))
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

    /// Kayıtlı oturumları listeler.
    pub fn session_menu(&mut self) {
        self.saved = Sessions::load().list();
        let new = Item::new(s!("+ Yeni oturum…", "+ New session…"), "", Act::AskNewSession);
        let blank = Item::new(
            s!("+ Boş oturum", "+ Empty session"),
            s!("adsız başlar, sonra kaydedilebilir", "starts unnamed, can be saved later"),
            Act::BlankSession(None),
        );
        let items = [new, blank]
            .into_iter()
            .chain(self.saved.iter().map(|(n, dirs, used)| {
                let mut d = format!("{dirs}  {}", crate::git::ago(&used.to_string()));
                if self.session.as_ref() == Some(n) {
                    d = f!("{d} · açık", "{d} · open"; d);
                }
                Item::new(n.clone(), d, Act::OpenSession(n.clone(), None))
            }))
            .collect();
        let mut p = Picker::list(s!("Oturum aç", "Open session"), items);
        p.kind = Kind::Sessions;
        // Enter, son kullanılan oturumu açar.
        p.sel = if self.saved.is_empty() { 0 } else { 2 };
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Kaydedilmemiş dosyaların adları.
    pub fn dirty_names(&self) -> Vec<String> {
        let hex = self.panes.iter().flat_map(|p| &p.tabs).filter_map(|t| match t {
            super::Tab::Hex(h) if h.f.dirty() > 0 => Some(name(&h.f.path)),
            _ => None,
        });
        self.docs.iter().filter(|d| d.d.is_dirty()).map(|d| d.d.name()).chain(hex).collect()
    }

    /// Kaydedilmemiş her şeyi kaydeder; biri kaydedilemezse `false`.
    pub fn save_dirty(&mut self) -> bool {
        let ids: Vec<u64> = self.docs.iter().filter(|d| d.d.is_dirty()).map(|d| d.d.id).collect();
        let hex = self.hex_tabs().filter(|h| h.f.dirty() > 0).all(|h| h.f.save(false).is_ok());
        if !hex {
            self.say(Level::Bad, s!("Hex dosyası kaydedilemedi", "Could not save the hex file"));
        }
        ids.into_iter().all(|i| self.save(i, false)) && hex
    }

    /// Çalışma alanını kapatır; kaydedilmemiş dosya varsa sorar.
    pub fn ask_close(&mut self) {
        if self.empty || self.view_ask_close() {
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

    /// Dosyayı sistemdeki varsayılan programda açar.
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
        match super::navigate::launch(p.as_os_str()) {
            Ok(()) => {}
            Err(_) => self.say(
                Level::Bad,
                s!("Varsayılan program başlatılamadı", "Could not start the default program"),
            ),
        }
    }
}
