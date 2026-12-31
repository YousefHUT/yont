//! Dil sunucuları: tablo, sunucunun nerede bulunacağı, yont'un önbelleğine kurulması ve kaldırılması.
//!
//! Kurulum yalnızca kullanıcı onaylayınca yapılır; projeye ve sisteme bir şey yazılmaz. Paketlerin
//! sürümleri ve SHA-512 özetleri gömülü kilit dosyasındadır, tutmayanı `npm` kurmaz. Paketlerin
//! kurulum betikleri çalıştırılmaz.

use crate::run::Env;
use crate::{config, s};
use serde::Deserialize;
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
}

/// Tablo dosyası.
#[derive(Deserialize)]
struct Table {
    /// Sunucular.
    server: Vec<Server>,
}

/// npm ile kurulan sunucuların kilit dosyaları.
const LOCKS: &[(&str, &str)] =
    &[("bash-language-server", include_str!("servers/bash-language-server.json"))];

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

/// Uzantının sunucusu.
pub fn for_ext(ext: &str) -> Option<&'static Server> {
    all().iter().find(|s| s.languages.contains_key(ext))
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

/// Dosyanın sunucusu: protokoldeki dil adı, komutu ve nerede bulunduğu. Sıra: kullanıcının ayarı,
/// projenin kendi kopyası, sistem, yont'un önbelleği.
pub fn find(
    ext: &str,
    file: &Path,
    root: &Path,
    user: &BTreeMap<String, Vec<String>>,
) -> Option<(String, Vec<String>, Place)> {
    let known = for_ext(ext);
    let lang = known.and_then(|s| s.languages.get(ext)).map_or(ext, String::as_str).to_string();
    if let Some(c) = user.get(ext) {
        // Boş liste sunucuyu kapatır.
        let first = c.first()?;
        let there = match first.contains(['/', '\\']) {
            true => Path::new(first).is_file(),
            false => Env::system().which(first).is_some(),
        };
        return there.then(|| (lang, c.clone(), Place::Config));
    }
    let s = known?;
    let name = s.command.first()?;
    let own = file.ancestors().skip(1).take_while(|d| d.starts_with(root)).find_map(|d| {
        ["node_modules/.bin", "vendor/bin"].iter().find_map(|b| in_dir(&d.join(b), name))
    });
    let (path, place) = own
        .map(|p| (p, Place::Project))
        .or_else(|| Env::system().which(name).map(|p| (p, Place::System)))
        .or_else(|| s.installed().map(|p| (p, Place::Yont)))?;
    let mut cmd = vec![path.to_string_lossy().into_owned()];
    cmd.extend(s.command[1..].iter().cloned());
    Some((lang, cmd, place))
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
        !self.version.is_empty() && LOCKS.iter().any(|l| l.0 == self.name)
    }

    /// Önbellekteki klasörü.
    pub fn dir(&self) -> PathBuf {
        config::cache_dir().join("tools").join(format!("{}-{}", self.name, self.version))
    }

    /// yont'un kurduğu kopyanın programı.
    pub fn installed(&self) -> Option<PathBuf> {
        if !self.can_install() {
            return None;
        }
        in_dir(&self.dir().join("node_modules/.bin"), self.command.first()?)
    }

    /// Sunucuyu `dir` klasörüne kurar. Yarım kalırsa geride bir şey bırakmaz.
    pub fn install(&self, dir: &Path, env: &Env) -> Result<(), String> {
        let lock = LOCKS.iter().find(|l| l.0 == self.name).ok_or("npm")?.1;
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
        let package = serde_json::json!({
            "name": "yont-tool", "private": true, "dependencies": {&self.name: &self.version}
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
