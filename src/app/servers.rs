//! Dil sunucusu menüsü: kurma, kaldırma, yeniden başlatma ve boşta kalanı kapatma.

use super::overlay::{Item, Kind as List, Overlay, Picker};
use super::{Act, App, Level};
use crate::godot::{self, Link};
use crate::run::Env;
use crate::servers::{self, Place};
use crate::{f, s};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Açık dosyası kalmayan sunucunun kapanmadan önce beklediği süre.
const IDLE: Duration = Duration::from_secs(180);

/// Java sunucusunun belleğini geri vermeden önce boş kaldığı süre.
const TRIM: Duration = Duration::from_secs(60);
/// yont'un açtığı Godot çalışırken kullanıcının düzenleyicisine bakma aralığı.
const GODOT_CHECK: Duration = Duration::from_secs(5);
/// Açık düzenleyicinin tanışma isteğini yanıtlaması için beklenen süre.
const GODOT_REPLY: Duration = Duration::from_secs(10);

/// Baytı okunur yazar.
pub(super) fn size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        return format!("{:.1} GB", bytes as f64 / 1e9);
    }
    format!("{:.0} MB", (bytes as f64 / 1e6).max(1.0))
}

impl App {
    /// Açık dosyanın dilinin sunucusu için seçenekler.
    pub fn server_menu(&mut self) {
        let Some(p) = self.current_path() else { return };
        let ext = crate::document::ext_of(&p);
        let found = servers::find(&ext, &p, &self.root, &self.cfg.servers);
        // Bulunan, yoksa yont'un kurabileceği, o da yoksa bilinen ilk sunucu.
        let server = found.as_ref().and_then(|f| f.server);
        let server = server
            .or_else(|| servers::for_ext(&ext).find(|s| s.can_install()))
            .or_else(|| servers::for_ext(&ext).next());
        let Some(server) = server else {
            return self.say(
                Level::Info,
                s!(
                    "Bu dil için bilinen bir sunucu yok; ayar dosyasından eklenebilir",
                    "No server is known for this language; you can add one in the settings file"
                ),
            );
        };
        let name = &server.name;
        let mut items = Vec::new();
        if let Some(found) = &found {
            let at = match found.place {
                Place::Config => s!("ayar dosyası", "settings file"),
                Place::Project => s!("projenin kendi kopyası", "the project's own copy"),
                Place::System => s!("sistemde kurulu", "installed on the system"),
                Place::Yont => s!("yont'un önbelleği", "Yont's cache"),
            };
            let on = self.client().is_some();
            let state = if on { s!("çalışıyor", "running") } else { s!("hazır", "ready") };
            let link = self.client().and_then(|c| c.link);
            let at = match link {
                Some(l) if l.shared => s!("açık düzenleyicin", "your open editor"),
                Some(_) => s!("penceresiz düzenleyici", "editor without a window"),
                None => at,
            };
            let project = godot::project(&p, &self.root).filter(|_| server.name == "godot");
            if !on && project.is_some_and(|d| self.godot_link(&d).is_none()) {
                items.push(Item::new(
                    s!("Penceresiz Godot'u başlat", "Start Godot without a window"),
                    s!(
                        "proje içe aktarılır, .godot klasörü yazılır",
                        "imports the project and writes a .godot folder"
                    ),
                    Act::GodotStart,
                ));
            } else {
                items.push(Item::new(format!("✓ {name}: {state}"), at, Act::None));
                items.push(Item::new(s!("Yeniden başlat", "Restart"), "", Act::ServerRestart));
            }
            if on {
                items.push(Item::new(
                    s!("Tamamlamayı kapat", "Stop completion"),
                    s!("belleği boşaltır", "frees its memory"),
                    Act::ServerStop,
                ));
            }
        } else if server.name == "godot" && godot::project(&p, &self.root).is_none() {
            let l =
                s!("Bu dosya bir Godot projesinde değil", "This file is not in a Godot project");
            let why = s!("project.godot bulunamadı", "project.godot was not found");
            items.push(Item::new(l, why, Act::None));
        } else if let Some(why) = server.unfit() {
            items.push(Item::new(
                f!("{name} kurulamaz", "{name} cannot be installed"; name),
                why,
                Act::None,
            ));
        } else if server.can_install() {
            items.push(Item::new(
                f!("Tamamlamayı kur: {name}", "Install completion: {name}"; name),
                format!("{} · {} MB · {}", server.version, server.size, server.source),
                Act::ServerAsk(name.clone()),
            ));
        } else if let Some(cmd) = crate::tools::install(name) {
            items.push(Item::new(
                f!("Kurma komutunu kopyala: {name}", "Copy the install command: {name}"; name),
                cmd.clone(),
                Act::CopyText(cmd),
            ));
        } else {
            let l = f!("{name} kurulu değil", "{name} is not installed"; name);
            let how =
                s!("sistemin paketlerinden kurulur", "install it from your system's packages");
            items.push(Item::new(l, how, Act::None));
        }
        if server.schemas {
            let on = self.state.schemas;
            let l = match on {
                true => s!("Şemaları internetten alma", "Stop getting schemas from the internet"),
                false => s!("Şemaları internetten al", "Get schemas from the internet"),
            };
            let why = s!(
                "docker-compose gibi dosyalarda alan adları · schemastore.org",
                "field names in files such as docker-compose · schemastore.org"
            );
            items.push(Item::new(l, why, Act::Schemas(!on)));
        }
        if server.installed().is_some() {
            let dir = server.dir();
            let l = f!("Kaldır: {name}", "Remove: {name}"; name);
            items.push(Item::new(l, size(servers::disk_size(&dir)), Act::ToolAsk(dir)));
        }
        if !servers::downloads().is_empty() {
            let l = s!("İndirilen bütün araçlar…", "All downloaded tools…");
            items.push(Item::new(l, "", Act::Cmd(crate::keymap::Command::Tools)));
        }
        self.server_list(s!("Tamamlama", "Completion"), items);
    }

    /// Seçim listesini açar.
    fn server_list(&mut self, title: &str, items: Vec<Item>) {
        let mut p = Picker::list(title, items);
        p.kind = List::List;
        self.overlay = Some(Overlay::Pick(p));
    }

    /// yont'un indirdiği araçlar ve kapladıkları yer; seçilen sorularak silinir.
    pub fn tools_menu(&mut self) {
        let all = servers::downloads();
        if all.is_empty() {
            let m = s!("yont hiç araç indirmedi", "Yont has not downloaded any tools");
            return self.say(Level::Info, m);
        }
        let mut total = 0;
        let items: Vec<Item> = all
            .into_iter()
            .map(|d| {
                let n = servers::disk_size(&d);
                total += n;
                Item::new(tool_name(&d), size(n), Act::ToolAsk(d))
            })
            .collect();
        let all = size(total);
        self.server_list(&f!("İndirilen araçlar · {all}", "Downloaded tools · {all}"; all), items);
    }

    /// Aracı silmeyi sorar.
    pub fn tool_ask(&mut self, dir: PathBuf) {
        let name = tool_name(&dir);
        self.confirm(
            f!(
                "{name} kaldırılsın mı? Gerekince yeniden indirilebilir.",
                "Remove {name}? It can be downloaded again when needed.";
                name
            ),
            vec![
                (s!("Kaldır", "Remove"), Act::ToolRemove(dir)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Aracı siler; ondan çalışan sunucular önce kapanır.
    pub fn tool_remove(&mut self, dir: &Path) {
        if self.debugging() {
            let m = s!("Önce hata ayıklamayı durdur", "Stop debugging first");
            return self.say(Level::Info, m);
        }
        // Bazı sunucuları `ruby` ya da `java` çalıştırır; aracın yolu argümanlardadır.
        self.lsp.retain(|_, c| !c.cmd.iter().any(|p| Path::new(p).starts_with(dir)));
        let name = tool_name(dir);
        match servers::remove(dir) {
            Ok(()) => self.say(Level::Good, f!("{name} kaldırıldı", "{name} was removed"; name)),
            Err(e) => self.say(Level::Bad, crate::document::io_text(&e)),
        }
    }

    /// Kurmadan önce ne ineceğini, nereden geldiğini ve nereye konacağını yazıp sorar.
    pub fn server_ask(&mut self, name: String) {
        let Some(server) = servers::by_name(&name) else { return };
        let (version, source, mb) = (&server.version, &server.source, server.size);
        let mut text = f!(
                "{name} {version} indirilsin mi?\n{source} · diskte {mb} MB\nyont'un önbelleğine kurulur; projen ve sistemin değişmez.",
                "Download {name} {version}?\n{source} · {mb} MB on disk\nIt goes into Yont's cache; your project and system stay as they are.";
                name, version, source, mb
        );
        if server.compiles() {
            text += "\n";
            text += s!(
                "Kurulurken paketin C kodu derlenir; bunun için paketin kendi betiği çalışır.",
                "Installing it compiles C code, which runs the package's own build script."
            );
        }
        self.confirm(
            text,
            vec![
                (s!("İndir", "Download"), Act::ServerInstall(name.clone())),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Sunucuyu arka planda kurar, sonra açık dosyalarda başlatır.
    pub fn server_install(&mut self, name: String) {
        let Some(server) = servers::by_name(&name).filter(|s| s.can_install()) else { return };
        if self.installing.contains(&name) {
            return;
        }
        self.installing.push(name.clone());
        self.say(Level::Info, f!("{name} indiriliyor…", "Downloading {name}…"; name));
        let dir = server.dir();
        self.job(
            move || server.install(&dir, &Env::system()),
            move |a, r| {
                a.installing.retain(|n| *n != name);
                match r {
                    Ok(()) => {
                        a.say(Level::Good, f!("{name} kuruldu", "{name} is installed"; name));
                        a.server_restart();
                    }
                    Err(e) => a.say(Level::Bad, f!("{name}: {e}", "{name}: {e}"; name, e)),
                }
            },
        );
    }

    /// Şemaların internetten alınmasını açar ya da kapatır; ilgili sunucular yeniden başlar.
    pub fn schemas_set(&mut self, on: bool) {
        self.state.update(|s| s.schemas = on);
        let file = |c: &crate::lsp::Client| ["json", "yaml"].iter().any(|n| c.name.contains(n));
        self.lsp.retain(|_, c| !file(c));
        self.server_restart();
        self.say(
            Level::Good,
            match on {
                true => s!("Şemalar internetten alınacak", "Schemas will come from the internet"),
                false => s!("Şemalar internetten alınmayacak", "Schemas will not be downloaded"),
            },
        );
    }

    /// Açık dosyanın sunucusunu kapatıp yeniden başlatır; önceki başarısız denemeler unutulur.
    pub fn server_restart(&mut self) {
        if let Some((key, ..)) = self.current_path().and_then(|p| self.lsp_key(&p)) {
            self.lsp.remove(&key);
            self.lsp_fails.remove(&key);
        }
        self.godot_other = false;
        self.lsp_error = None;
        self.lsp_reopen();
    }

    /// Açık dosyanın sunucusunu kapatır; yeniden başlatılana kadar açılmaz.
    pub fn server_stop(&mut self) {
        let Some((key, ..)) = self.current_path().and_then(|p| self.lsp_key(&p)) else { return };
        if self.lsp.remove(&key).is_some() {
            self.lsp_fails.insert(key, 3);
            self.lsp_busy = None;
            self.say(Level::Good, s!("Tamamlama kapatıldı", "Completion was stopped"));
        }
    }

    // ---- Godot ----

    /// Projenin dil sunucusu için kullanılacak düzenleyici. Açık olan varsa o; yoksa penceresiz
    /// açılır. Godot'ta hiç açılmamış proje, içine klasör yazılacağı için önce izin ister.
    pub fn godot_link(&self, dir: &Path) -> Option<Link> {
        if !self.godot_other && godot::listening(godot::LSP_PORT) {
            return Some(Link::open());
        }
        let allowed = godot::imported(dir) || self.godot_import.as_deref() == Some(dir);
        allowed.then(Link::own)?
    }

    /// Açık dosyanın projesini içe aktarmaya izin verir ve Godot'u başlatır.
    pub fn godot_start(&mut self) {
        let dir = self.current_path().and_then(|p| godot::project(&p, &self.root));
        self.godot_import = dir;
        self.server_restart();
    }

    /// Kullanıcı düzenleyiciyi sonradan açtıysa ona geçilir: aynı projede iki düzenleyici kalmaz.
    fn godot_tick(&mut self) {
        let late = |c: &crate::lsp::Client| {
            !c.ready && c.link.is_some_and(|l| l.shared) && c.since.elapsed() > GODOT_REPLY
        };
        if self.lsp.values().any(late) {
            // Kapıyı dinleyen program Godot gibi yanıt vermiyor.
            self.godot_other = true;
            self.lsp.retain(|_, c| !late(c));
            self.lsp_reopen();
        }
        if self.godot_at.is_some_and(|t| t.elapsed() < GODOT_CHECK) || !self.godot_running() {
            return;
        }
        self.godot_at = Some(Instant::now());
        let open = godot::listening(godot::LSP_PORT);
        self.godot_other &= open;
        if open && !self.godot_other && !self.debugging() {
            self.lsp.retain(|_, c| c.link.is_none_or(|l| l.shared));
            self.lsp_reopen();
        }
    }

    /// yont'un açtığı bir Godot var.
    fn godot_running(&self) -> bool {
        self.lsp.values().any(|c| c.link.is_some_and(|l| !l.shared))
    }

    // ---- boşta kalan sunucular ----

    /// Dokunulmadan geçince sunucuların kapanacağı süre; kapanacak sunucu yoksa `None`. Kullanıcının
    /// Godot'u bellek kazandırmaz; hata ayıklama ve bekleyen indirme de sürer.
    fn sleep_after(&self) -> Option<Duration> {
        let own = |c: &crate::lsp::Client| c.link.is_none_or(|l| !l.shared);
        let some = self.cfg.server_sleep > 0 && self.lsp.values().any(own);
        let busy = self.debugging() || !self.installing.is_empty() || self.hot.is_some();
        (some && !busy).then(|| Duration::from_secs(self.cfg.server_sleep * 60))
    }

    /// Boş kalan Java sunucusunun belleğini geri verdirir; uzun süre dokunulmadıysa bütün sunucuları
    /// kapatır. Hatalar ekranda kalır.
    fn server_rest(&mut self) {
        for c in self.lsp.values_mut().filter(|c| c.loaded && !c.trimmed) {
            if c.touched.elapsed() >= TRIM
                && let Some(pid) = c.trim()
            {
                std::thread::spawn(move || crate::java::trim(pid));
            }
        }
        if self.sleep_after().is_some_and(|d| self.used.elapsed() >= d) {
            self.lsp.retain(|_, c| c.link.is_some_and(|l| l.shared));
            self.lsp_busy = None;
            self.asleep = true;
        }
    }

    /// Kullanıcı döndü: kapatılan sunucular açık dosyalar için yeniden başlar.
    pub fn server_wake(&mut self) {
        self.used = Instant::now();
        if std::mem::take(&mut self.asleep) {
            self.lsp_reopen();
        }
    }

    /// Boştaki sunucunun kapatılacağı ya da Godot'a yeniden bakılacağı an.
    pub fn server_deadline(&self) -> Option<Instant> {
        // Hata ayıklama aynı Godot'u kullanıyor olabilir; bitene kadar kapatılmaz.
        let free = |c: &&crate::lsp::Client| !(self.debugging() && c.link.is_some());
        let idle = self.lsp.values().filter(free).filter_map(|c| c.idle()).min().map(|t| t + IDLE);
        let next = self.godot_at.map_or_else(Instant::now, |t| t + GODOT_CHECK);
        let wait = |c: &crate::lsp::Client| {
            (!c.ready && c.link.is_some_and(|l| l.shared)).then(|| c.since + GODOT_REPLY)
        };
        let late = self.lsp.values().filter_map(wait).min();
        let trim = self.lsp.values().filter(|c| c.loaded && !c.trimmed);
        let trim = trim.map(|c| c.touched + TRIM).min();
        let sleep = self.sleep_after().map(|d| self.used + d);
        let idle = idle.into_iter().chain(trim).chain(sleep);
        idle.chain(self.godot_running().then_some(next)).chain(late).min()
    }

    /// Süresi dolan boş sunucuları kapatır; dosyası yeniden açılınca kendiliğinden başlarlar.
    pub fn server_tick(&mut self) {
        self.godot_tick();
        self.server_rest();
        // Hata ayıklama aynı Godot'u kullanıyor olabilir.
        let debugging = self.debugging();
        let done = |c: &crate::lsp::Client| {
            c.idle().is_some_and(|t| t.elapsed() >= IDLE) && !(debugging && c.link.is_some())
        };
        if self.lsp.values().any(done) {
            self.lsp.retain(|_, c| !done(c));
            self.lsp_busy = None;
        }
    }
}

/// Araç klasörünün görünen adı: `debugpy/3.12` gibi klasörlerde üstü de yazılır.
fn tool_name(dir: &Path) -> String {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match dir.parent().map(name).as_deref() {
        Some("debugpy") => format!("debugpy (Python {})", name(dir)),
        _ => name(dir),
    }
}
