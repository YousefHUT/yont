//! Godot düzenleyicisi: projeyi ve sürümünü bulma, penceresiz açma, açık olana bağlanma.

use crate::config;
use crate::run::Env;
use std::ffi::OsString;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Düzenleyicinin varsayılan dil sunucusu kapısı.
pub const LSP_PORT: u16 = 6005;
/// Düzenleyicinin varsayılan hata ayıklama kapısı.
pub const DAP_PORT: u16 = 6006;

/// Dil sunucusuna hangi düzenleyiciden bağlanılacağı.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    /// Dil sunucusunun kapısı.
    pub lsp: u16,
    /// Aynı düzenleyicinin hata ayıklama kapısı.
    pub dap: u16,
    /// Düzenleyiciyi kullanıcı açtı; yont onu kapatmaz.
    pub shared: bool,
}

impl Link {
    /// Kullanıcının açık düzenleyicisi.
    pub fn open() -> Self {
        Self { lsp: LSP_PORT, dap: DAP_PORT, shared: true }
    }

    /// yont'un açacağı düzenleyici için boş kapılar.
    pub fn own() -> Option<Self> {
        Some(Self { lsp: free_port()?, dap: free_port()?, shared: false })
    }
}

/// Dosyanın Godot projesi: `root` içinde, `project.godot` bulunan en yakın klasör.
pub fn project(file: &Path, root: &Path) -> Option<PathBuf> {
    let mut up = file.ancestors().skip(1).take_while(|d| d.starts_with(root));
    up.find(|d| d.join("project.godot").is_file()).map(Path::to_path_buf)
}

/// Proje Godot'ta daha önce açılmış; yeniden açmak yeni klasör yazmaz.
pub fn imported(dir: &Path) -> bool {
    dir.join(".godot").is_dir()
}

/// Projenin istediği sürüme en yakın Godot. Menü kayıtları okunduğu için yanıt kısa süre saklanır.
pub fn exe(dir: &Path) -> Option<PathBuf> {
    /// Proje, bakıldığı an ve bulunan program.
    type Seen = (PathBuf, Instant, Option<PathBuf>);
    /// Son bakılan projeler.
    static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap();
    seen.retain(|s| s.1.elapsed() < Duration::from_secs(10));
    if let Some(s) = seen.iter().find(|s| s.0 == dir) {
        return s.2.clone();
    }
    let found = crate::run::godots(&Env::system(), dir).into_iter().next();
    seen.push((dir.into(), Instant::now(), found.clone()));
    found
}

/// Projeyi penceresiz düzenleyicide açan komut ve ortam değişkenleri.
pub fn editor(exe: &Path, dir: &Path, link: Link) -> (Vec<OsString>, Vec<(String, OsString)>) {
    let mut cmd: Vec<OsString> = vec![exe.into()];
    cmd.extend(["--headless", "-e", "--path"].map(OsString::from));
    cmd.push(dir.into());
    for (k, v) in [("--dap-port", link.dap), ("--lsp-port", link.lsp)] {
        cmd.extend([k.into(), v.to_string().into()]);
    }
    (cmd, test_env())
}

/// Testte kullanıcının Godot ayarlarına dokunulmaz; olağan çalışmada boştur.
pub fn test_env() -> Vec<(String, OsString)> {
    if !cfg!(test) {
        return Vec::new();
    }
    let own = config::cache_dir().join("godot");
    ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"]
        .map(|k| (k.to_string(), own.join(k).into()))
        .into()
}

/// Bu bilgisayarda kapıyı dinleyen bir program var.
pub fn listening(port: u16) -> bool {
    let at = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&at, Duration::from_millis(150)).is_ok()
}

/// Boş bir yerel kapı.
pub fn free_port() -> Option<u16> {
    let l = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    l.local_addr().ok().map(|a| a.port())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// En yakın proje bulunur; kökün dışına çıkılmaz.
    #[test]
    fn nearest_project() {
        let t = tempfile::tempdir().unwrap();
        let (outer, inner) = (t.path().join("a"), t.path().join("a/b"));
        std::fs::create_dir_all(inner.join("c")).unwrap();
        std::fs::write(outer.join("project.godot"), "").unwrap();
        assert_eq!(project(&inner.join("c/x.gd"), t.path()), Some(outer.clone()));
        assert_eq!(project(&inner.join("c/x.gd"), &inner), None);
        std::fs::write(inner.join("project.godot"), "").unwrap();
        assert_eq!(project(&inner.join("c/x.gd"), t.path()), Some(inner));
        assert!(!imported(&outer));
    }

    /// Boş kapı dinlenmiyordur, açılınca dinlenir.
    #[test]
    fn ports() {
        // Boş kapıyı o anda yan yana koşan başka bir test alabilir; birkaç kapı denenir.
        let works = || {
            let p = free_port().unwrap();
            let before = listening(p);
            let l = TcpListener::bind(("127.0.0.1", p));
            !before && l.is_ok() && listening(p)
        };
        assert!((0..5).any(|_| works()));
    }
}
