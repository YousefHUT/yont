//! Dil sunucuları: tablo, sunucunun nerede bulunacağı, yont'un önbelleğine kurulması ve kaldırılması.
//!
//! Kurulum yalnızca kullanıcı onaylayınca yapılır; projeye ve sisteme bir şey yazılmaz. Paketlerin
//! sürümleri ve SHA-512 özetleri gömülü kilit dosyasındadır, tutmayanı `npm` kurmaz. Paketlerin
//! kurulum betikleri çalıştırılmaz.

use crate::run::Env;
use crate::{config, f, fetch, s};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Tablodaki bir sunucu. Alanların anlamı `servers.toml` başında yazar.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    /// Programın adı.
    pub name: String,
    /// Çalıştırılan komut.
    command: Vec<String>,
    /// Uzantılar ve protokoldeki dil adları.
    languages: BTreeMap<String, String>,
    /// Elle kurma komutu.
    pub hint: String,
    /// yont'un kuracağı sürüm; boşsa yont kuramaz.
    pub version: String,
    /// Kurulunca diskte tuttuğu yer, MB.
    pub size: u32,
    /// Nereden geldiği ve lisansı.
    pub source: String,
    /// Birden çok sunucuyu içeren paketin adı.
    package: String,
    /// Yalnızca yont'un kurduğu kopya kullanılır.
    own: bool,
    /// Başlangıçta gönderilen ayarlar.
    options: Option<toml::Value>,
    /// Sunucu sordukça verilen ayarlar.
    settings: Option<toml::Value>,
    /// Şemaları internetten alabilir.
    pub schemas: bool,
    /// Tamamlamayı açan karakterler; desteğini bildirmeyen sunucular için.
    triggers: String,
}

/// Sunucuya başlarken verilecekler.
#[derive(Debug, Default)]
pub struct Setup {
    /// Başlangıç ayarları.
    pub options: Value,
    /// Sordukça verilecek ayarlar.
    pub settings: Value,
    /// Tamamlama desteğini bildirmese de sorulur; bunlar tamamlamayı açan karakterlerdir.
    pub triggers: String,
    /// Ek ortam değişkenleri.
    pub env: Vec<(String, std::ffi::OsString)>,
    /// Godot'ta bağlanılacak düzenleyici; verilirse standart akış kullanılmaz.
    pub link: Option<crate::godot::Link>,
    /// Görünen ad; boşsa programın adıdır.
    pub name: String,
    /// `cmd` yerine çalıştırılacak tam komut.
    pub command: Option<Vec<std::ffi::OsString>>,
    /// Sunucu çalıştıkça tutulan çalışma klasörü kilidi.
    pub lock: Option<std::fs::File>,
}

/// Bir dosya için bulunan sunucu.
#[derive(Debug, Clone)]
pub struct Found {
    /// Protokoldeki dil adı.
    pub lang: String,
    /// Çalıştırılacak komut.
    pub cmd: Vec<String>,
    /// Bulunduğu yer.
    pub place: Place,
    /// Tablodaki kaydı; ayardan gelen bilinmeyen sunucuda yoktur.
    pub server: Option<&'static Server>,
}

/// Tablo dosyası.
#[derive(Deserialize)]
struct Table {
    /// Sunucular.
    server: Vec<Server>,
}

/// npm ile kurulan sunucuların kilit dosyaları.
const LOCKS: &[(&str, &str)] = &[
    ("bash-language-server", include_str!("servers/bash-language-server.json")),
    ("pyright", include_str!("servers/pyright.json")),
    ("typescript", include_str!("servers/typescript.json")),
    ("vscode-langservers-extracted", include_str!("servers/vscode-langservers-extracted.json")),
    ("yaml-language-server", include_str!("servers/yaml-language-server.json")),
];

/// Sunucunun bulunduğu yer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Kullanıcının ayarı ya da dil paketi.
    Config,
    /// Projenin kendi kopyası.
    Project,
    /// Sistemde kurulu.
    System,
    /// yont'un önbelleği.
    Yont,
}

/// Bütün sunucular.
pub fn all() -> &'static [Server] {
    /// Bir kez okunmuş tablo.
    static T: OnceLock<Vec<Server>> = OnceLock::new();
    T.get_or_init(|| {
        toml::from_str::<Table>(include_str!("servers.toml")).expect("servers.toml").server
    })
}

/// Uzantının sunucuları, öncelik sırasıyla.
pub fn for_ext(ext: &str) -> impl Iterator<Item = &'static Server> {
    all().iter().filter(move |s| s.languages.contains_key(ext))
}

/// Adı verilen sunucu.
pub fn by_name(name: &str) -> Option<&'static Server> {
    all().iter().find(|s| s.name == name)
}

/// Klasördeki program; Windows'ta uzantısıyla.
fn in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".cmd", ".exe", ".bat"] } else { &[""] };
    exts.iter().map(|e| dir.join(format!("{name}{e}"))).find(|p| p.is_file())
}

/// Dosyanın sunucusu. Sıra: kullanıcının ayarı, projenin kendi kopyası, sistem, yont'un önbelleği.
pub fn find(
    ext: &str,
    file: &Path,
    root: &Path,
    user: &BTreeMap<String, Vec<String>>,
) -> Option<Found> {
    let lang = |s: Option<&'static Server>| {
        s.and_then(|s| s.languages.get(ext)).map_or(ext, String::as_str).to_string()
    };
    if let Some(c) = user.get(ext) {
        // Boş liste sunucuyu kapatır.
        let first = c.first()?;
        let there = match first.contains(['/', '\\']) {
            true => Path::new(first).is_file(),
            false => Env::system().which(first).is_some(),
        };
        // Aynı program tablodaysa ayarları ona da gönderilir.
        let name = Path::new(first).file_stem().map(|n| n.to_string_lossy().into_owned());
        let server = for_ext(ext).find(|s| s.command.first() == name.as_ref());
        let lang = lang(for_ext(ext).next());
        return there.then(|| Found { lang, cmd: c.clone(), place: Place::Config, server });
    }
    for_ext(ext).find_map(|s| {
        let name = s.command.first()?;
        if s.name == "godot" {
            // Projenin istediği sürüm aranır; proje dışındaki betiğin sunucusu olmaz.
            let exe = crate::godot::exe(&crate::godot::project(file, root)?)?;
            let cmd = vec![exe.to_string_lossy().into_owned()];
            return Some(Found { lang: lang(Some(s)), cmd, place: Place::System, server: Some(s) });
        }
        let near = file.ancestors().skip(1).take_while(|d| d.starts_with(root)).find_map(|d| {
            ["node_modules/.bin", "vendor/bin"].iter().find_map(|b| in_dir(&d.join(b), name))
        });
        let (path, place) = near
            .map(|p| (p, Place::Project))
            .or_else(|| Env::system().which(name).map(|p| (p, Place::System)))
            .filter(|_| !s.own)
            .or_else(|| s.installed().map(|p| (p, Place::Yont)))?;
        let mut cmd = Vec::new();
        // Phar dosyasını PHP çalıştırır.
        if path.extension().is_some_and(|e| e == "phar") {
            cmd.push(Env::system().which("php")?.to_string_lossy().into_owned());
        }
        if s.name == "jdtls" {
            cmd.push(crate::java::server_jdk()?.java().to_string_lossy().into_owned());
        }
        if place == Place::Yont && s.name == "ruby-lsp" {
            cmd.push(crate::ruby::exe()?.to_string_lossy().into_owned());
        }
        cmd.push(path.to_string_lossy().into_owned());
        cmd.extend(s.command[1..].iter().cloned());
        Some(Found { lang: lang(Some(s)), cmd, place, server: Some(s) })
    })
}

/// Klasörün kapladığı yer, bayt.
pub fn disk_size(dir: &Path) -> u64 {
    let walk = ignore::WalkBuilder::new(dir).standard_filters(false).build();
    walk.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// yont'un indirdiği araçların klasörleri: sunucular ve hata ayıklayıcılar.
pub fn downloads() -> Vec<PathBuf> {
    let list =
        |d: &str| std::fs::read_dir(config::cache_dir().join(d)).into_iter().flatten().flatten();
    let mut v: Vec<PathBuf> =
        list("tools").chain(list("debugpy")).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

/// İndirilmiş bir aracı siler. Yalnızca önbellekteki araç klasörleri silinebilir.
pub fn remove(dir: &Path) -> std::io::Result<()> {
    if !downloads().iter().any(|d| d == dir) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    std::fs::remove_dir_all(dir)
}

impl Server {
    /// yont bu sunucuyu kurabilir.
    pub fn can_install(&self) -> bool {
        !self.version.is_empty()
            && (LOCKS.iter().any(|l| l.0 == self.package()) || self.download().is_some())
    }

    /// Tek dosya olarak indirilen sunucunun paketi; npm'den kurulanlarda yoktur.
    fn download(&self) -> Option<fetch::Package> {
        match self.name.as_str() {
            "zls" => fetch::zls(),
            "phpactor" => Some(fetch::PHPACTOR),
            "ruby-lsp" => Some(fetch::RUBY_LSP),
            "jdtls" => Some(fetch::JDTLS),
            _ => None,
        }
    }

    /// Sunucunun bu bilgisayardaki dille neden çalışmayacağı; sorun yoksa `None`.
    pub fn unfit(&self) -> Option<String> {
        if self.name == "jdtls" {
            return crate::java::unfit();
        }
        if self.name == "ruby-lsp" {
            let Some(ruby) = crate::ruby::exe() else {
                return Some(s!("önce Ruby kurulmalı", "install Ruby first").into());
            };
            let i = crate::ruby::info(&ruby)?;
            let mut n = i.version.split('.').map(|n| n.parse::<u32>().unwrap_or(0));
            if (n.next()?, n.next()?) < (3, 3) {
                let (want, have) = ("3.3", i.version);
                return Some(
                    f!("Ruby {want} ister, sendeki {have}", "needs Ruby {want}, you have {have}"; want, have),
                );
            }
            let text = s!(
                "bundler eksik; sistemin paketlerinden kurulur (ör. ruby-bundler)",
                "bundler is missing; get it from your system's packages (e.g. ruby-bundler)"
            );
            return (!i.bundler).then(|| text.into());
        }
        if self.name != "zls" {
            return None;
        }
        // Zig sunucusu yalnızca aynı ara sürümdeki derleyiciyle çalışır.
        let short = |v: &str| v.trim().splitn(3, '.').take(2).collect::<Vec<_>>().join(".");
        let want = short(&self.version);
        let Some(zig) = Env::system().which("zig") else {
            return Some(s!("önce Zig kurulmalı", "install Zig first").into());
        };
        let o = Command::new(zig).arg("version").stdin(Stdio::null()).output().ok()?;
        let have = short(&String::from_utf8_lossy(&o.stdout));
        (have != want).then(|| {
            f!("Zig {want} ister, sendeki {have}", "needs Zig {want}, you have {have}"; want, have)
        })
    }

    /// Kurulan paketin adı.
    fn package(&self) -> &str {
        if self.package.is_empty() { &self.name } else { &self.package }
    }

    /// Kurulurken C kodu derlenir; kullanıcıya önceden yazılır.
    pub fn compiles(&self) -> bool {
        self.download().is_some_and(|p| p.compiles())
    }

    /// Sunucunun başlangıç ayarları ve sorunca verilecekler. `online` değilse şema indirmesi
    /// engellenir. `place` programın bulunduğu yer, `root` projenin klasörüdür.
    pub fn setup(&self, online: bool, place: Place, root: &Path) -> Setup {
        let read = |v: &Option<toml::Value>| {
            v.as_ref().and_then(|v| serde_json::to_value(v).ok()).unwrap_or_else(|| json!({}))
        };
        let (mut options, mut settings) = (read(&self.options), read(&self.settings));
        if self.schemas && !online {
            // JSON sunucusu http adreslerini bu durumda editöre sorar; ona boş şema verilir.
            options["handledSchemaProtocols"] = json!(["file"]);
            // YAML sunucusunda kapatma ayarı yalnızca listeyi kapsar; dosyada yazan adres için
            // çalışmayan bir vekil verilir.
            settings["yaml"] =
                json!({"schemaStore": {"enable": false}, "kubernetesCRDStore": {"enable": false}});
            settings["http"] = json!({"proxy": "http://127.0.0.1:9", "proxyStrictSSL": true});
        }
        let env = match self.name.as_str() {
            "phpactor" => php_env(),
            "ruby-lsp" => ruby_env(place, root),
            _ => Vec::new(),
        };
        let mut setup =
            Setup { options, settings, triggers: self.triggers.clone(), env, ..Default::default() };
        // Bu sunucuları kendi dilleri çalıştırır; iletilerde o programın adı yazmasın.
        if matches!(self.name.as_str(), "jdtls" | "phpactor" | "ruby-lsp") {
            setup.name = self.name.clone();
        }
        if self.name == "jdtls" && place == Place::Yont {
            let (data, lock) = crate::java::workspace(root);
            (setup.options, setup.settings) = crate::java::server_settings(root);
            setup.command =
                crate::java::server_command(&fetch::JDTLS.dir().join(fetch::JDTLS.main()), &data);
            setup.lock = lock;
        }
        setup
    }

    /// Önbellekteki klasörü.
    pub fn dir(&self) -> PathBuf {
        if let Some(p) = self.download() {
            return p.dir();
        }
        config::cache_dir().join("tools").join(format!("{}-{}", self.package(), self.version))
    }

    /// yont'un kurduğu kopyanın programı.
    pub fn installed(&self) -> Option<PathBuf> {
        if !self.can_install() {
            return None;
        }
        if let Some(p) = self.download() {
            // Başka bir Ruby sürümü için derlenmiş kopya kurulu sayılmaz.
            return p.installed().filter(|_| self.name != "ruby-lsp" || ruby_paths().is_some());
        }
        in_dir(&self.dir().join("node_modules/.bin"), self.command.first()?)
    }

    /// Sunucuyu `dir` klasörüne kurar. Yarım kalırsa geride bir şey bırakmaz.
    pub fn install(&self, dir: &Path, env: &Env) -> Result<(), String> {
        if let Some(p) = self.download() {
            return p.install(dir, env);
        }
        let lock = LOCKS.iter().find(|l| l.0 == self.package()).ok_or("npm")?.1;
        let npm = env.which("npm").ok_or(s!(
            "npm bulunamadı; önce Node.js kurulmalı",
            "npm was not found; install Node.js first"
        ))?;
        let io = |e: std::io::Error| crate::document::io_text(&e);
        let tmp = dir.with_extension(format!("part{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let r = self.fill(&tmp, lock, &npm).and_then(|()| {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::rename(&tmp, dir).map_err(io)
        });
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Kilit dosyasındaki paketleri `to` klasörüne kurar.
    fn fill(&self, to: &Path, lock: &str, npm: &Path) -> Result<(), String> {
        let io = |e: std::io::Error| crate::document::io_text(&e);
        std::fs::create_dir_all(to).map_err(io)?;
        // Kurulacaklar kilit dosyasının kökünde yazar; ikisi tutmazsa npm durur.
        let root = serde_json::from_str::<Value>(lock).unwrap_or_default()["packages"][""].take();
        let package = json!({
            "name": root["name"], "private": true, "dependencies": root["dependencies"]
        });
        std::fs::write(to.join("package.json"), package.to_string()).map_err(io)?;
        std::fs::write(to.join("package-lock.json"), lock).map_err(io)?;
        let cache = to.join(".npm");
        let mut c = Command::new(npm);
        c.args(["ci", "--ignore-scripts", "--omit=dev", "--no-audit", "--no-fund"]);
        // Kullanıcının npm önbelleğine ve projenin ayarlarına dokunulmaz.
        c.args(["--loglevel=error", "--no-update-notifier", "--cache"]).arg(&cache);
        let o = c.current_dir(to).stdin(Stdio::null()).output().map_err(io)?;
        let _ = std::fs::remove_dir_all(&cache);
        if !o.status.success() {
            return Err(reason(&String::from_utf8_lossy(&o.stderr)));
        }
        let name = self.command.first().map_or("", String::as_str);
        in_dir(&to.join("node_modules/.bin"), name).map(|_| ()).ok_or_else(|| name.to_string())
    }
}

/// Phpactor'ın istediği `iconv` eklentisi kapalıysa yalnızca onun süreçlerinde açan ortam değişkeni.
fn php_env() -> Vec<(String, std::ffi::OsString)> {
    let Some(php) = Env::system().which("php") else { return Vec::new() };
    let test = "exit(extension_loaded('iconv') ? 0 : 1);";
    let mut c = Command::new(php);
    c.args(["-r", test]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if c.status().is_ok_and(|s| s.success()) {
        return Vec::new();
    }
    let dir = config::cache_dir().join("php");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("iconv.ini"), "extension=iconv\n");
    // Baştaki boş yol PHP'nin kendi ayar klasörünü korur.
    let mut paths = std::ffi::OsString::from(if cfg!(windows) { ";" } else { ":" });
    paths.push(&dir);
    vec![("PHP_INI_SCAN_DIR".into(), paths)]
}

/// yont'un kurduğu Ruby sunucusunun kitaplık yolları.
fn ruby_paths() -> Option<std::ffi::OsString> {
    let gems =
        ["ruby-lsp-0.26.11", "language_server-protocol-3.17.0.6", "prism-1.9.0", "rbs-4.4.1"];
    crate::ruby::paths(&crate::ruby::exe()?, &fetch::RUBY_LSP.dir(), &gems)
}

/// Ruby sunucusunun ortamı. `BUNDLE_GEMFILE` verilmezse sunucu projeye `.ruby-lsp` klasörü açar ve
/// paket indirir. Kilitli `Gemfile` yalnızca okunur: projenin paketleri de böyle tamamlanır.
fn ruby_env(place: Place, root: &Path) -> Vec<(String, std::ffi::OsString)> {
    let own = root.join("Gemfile");
    let gemfile = if own.is_file() && root.join("Gemfile.lock").is_file() {
        own
    } else {
        let dir = config::cache_dir().join("ruby");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("Gemfile"), "");
        dir.join("Gemfile")
    };
    let mut env = vec![("BUNDLE_GEMFILE".to_string(), gemfile.into_os_string())];
    if place == Place::Yont {
        env.extend(ruby_paths().map(|p| ("RUBYLIB".to_string(), p)));
    }
    env
}

/// `npm`'in hata çıktısından kullanıcıya gösterilecek satır.
fn reason(text: &str) -> String {
    if text.contains("EINTEGRITY") {
        return s!(
            "inen paket beklenen paket değil, kurulmadı",
            "the downloaded package is not the expected one and was not installed"
        )
        .into();
    }
    if ["ENOTFOUND", "EAI_AGAIN", "ECONNREFUSED", "ETIMEDOUT"].iter().any(|c| text.contains(c)) {
        return s!("internete bağlanılamadı", "could not connect to the internet").into();
    }
    if text.contains("ENOSPC") {
        return s!("diskte yer kalmadı", "the disk is full").into();
    }
    // `npm error code X` ve günlük dosyasının yolu bir şey anlatmaz.
    let useful =
        |l: &&str| !l.contains(" code ") && !l.contains("complete log") && !l.contains("errno");
    let mut line =
        text.lines().map(|l| l.trim_start_matches("npm error").trim()).filter(|l| !l.is_empty());
    line.rfind(useful).unwrap_or("npm").chars().take(200).collect()
}

#[cfg(test)]
#[path = "servers/tests.rs"]
mod tests;
