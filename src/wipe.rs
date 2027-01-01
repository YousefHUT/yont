//! yont'un bu bilgisayarda sakladıklarının silinmesi: önbellek, geçmiş, SSH kayıtları, ayarlar ya da hepsi.
//! Proje dosyalarına dokunulmaz. Silme bağlı bir uzak klasörün içine hiçbir zaman girmez.

use crate::config::{self, State};
use crate::sessions::{self, Sessions};
use crate::{remote, servers};
use std::io::ErrorKind::NotFound;
use std::path::{Path, PathBuf};

/// Silinebilen bölümler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Yeniden üretilebilen ya da indirilebilen dosyalar.
    Cache,
    /// Son açılanlar, pencere düzenleri ve hatırlanan komutlar.
    History,
    /// Sunucuların bağlanma tercihleri.
    Ssh,
    /// Ayar dosyası ve menüden yapılan seçimler.
    Settings,
    /// Yukarıdakiler, adlı oturumlar, temalar, dil paketleri ve notlar.
    All,
}

/// Önbellekte silinecekler. Çalışan programın kendi klasörü kalır: uzaktaki yont orada durur.
fn cached() -> Vec<PathBuf> {
    let exe = std::env::current_exe().unwrap_or_default();
    let all = std::fs::read_dir(config::cache_dir()).into_iter().flatten().flatten();
    all.map(|e| e.path()).filter(|p| !exe.starts_with(p)).collect()
}

/// Önbelleğin boyutu.
pub fn cache_size() -> u64 {
    cached().iter().map(|p| servers::disk_size(p)).sum()
}

/// Dosyayı ya da klasörü siler; yoksa bir şey yapmaz. Bağ (symlink) ise yalnızca bağ silinir.
fn remove(p: &Path) -> std::io::Result<()> {
    let r = match p.symlink_metadata() {
        Ok(m) if m.is_dir() && remote::mounted_in(p) => {
            return Err(std::io::ErrorKind::ResourceBusy.into());
        }
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
        Err(e) => Err(e),
    };
    match r {
        Err(e) if e.kind() == NotFound => Ok(()),
        r => r,
    }
}

/// Hepsini siler; biri silinemezse ötekileri sürdürür ve ilk hatayı döndürür.
fn remove_all(v: impl IntoIterator<Item = PathBuf>) -> std::io::Result<()> {
    let mut out = Ok(());
    for p in v {
        out = out.and(remove(&p));
    }
    out
}

/// Önbelleği siler.
pub fn cache() -> std::io::Result<()> {
    remove_all(cached())
}

/// Geçmişi siler; adlı oturumlar kalır.
pub fn history() -> std::io::Result<()> {
    State::forget(|s| {
        s.recent.clear();
        s.sessions.clear();
        s.runs.clear();
        s.debugs.clear();
        s.serial = None;
    });
    Sessions::update(|s| s.last = None)
}

/// Sunucunun kaydını siler; `None` ise bütün sunucularınkini.
pub fn ssh(host: Option<&str>) {
    let own = |p: &PathBuf| remote::parse(p).is_some_and(|r| host.is_none_or(|h| h == r.0));
    State::forget(|s| {
        s.ssh.retain(|h, _| host.is_some_and(|x| x != h));
        s.recent.retain(|p| !own(p));
        s.sessions.retain(|p, _| !own(p));
    });
}

/// Ayar dosyasını siler, menüden yapılan seçimleri unutur.
pub fn settings() -> std::io::Result<()> {
    remove(&config::config_path())?;
    State::forget(|s| {
        (s.theme, s.lang, s.vim, s.minimap, s.full_menu) = (None, None, None, None, None);
        (s.sidebar_width, s.terminal_height, s.panel_height) = (None, None, None);
        (s.show_hidden, s.schemas) = (false, false);
    });
    Ok(())
}

/// yont'un yazdığı her şeyi siler. Klasörde başka programın ya da kullanıcının dosyası varsa o kalır.
pub fn all() -> std::io::Result<()> {
    let (state, conf) = (config::state_dir(), config::config_path());
    let own = ["state.json", "sessions.json", "sessions.json.broken", "recovery", "windows"];
    let r = cache()
        .and(remove_all(
            [&conf, &conf.with_file_name("themes"), &conf.with_file_name("notes")]
                .map(Clone::clone),
        ))
        .and(remove_all(["languages", "diller"].map(|n| conf.with_file_name(n))))
        .and(remove_all(own.map(|n| state.join(n))));
    remote::forget_folders();
    // Yalnızca boş kalan klasörler silinir.
    for d in [config::cache_dir(), state, conf.parent().unwrap_or(&conf).into()] {
        let _ = std::fs::remove_dir(d);
    }
    r
}

/// Adlı oturumların sayısı; soruda yazılır.
pub fn named() -> usize {
    if sessions::path().exists() { Sessions::load().named.len() } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dosyayı klasörleriyle oluşturur.
    fn put(p: PathBuf) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "12345").unwrap();
    }

    /// Her bölüm yalnızca kendi kayıtlarını siler; "hepsi" kullanıcının dosyasına dokunmaz.
    #[test]
    fn parts() {
        let (cache_at, conf, state) =
            (config::cache_dir(), config::config_path(), config::state_dir());
        put(cache_at.join("tools/a/b"));
        put(cache_at.join("graph/x.json"));
        assert_eq!(cache_size(), 10);
        cache().unwrap();
        assert_eq!((cache_size(), cached().len()), (0, 0));

        let far = remote::local("pi@10.0.0.2", "/home/pi");
        let fill = || {
            let mut s = State::load();
            s.update(|s| {
                s.recent = vec![far.clone(), "/x".into()];
                s.ssh.insert("pi@10.0.0.2".into(), remote::Mode::Remote);
                s.ssh.insert("b".into(), remote::Mode::Mount);
                s.theme = Some("nord".into());
                s.trusted.insert("/x".into(), true);
            });
        };
        fill();
        ssh(Some("pi@10.0.0.2"));
        let s = State::load();
        assert_eq!((s.recent.len(), s.ssh.len(), s.theme.is_some()), (1, 1, true));
        ssh(None);
        assert!(State::load().ssh.is_empty());
        fill();
        Sessions::update(|s| {
            s.named.insert("iş".into(), Default::default());
            s.last = Some((None, Default::default()));
        })
        .unwrap();
        history().unwrap();
        let s = State::load();
        assert!(s.recent.is_empty() && s.ssh.len() == 2 && s.trusted.len() == 1);
        assert!(Sessions::load().last.is_none() && named() == 1);
        put(conf.clone());
        put(conf.with_file_name("themes").join("t.toml"));
        settings().unwrap();
        assert!(!conf.exists() && State::load().theme.is_none() && State::load().ssh.len() == 2);
        assert!(conf.with_file_name("themes/t.toml").exists());

        put(conf.clone());
        put(conf.with_file_name("notes").join("n.md"));
        put(conf.with_file_name("benim.txt"));
        put(state.join("recovery/a.json"));
        all().unwrap();
        assert!(!state.exists() && !cache_at.exists() && !conf.exists());
        assert!(
            !conf.with_file_name("notes").exists() && conf.with_file_name("benim.txt").exists()
        );
    }

    /// Klasör yerine bağ varsa yalnızca bağ gider; gösterdiği dosyalar kalır.
    #[cfg(unix)]
    #[test]
    fn links_stay_outside() {
        let t = tempfile::tempdir().unwrap();
        put(t.path().join("asıl/a"));
        let l = config::cache_dir().join("bag");
        std::fs::create_dir_all(config::cache_dir()).unwrap();
        std::os::unix::fs::symlink(t.path().join("asıl"), &l).unwrap();
        cache().unwrap();
        assert!(l.symlink_metadata().is_err() && t.path().join("asıl/a").exists());
    }

    /// Anonim kullanımda yazılanlar diske gitmez, kapanınca unutulur; silme ise diske de uygulanır.
    #[test]
    fn private_mode() {
        let mut s = State::load();
        s.update(|s| s.recent = vec!["/eski".into()]);
        config::set_private(true);
        s.update(|s| s.recent.insert(0, "/gizli".into()));
        assert_eq!(State::load().recent.len(), 2);
        let disk = || std::fs::read_to_string(config::state_dir().join("state.json")).unwrap();
        assert!(!disk().contains("gizli") && disk().contains("eski"));
        history().unwrap();
        assert!(!disk().contains("eski") && State::load().recent.is_empty());
        config::set_private(false);
        assert!(State::load().recent.is_empty());
    }
}
