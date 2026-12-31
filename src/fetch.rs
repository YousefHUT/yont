//! Hata ayıklayıcıların resmî sayfalarından indirilmesi. Yalnızca kullanıcı onaylayınca çağrılır.
//!
//! Sürüm ve SHA-256 özeti burada sabittir; özeti tutmayan dosya açılmadan silinir.

use crate::run::Env;
use crate::{config, f, s};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// İndirilebilen bir araç.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Package {
    /// Arayüzde görünen ad ve yapımcısı.
    pub title: &'static str,
    /// Önbellekteki klasörünün adı: araç ve sürüm.
    folder: &'static str,
    /// İndirme adresi.
    url: &'static str,
    /// Dosyanın SHA-256 özeti.
    sha256: &'static str,
    /// Dosyanın bayt olarak boyutu.
    pub size: u64,
    /// Açılınca kullanılacak dosya.
    main: &'static str,
}

/// JavaScript ve TypeScript hata ayıklayıcısı; her sistemde aynı dosyadır.
pub const JS_DEBUG: Package = Package {
    title: "js-debug (Microsoft)",
    folder: "js-debug-1.151.0",
    url: "https://github.com/microsoft/vscode-js-debug/releases/download/v1.151.0/js-debug-dap-v1.151.0.tar.gz",
    sha256: "e106f4b93e28240a6d02587709c9b243b866f0fa4a2db3fc44d6e7f69bef27d4",
    size: 1_265_567,
    main: "js-debug/src/dapDebugServer.js",
};

/// Bu sistemin .NET hata ayıklayıcısı; hazır dosyası olmayan sistemde `None`.
pub fn netcoredbg() -> Option<Package> {
    let (url, sha256, size, main) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-amd64.tar.gz",
            "080eb3b2d2152465f599d3b33d1ee6e747794e11cc0a3773ec689f5e5f2c5afa",
            3_510_717,
            "netcoredbg/netcoredbg",
        ),
        ("linux", "aarch64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-arm64.tar.gz",
            "065ff49badec8a695dbea2de6ab6a330c774a191e426a217ab8cc05250627ccb",
            3_424_271,
            "netcoredbg/netcoredbg",
        ),
        ("macos", "aarch64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-osx-arm64.zip",
            "f4fa33b3ff874910cc184b4bb3b9c56d0abdf5c6521cee0b144d7c6e4a6e59ea",
            3_389_504,
            "netcoredbg/netcoredbg",
        ),
        ("windows", "x86_64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-win64.zip",
            "3c410a45fa502415203a94fcb88654af65bf8e3dac158a5527a722e7a6b9274a",
            3_524_161,
            "netcoredbg/netcoredbg.exe",
        ),
        _ => return None,
    };
    let title = "netcoredbg (Samsung)";
    Some(Package { title, folder: "netcoredbg-3.2.0-1092", url, sha256, size, main })
}

/// Dosyanın SHA-256 özeti, onaltılık.
fn digest(p: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(p)?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

impl Package {
    /// Aracın önbellekteki klasörü.
    pub fn dir(&self) -> PathBuf {
        config::cache_dir().join("tools").join(self.folder)
    }

    /// İndirilmişse kullanılacak dosyası.
    pub fn installed(&self) -> Option<PathBuf> {
        Some(self.dir().join(self.main)).filter(|p| p.is_file())
    }

    /// `dir` klasörüne indirir, özetini denetler ve açar.
    pub fn install(&self, dir: &Path, env: &Env) -> Result<(), String> {
        let io = |e: std::io::Error| crate::document::io_text(&e);
        // Yarım kalan kurulum kullanılmasın diye başka klasörde hazırlanır, bitince yerine taşınır.
        let tmp = dir.with_extension(format!("part{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(io)?;
        let r = self.unpack(&tmp, env).and_then(|()| {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::rename(&tmp, dir).map_err(io)
        });
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Dosyayı `to` klasörüne indirip açar.
    fn unpack(&self, to: &Path, env: &Env) -> Result<(), String> {
        let file = to.join("download");
        download(self.url, &file, env)?;
        let sum = digest(&file).map_err(|e| crate::document::io_text(&e))?;
        if sum != self.sha256 {
            return Err(s!(
                "indirilen dosya beklenen dosya değil, silindi",
                "the downloaded file is not the expected one and was deleted"
            )
            .into());
        }
        // Windows ve macOS'un `tar` programı zip de açar.
        let mut c = Command::new(env.which("tar").unwrap_or_else(|| "tar".into()));
        c.arg("-xf").arg(&file).arg("-C").arg(to);
        run(&mut c, "tar")?;
        let _ = std::fs::remove_file(&file);
        if to.join(self.main).is_file() { Ok(()) } else { Err("tar".into()) }
    }
}

/// Programı çalıştırır; başarısızsa son hata satırını döndürür.
fn run(c: &mut Command, name: &str) -> Result<(), String> {
    let o = c.stdin(Stdio::null()).output().map_err(|e| {
        let e = crate::document::io_text(&e);
        f!("{name}: {e}", "{name}: {e}"; name, e)
    })?;
    if o.status.success() {
        return Ok(());
    }
    let t = String::from_utf8_lossy(&o.stderr);
    let l = t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(name);
    Err(l.trim().chars().take(200).collect())
}

/// Adresi dosyaya indirir: `curl`, yoksa `wget`.
fn download(url: &str, to: &Path, env: &Env) -> Result<(), String> {
    if let Some(p) = env.which("curl") {
        let mut c = Command::new(p);
        c.args(["-fsSL", "--proto", "=https", "--retry", "2", "--connect-timeout", "20"]);
        return run(c.arg("-o").arg(to).arg(url), "curl");
    }
    let Some(p) = env.which("wget") else {
        return Err(s!("curl ya da wget bulunamadı", "neither curl nor wget was found").into());
    };
    run(Command::new(p).args(["-q", "--https-only", "-O"]).arg(to).arg(url), "wget")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Özet doğru hesaplanır; adresler ve boyutlar tutarlıdır.
    #[test]
    fn packages() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("a"), "abc").unwrap();
        assert_eq!(
            digest(&t.path().join("a")).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        for p in [Some(JS_DEBUG), netcoredbg()].into_iter().flatten() {
            assert!(p.url.starts_with("https://github.com/") && p.sha256.len() == 64);
            assert!(p.installed().is_none_or(|x| x.starts_with(p.dir())));
        }
    }

    /// Beklenmeyen dosya açılmaz ve önbellekte kalmaz.
    #[cfg(unix)]
    #[test]
    fn rejects_wrong_file() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let curl = t.path().join("curl");
        // Son iki argüman: hedef dosya ve adres.
        std::fs::write(
            &curl,
            "#!/bin/sh\nwhile [ $# -gt 2 ]; do shift; done\necho kotu > \"$1\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        let env = Env { path: vec![t.path().into()], ..Default::default() };
        let p = Package { folder: "deneme-kotu", ..JS_DEBUG };
        assert!(p.install(&p.dir(), &env).unwrap_err().contains("beklenen"));
        assert!(!p.dir().exists() && p.installed().is_none());
    }
}
