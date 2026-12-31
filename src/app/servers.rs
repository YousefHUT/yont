//! Dil sunucusu menüsü: kurma, kaldırma, yeniden başlatma ve boşta kalanı kapatma.

use super::overlay::{Item, Kind as List, Overlay, Picker};
use super::{Act, App, Level};
use crate::run::Env;
use crate::servers::{self, Place};
use crate::{f, s};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Açık dosyası kalmayan sunucunun kapanmadan önce beklediği süre.
const IDLE: Duration = Duration::from_secs(180);

/// Baytı okunur yazar.
fn size(bytes: u64) -> String {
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
            items.push(Item::new(format!("✓ {name}: {state}"), at, Act::None));
            items.push(Item::new(s!("Yeniden başlat", "Restart"), "", Act::ServerRestart));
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
        } else if server.hint.is_empty() {
            let l = f!("{name} kurulu değil", "{name} is not installed"; name);
            let how =
                s!("sistemin paketlerinden kurulur", "install it from your system's packages");
            items.push(Item::new(l, how, Act::None));
        } else {
            items.push(Item::new(
                f!("Kurma komutunu kopyala: {name}", "Copy the install command: {name}"; name),
                server.hint.clone(),
                Act::CopyText(server.hint.clone()),
            ));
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
        self.lsp.retain(|_, c| !c.cmd.first().is_some_and(|p| Path::new(p).starts_with(dir)));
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
        self.lsp_error = None;
        for id in self.docs.iter().map(|d| d.d.id).collect::<Vec<_>>() {
            self.lsp_open(id);
        }
    }

    // ---- boşta kalan sunucular ----

    /// Açık dosyası kalmayan sunucunun kapatılacağı an.
    pub fn server_deadline(&self) -> Option<Instant> {
        self.lsp.values().filter_map(|c| c.idle()).min().map(|t| t + IDLE)
    }

    /// Süresi dolan boş sunucuları kapatır; dosyası yeniden açılınca kendiliğinden başlarlar.
    pub fn server_tick(&mut self) {
        let done = |t: Instant| t.elapsed() >= IDLE;
        if self.lsp.values().any(|c| c.idle().is_some_and(done)) {
            self.lsp.retain(|_, c| !c.idle().is_some_and(done));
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
