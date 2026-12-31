//! Python sürümleri ve sanal ortamlar: bulma, sürüm okuma, oluşturma.
//!
//! Projedeki bir ortamın Python'u yalnızca kullanıcı isteyince çalışır; sürümü `pyvenv.cfg`'den okunur.

use crate::run::Env;
use crate::{f, s};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Bir Python yorumlayıcısı.
#[derive(Debug, Clone, PartialEq)]
pub struct Python {
    /// Çalıştırılabilir dosya.
    pub path: PathBuf,
    /// `3.12.4` gibi; okunamadıysa boş.
    pub version: String,
    /// Sanal ortamsa klasörünün adı.
    pub env: Option<String>,
    /// Ortam bozuksa: kurulduğu, artık bulunmayan Python.
    pub missing: Option<PathBuf>,
}

impl Python {
    /// Durum satırında ve listede görünen ad.
    pub fn label(&self) -> String {
        let sign = if self.missing.is_some() { "⚠ " } else { "" };
        let v = format!("{sign}Python {}", self.version);
        match &self.env {
            Some(e) => format!("{} ({e})", v.trim_end()),
            None => v.trim_end().into(),
        }
    }
}

/// Ortam klasöründeki yorumlayıcının yolu.
pub fn exe(env: &Path) -> PathBuf {
    env.join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" })
}

/// Yorumlayıcının ait olduğu sanal ortam.
pub fn env_of(exe: &Path) -> Option<PathBuf> {
    let up = exe.parent()?;
    // Conda, Windows'ta programı ortamın köküne koyar.
    [up.parent(), Some(up)]
        .into_iter()
        .flatten()
        .find(|d| d.join("pyvenv.cfg").is_file() || d.join("conda-meta").is_dir())
        .map(Path::to_path_buf)
}

/// `pyvenv.cfg`'de yazan sürüm. Araçlar `version` ya da `version_info` kullanır.
fn cfg_version(env: &Path) -> Option<String> {
    let t = std::fs::read_to_string(env.join("pyvenv.cfg")).ok()?;
    let v = t.lines().filter_map(|l| l.split_once('=')).find_map(|(k, v)| {
        matches!(k.trim(), "version" | "version_info").then(|| v.trim().to_string())
    })?;
    // virtualenv `3.12.4.final.0` yazar.
    let n: Vec<&str> =
        v.split('.').take_while(|p| p.starts_with(|c: char| c.is_ascii_digit())).take(3).collect();
    Some(n.join("."))
}

/// Ortamın dayandığı Python silinmişse yolu. Sistem Python'u yükselince eski ortamlar böyle bozulur.
fn missing_base(exe: &Path) -> Option<PathBuf> {
    if !exe.is_file() {
        // `python` çoğu zaman `python3`'e, o da asıl programa bağlıdır.
        let mut p = exe.to_path_buf();
        for _ in 0..8 {
            let Ok(to) = std::fs::read_link(&p) else { break };
            p = p.parent().unwrap_or(Path::new("")).join(to);
        }
        return Some(p);
    }
    // Windows'ta ortamdaki program küçük bir başlatıcıdır; asıl Python `home` klasöründedir.
    let cfg = env_of(exe)?.join("pyvenv.cfg");
    let t = std::fs::read_to_string(cfg).ok().filter(|_| cfg!(windows))?;
    let home = t.lines().find_map(|l| l.split_once('=').filter(|l| l.0.trim() == "home"))?.1;
    let base = Path::new(home.trim()).join("python.exe");
    (!base.is_file()).then_some(base)
}

/// Sürümün ilk iki sayısı; ortamdaki paketler bu ikisi aynı olan Python'la çalışır.
pub fn minor(version: &str) -> Vec<&str> {
    version.split('.').take(2).collect()
}

/// Bozulmuş ortamı aynı sürümden kurulu bir Python'a bağlar. Kurulu paketlere dokunmaz.
pub fn repair(env_exe: &Path, base: &Path) -> Result<PathBuf, String> {
    let env = env_of(env_exe).ok_or_else(|| {
        s!("Bu bir sanal ortam değil", "This is not a virtual environment").to_string()
    })?;
    let (old, new) = (cfg_version(&env).unwrap_or_default(), inspect(base));
    let new = new.map(|p| p.version).unwrap_or_default();
    if new.is_empty() || minor(&old) != minor(&new) {
        return Err(f!(
            "ortam {old} ile kurulmuş, seçilen {new}",
            "the environment was made with {old}, the selected one is {new}"; old, new
        ));
    }
    // `venv --upgrade` kırık bağları yerinde bırakır; önce onlar kaldırılır, iş olmazsa geri konur.
    let bin = env_exe.parent().unwrap_or(&env);
    let links: Vec<(PathBuf, PathBuf)> = std::fs::read_dir(bin)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("python")))
        .filter(|p| !p.exists())
        .filter_map(|p| Some((p.clone(), std::fs::read_link(&p).ok()?)))
        .collect();
    let undo = || {
        #[cfg(unix)]
        for (p, to) in links.iter().filter(|l| l.0.symlink_metadata().is_err()) {
            let _ = std::os::unix::fs::symlink(to, p);
        }
    };
    for (p, _) in &links {
        if let Err(e) = std::fs::remove_file(p) {
            undo();
            return Err(crate::document::io_text(&e));
        }
    }
    let o = Command::new(base)
        .args(["-m", "venv", "--upgrade", "--without-pip"])
        .arg(&env)
        .stdin(Stdio::null())
        .output();
    let failed = match o {
        Ok(o) if o.status.success() && env_exe.is_file() => return Ok(env_exe.into()),
        Ok(o) => String::from_utf8_lossy(&o.stderr).lines().take(3).collect::<Vec<_>>().join(" "),
        Err(e) => crate::document::io_text(&e),
    };
    undo();
    Err(failed)
}

/// Ortamdaki yorumlayıcıyı çalıştırmadan tanır.
fn known(exe: &Path) -> Option<Python> {
    let env = env_of(exe)?;
    // Conda ortamında bu dosya yoktur; sürümü sorularak öğrenilir.
    if !env.join("pyvenv.cfg").is_file() {
        return None;
    }
    let name = env.file_name()?.to_string_lossy().into_owned();
    let version = cfg_version(&env).unwrap_or_default();
    Some(Python { path: exe.into(), version, env: Some(name), missing: None })
}

/// Yorumlayıcıyı tanır; sanal ortam değilse sürümünü çalıştırarak sorar.
pub fn inspect(exe: &Path) -> Option<Python> {
    if let Some(p) = known(exe) {
        return Some(p);
    }
    let o = Command::new(exe).arg("--version").stdin(Stdio::null()).output().ok()?;
    // Python 2 sürümünü hata çıktısına yazar.
    let t = [o.stdout, o.stderr].concat();
    let t = String::from_utf8_lossy(&t);
    let version = t.trim().strip_prefix("Python ")?.lines().next()?.trim().to_string();
    let env = env_of(exe).and_then(|e| Some(e.file_name()?.to_string_lossy().into_owned()));
    Some(Python { path: exe.into(), version, env, missing: None })
}

/// Klasörün içindeki sanal ortamlar; `.venv` ve `venv` başta.
pub fn envs(dir: &Path) -> Vec<Python> {
    let mut v: Vec<Python> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        // `pyvenv.cfg` yoksa yalnızca bilinen adlar ortam sayılır; sürümleri çalıştırıp sorulmaz.
        .filter(|(n, p)| p.join("pyvenv.cfg").is_file() || matches!(n.as_str(), ".venv" | "venv"))
        .map(|(n, p)| (n, exe(&p)))
        // Bağın hedefi silinmiş olsa da ortam listelenir; kullanıcı nedenini görür ve onarır.
        .filter(|(_, p)| p.symlink_metadata().is_ok())
        .map(|(n, p)| {
            let missing = missing_base(&p);
            let none =
                Python { path: p.clone(), version: String::new(), env: Some(n), missing: None };
            Python { missing, ..known(&p).unwrap_or(none) }
        })
        .collect();
    v.sort_by_key(|p| match p.env.as_deref() {
        Some(".venv") => (0, String::new()),
        Some("venv") => (1, String::new()),
        n => (2, n.unwrap_or("").to_string()),
    });
    v
}

/// Dosyadan köke doğru ilk sanal ortam; yoksa kökün alt klasörlerindeki tek ortam.
pub fn nearest(from: &Path, root: &Path) -> Option<Python> {
    let up = from.ancestors().take_while(|d| d.starts_with(root));
    up.map(envs).find_map(|v| v.into_iter().next()).or_else(|| {
        // Birden çoksa hangisi olduğu bilinemez; listeden seçilir.
        let mut v = below(root);
        (v.len() == 1).then(|| v.remove(0))
    })
}

/// Klasörün alt klasörlerindeki sanal ortamlar, ör. `backend/.venv`.
pub fn below(root: &Path) -> Vec<Python> {
    // Ev klasörü gibi yerlerde bütün projeler taranmaz.
    if crate::app::shallow(root) {
        return Vec::new();
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| !p.join("pyvenv.cfg").is_file())
        .take(200)
        .collect();
    dirs.sort();
    dirs.iter().flat_map(|d| envs(d)).collect()
}

/// Tek başına açılan dosyanın projesi: Git kökü, yoksa üst klasörlerden sanal ortamı olan.
pub fn project_of(dir: &Path, home: &Path) -> PathBuf {
    let up = || dir.ancestors().take_while(|d| *d != home);
    if let Some(d) = up().find(|d| d.join(".git").exists()) {
        return d.into();
    }
    // Ev dışında yukarı çıkılmaz: `/tmp` gibi ortak yerlere başkası ortam koyabilir.
    let found = up().filter(|_| dir.starts_with(home)).find(|d| !envs(d).is_empty());
    found.unwrap_or(dir).into()
}

/// Bilgisayarda yorumlayıcı olabilecek dosyalar.
fn candidates(env: &Env, home: &Path) -> Vec<PathBuf> {
    let named = |n: &str| {
        let n = n.strip_suffix(".exe").unwrap_or(n);
        n.strip_prefix("python").is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || c == '.'))
    };
    let list = |d: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> =
            std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    };
    let mut out: Vec<PathBuf> = env
        .path
        .iter()
        // Windows'taki mağaza kısayolu Python değildir, mağazayı açar.
        .filter(|d| !d.ends_with("WindowsApps"))
        .flat_map(|d| list(d))
        .filter(|p| named(&p.file_name().unwrap_or_default().to_string_lossy().to_lowercase()))
        .collect();
    // Her klasörün altındaki `*/bin/python`: uv, pyenv, conda ve ortam yöneticileri.
    let app = std::env::var_os("APPDATA").map(PathBuf::from).filter(|_| cfg!(windows));
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|_| cfg!(windows));
    let mut groups = vec![
        home.join(".local/share/uv/python"),
        home.join(".pyenv/versions"),
        home.join(".virtualenvs"),
        home.join(".cache/pypoetry/virtualenvs"),
    ];
    groups.extend(app.map(|a| a.join("uv/python")));
    groups.extend(local.map(|a| a.join("Programs/Python")));
    if cfg!(target_os = "macos") {
        groups.push("/Library/Frameworks/Python.framework/Versions".into());
        out.extend(
            list(Path::new("/opt/homebrew/bin"))
                .into_iter()
                .filter(|p| named(&p.file_name().unwrap_or_default().to_string_lossy())),
        );
    }
    for c in ["miniconda3", "anaconda3", "miniforge3", "mambaforge"].map(|c| home.join(c)) {
        groups.push(c.join("envs"));
        out.extend([c.join("bin/python"), c.join("python.exe")]);
    }
    for d in groups.iter().flat_map(|g| list(g)) {
        out.extend(
            ["bin/python3", "bin/python", "Scripts/python.exe", "python.exe"].map(|p| d.join(p)),
        );
    }
    out
}

/// Bilgisayardaki yorumlayıcılar, yeni sürüm başta. Aynı programın ikinci adı atlanır.
pub fn installed(env: &Env, home: &Path) -> Vec<Python> {
    let mut seen = HashSet::new();
    let mut v: Vec<Python> = candidates(env, home)
        .into_iter()
        .filter(|p| p.is_file())
        // Araçlar kurulu değilken Apple'ın yer tutucusu kurulum penceresi açar.
        .filter(|p| {
            !cfg!(target_os = "macos")
                || p.parent() != Some(Path::new("/usr/bin"))
                || Path::new("/Library/Developer/CommandLineTools").is_dir()
                || Path::new("/Applications/Xcode.app").is_dir()
        })
        .filter(|p| {
            // Ortamın Python'u sistemdekine bağdır; ayrı sayılmalı.
            let real = p.canonicalize().unwrap_or_else(|_| p.clone());
            seen.insert(env_of(p).unwrap_or(real))
        })
        .filter_map(|p| inspect(&p))
        .collect();
    let num =
        |p: &Python| -> Vec<u32> { p.version.split('.').map(|n| n.parse().unwrap_or(0)).collect() };
    v.sort_by_key(|p| (p.env.is_some(), std::cmp::Reverse(num(p))));
    v
}

/// `dir` içinde sanal ortam oluşturur ve yorumlayıcısını döndürür.
pub fn create(base: &Path, dir: &Path, name: &str) -> Result<PathBuf, String> {
    let plain = Path::new(name).components().count() == 1
        && !name.contains(['/', '\\'])
        && !matches!(name, "." | "..");
    let to = dir.join(name);
    if !plain {
        return Err(
            s!("Ad tek bir klasör adı olmalı", "The name must be a single folder name").into()
        );
    }
    if to.exists() {
        return Err(f!("{name} zaten var", "{name} already exists"; name));
    }
    let o = Command::new(base)
        .args(["-m", "venv", name])
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| crate::document::io_text(&e))?;
    if !o.status.success() {
        let t = String::from_utf8_lossy(&[o.stderr, o.stdout].concat()).trim().to_string();
        // Yarım kalan klasör yont'un oluşturduğudur; bir sonraki denemeyi engellemesin.
        let _ = std::fs::remove_dir_all(&to);
        return Err(t.lines().take(3).collect::<Vec<_>>().join(" "));
    }
    // Eski sürümler bu dosyayı yazmaz; ortam Git'e girmesin.
    let ignore = to.join(".gitignore");
    if !ignore.exists() {
        let _ = std::fs::write(ignore, "*\n");
    }
    Ok(exe(&to))
}

/// Terminalin ve dil sunucusunun bu Python'u bulması için ortam değişkenleri.
pub fn vars(exe: &Path, path: Option<OsString>) -> Vec<(String, OsString)> {
    let mut v = Vec::new();
    if let Some(e) = env_of(exe) {
        let conda = e.join("conda-meta").is_dir();
        v.push((if conda { "CONDA_PREFIX" } else { "VIRTUAL_ENV" }.to_string(), e.into()));
    }
    let Some(bin) = exe.parent() else { return v };
    let rest: Vec<PathBuf> = path.map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    // Sistem klasörünü öne almak diğer programların sırasını bozar.
    if v.is_empty() && rest.iter().any(|p| p == bin) {
        return v;
    }
    let all = std::iter::once(bin.to_path_buf()).chain(rest.into_iter().filter(|p| p != bin));
    if let Ok(p) = std::env::join_paths(all) {
        v.push(("PATH".into(), p));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sahte bir sanal ortam kurar; Python'u çalıştırılırsa iz bırakır.
    fn fake(dir: &Path, name: &str, cfg: &str) -> PathBuf {
        let p = exe(&dir.join(name));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, format!("#!/bin/sh\ntouch '{}'\n", dir.join("CALISTI").display()))
            .unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::write(dir.join(name).join("pyvenv.cfg"), cfg).unwrap();
        p
    }

    /// Projedeki ortamlar çalıştırılmadan bulunur, `.venv` başa gelir.
    #[test]
    fn finds_project_envs_without_running() {
        let d = tempfile::tempdir().unwrap();
        fake(d.path(), "eski", "version = 3.9.1\n");
        let p = fake(d.path(), ".venv", "version_info = 3.12.4.final.0\n");
        let v = envs(d.path());
        assert_eq!(
            v.iter().map(Python::label).collect::<Vec<_>>(),
            ["Python 3.12.4 (.venv)", "Python 3.9.1 (eski)"]
        );
        assert_eq!(inspect(&p).unwrap(), v[0]);
        std::fs::create_dir_all(d.path().join("a/b")).unwrap();
        assert_eq!(nearest(&d.path().join("a/b"), d.path()), Some(v[0].clone()));
        assert_eq!(nearest(&d.path().join("a/b"), &d.path().join("a")), None);
        // Windows'ta ortamın programı durur; bozukluk `home` klasöründen anlaşılır.
        if cfg!(windows) {
            let home = d.path().join("yok");
            let cfg = d.path().join("eski/pyvenv.cfg");
            let text = format!("home = {}\nversion = 3.9.1\n", home.display());
            std::fs::write(&cfg, text).unwrap();
            assert_eq!(envs(d.path())[1].missing, Some(home.join("python.exe")));
            std::fs::create_dir(&home).unwrap();
            std::fs::write(home.join("python.exe"), "").unwrap();
            assert_eq!(envs(d.path())[1].missing, None);
        }
        // Sürümü yazmayan ortam da çalıştırılmaz.
        let q = fake(d.path(), "surumsuz", "home = /usr/bin\n");
        assert_eq!(inspect(&q).unwrap().label(), "Python (surumsuz)");
        // Tek dosya açılınca Git köküne ya da evin altındaki projeye kadar bakılır.
        let (home, deep) = (d.path(), d.path().join("p/src/x"));
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(project_of(&deep, home), deep);
        fake(&home.join("p"), ".venv", "version = 3.11.2\n");
        assert_eq!(project_of(&deep, home), home.join("p"));
        assert_eq!(project_of(&deep, Path::new("/baska")), deep);
        std::fs::create_dir(home.join("p/src/.git")).unwrap();
        assert_eq!(project_of(&deep, Path::new("/baska")), home.join("p/src"));
        // Yan klasördeki ortam tekse bulunur, iki taneyse seçim kullanıcınındır.
        let root = home.join("mono");
        std::fs::create_dir_all(root.join("araclar")).unwrap();
        fake(&root.join("backend"), ".venv", "version = 3.10.1\n");
        assert_eq!(nearest(&root.join("araclar"), &root).unwrap().version, "3.10.1");
        fake(&root.join("web"), "venv", "version = 3.9.9\n");
        assert_eq!((nearest(&root, &root), below(&root).len()), (None, 2));
        std::fs::remove_file(d.path().join(".venv/pyvenv.cfg")).unwrap();
        assert_eq!(envs(d.path())[0].label(), "Python (.venv)");
        assert!(!d.path().join("CALISTI").exists());
    }

    /// Ortam değişkenleri ortamı öne alır; sistem Python'u sırayı bozmaz.
    #[test]
    fn environment_variables() {
        let d = tempfile::tempdir().unwrap();
        let p = fake(d.path(), ".venv", "version = 3.12.4\n");
        let old = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();
        let v = vars(&p, Some(old.clone()));
        assert_eq!(v[0], ("VIRTUAL_ENV".into(), d.path().join(".venv").into()));
        let dirs: Vec<PathBuf> = std::env::split_paths(&v[1].1).collect();
        assert_eq!(dirs, [p.parent().unwrap(), Path::new("/usr/bin"), Path::new("/bin")]);
        assert!(vars(Path::new("/usr/bin/python3"), Some(old)).is_empty());
    }

    /// Python'u silinmiş ortam uyarıyla listelenir ve aynı sürümden bir Python'la onarılır.
    #[cfg(unix)]
    #[test]
    fn broken_env_is_shown_and_repaired() {
        let d = tempfile::tempdir().unwrap();
        let list = installed(&Env::system(), &crate::config::home());
        let Some(base) = list.iter().find(|p| p.env.is_none() && p.version.starts_with("3."))
        else {
            return;
        };
        if create(&base.path, d.path(), ".venv").is_err() {
            return;
        }
        let env = d.path().join(".venv");
        let pack = env.join("paket.txt");
        std::fs::write(&pack, "x").unwrap();
        // Sistem yükseltmesi: asıl program gider, bağlar kalır.
        for e in std::fs::read_dir(env.join("bin")).unwrap().flatten().map(|e| e.path()) {
            let link = std::fs::read_link(&e).ok().filter(|l| l.is_absolute());
            if link.is_some() {
                std::fs::remove_file(&e).unwrap();
                std::os::unix::fs::symlink("/yok/python3.x", &e).unwrap();
            }
        }
        let v = envs(d.path());
        assert_eq!((v.len(), v[0].missing.as_deref()), (1, Some(Path::new("/yok/python3.x"))));
        assert_eq!(v[0].label(), format!("⚠ Python {} (.venv)", base.version));
        // Başka sürümle onarım reddedilir ve ortam olduğu gibi kalır.
        let cfg = env.join("pyvenv.cfg");
        let text = std::fs::read_to_string(&cfg).unwrap();
        std::fs::write(&cfg, text.replace(&base.version, "2.7.1")).unwrap();
        assert!(repair(&v[0].path, &base.path).is_err() && !v[0].path.exists());
        std::fs::write(&cfg, text).unwrap();
        assert_eq!(repair(&v[0].path, &base.path), Ok(v[0].path.clone()));
        let v = envs(d.path());
        assert!(v[0].missing.is_none() && v[0].path.is_file() && pack.is_file());
        let code = "import sys; assert sys.prefix != sys.base_prefix";
        assert!(Command::new(&v[0].path).args(["-c", code]).status().unwrap().success());
    }

    /// Kurulu Python bulunur ve onunla gerçek bir ortam oluşturulur.
    #[test]
    fn creates_real_env() {
        let list = installed(&Env::system(), &crate::config::home());
        // Python kurulu olmayan bilgisayarda sınanacak bir şey yoktur.
        let Some(base) = list.iter().find(|p| p.env.is_none() && p.version.starts_with("3."))
        else {
            return;
        };
        let d = tempfile::tempdir().unwrap();
        assert!(create(&base.path, d.path(), "a/b").is_err());
        let p = match create(&base.path, d.path(), ".venv") {
            Ok(p) => p,
            // Debian ve Ubuntu'da `venv` ayrı pakettir.
            Err(e) => return assert!(e.contains("venv"), "{e}"),
        };
        let v = envs(d.path());
        assert_eq!(
            (v.len(), v[0].path.clone(), v[0].version.clone()),
            (1, p, base.version.clone())
        );
        assert!(d.path().join(".venv/.gitignore").is_file());
        assert!(create(&base.path, d.path(), ".venv").is_err());
    }
}
