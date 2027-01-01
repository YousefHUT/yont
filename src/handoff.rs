//! Dosya yöneticisinden açılan dosyayı, açık duran tek dosya penceresine sekme olarak gönderir.
//!
//! Her uygun pencere durum klasöründe kendi posta kutusunu tutar. Yeni yont isteği oraya yazar; pencere
//! dosyayı alınca istek kaybolur. Pencere yanıt vermezse istek geri çekilir ve yeni pencere açılır.

use crate::config;
use crate::{Msg, app};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

/// Açılacak dosya ve varsa (satır, sütun).
pub type Target = (PathBuf, Option<(usize, usize)>);

/// Pencerenin dosya kabul ettiğini gösteren işaret.
const OPEN: &str = "open";

/// Bir pencereye gönderilen istek.
#[derive(Debug, Serialize, Deserialize)]
struct Request {
    /// Açılacak dosyalar.
    files: Vec<Target>,
}

/// Bütün pencerelerin posta kutuları.
fn root() -> PathBuf {
    config::state_dir().join("windows")
}

/// Süreç yaşıyor ve gerçekten yont; numara başka bir programa geçmiş olabilir.
fn alive(pid: u32) -> bool {
    let name = |p: &str| std::fs::read_to_string(format!("/proc/{p}/comm")).ok();
    let own = name("self");
    own.is_some() && name(&pid.to_string()) == own
}

/// Bu dosyalar başka pencereye gönderilebilir.
///
/// Açan program yont'un kapanmasını bekliyorsa gönderilmez: geçici dosya kapanınca silinir, Git de commit
/// mesajının bitmesini böyle anlar.
pub fn allowed(files: &[Target]) -> bool {
    let waits = |p: &Path| {
        p.starts_with(std::env::temp_dir())
            || p.starts_with(config::home().join(".cache"))
            || p.components().any(|c| c.as_os_str() == ".git" || c.as_os_str() == "kioexec")
    };
    !files.is_empty() && files.iter().all(|(p, _)| p.is_file() && !waits(p))
}

/// Bu bilgisayarda başka bir yont penceresi açık.
pub fn others() -> bool {
    let pid = |e: std::fs::DirEntry| e.file_name().to_str()?.parse::<u32>().ok();
    let all = std::fs::read_dir(root()).into_iter().flatten().flatten().filter_map(pid);
    all.into_iter().any(|p| p != std::process::id() && alive(p))
}

/// Dosyaları en son kullanılan uygun pencereye gönderir; alan yoksa `false`.
pub fn send(files: &[Target], wait: Duration) -> bool {
    let mut boxes: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for d in std::fs::read_dir(root()).into_iter().flatten().flatten().map(|e| e.path()) {
        let pid = d.file_name().and_then(|n| n.to_str()?.parse::<u32>().ok());
        if !pid.is_some_and(alive) {
            // Çöken pencereden kalan kutu.
            let _ = std::fs::remove_dir_all(&d);
        } else if let Ok(t) = d.join(OPEN).metadata().and_then(|m| m.modified()) {
            boxes.push((t, d));
        }
    }
    boxes.sort_by_key(|b| std::cmp::Reverse(b.0));
    let Ok(text) = serde_json::to_vec(&Request { files: files.to_vec() }) else { return false };
    boxes.into_iter().any(|(_, d)| {
        let p = d.join(format!("{}.json", std::process::id()));
        if config::write_private(&p, &text).is_err() {
            return false;
        }
        let end = Instant::now() + wait;
        while Instant::now() < end {
            if !p.exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // Tam bu sırada alındıysa silinemez; iki kez açılmaz.
        std::fs::remove_file(&p).is_err()
    })
}

/// Pencerenin posta kutusu; pencere kapanınca silinir.
pub struct Mailbox {
    /// Kutunun klasörü.
    dir: PathBuf,
    /// Dosya kabul ediyor.
    open: bool,
    /// Kullanıldığının son duyurulduğu an.
    used: Instant,
}

impl Mailbox {
    /// Kutuyu kurar ve gelen istekleri pencereye iletmeye başlar.
    pub fn new(tx: Sender<(u64, Msg)>) -> Option<Self> {
        let dir = root().join(std::process::id().to_string());
        std::fs::create_dir_all(&dir).ok()?;
        #[cfg(unix)]
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).ok()?;
        let d = dir.clone();
        std::thread::spawn(move || {
            let (wake, woken) = channel();
            let Some(_watcher) = watch(&d, wake) else { return };
            while woken.recv().is_ok() {
                for r in take(&d) {
                    let open = move |a: &mut app::App| a.receive(r.files);
                    // 0, öndeki çalışma alanıdır.
                    if tx.send((0, Msg::Done(Box::new(open)))).is_err() {
                        return;
                    }
                }
                if !d.is_dir() {
                    return;
                }
            }
        });
        Some(Self { dir, open: false, used: Instant::now() })
    }

    /// Pencerenin dosya kabul edip etmediğini duyurur. Birden çok pencere varsa sonraki dosya en son
    /// kullanılana gelir.
    pub fn advertise(&mut self, open: bool) {
        let fresh = self.used.elapsed() < Duration::from_secs(5);
        if open == self.open && (!open || fresh) {
            return;
        }
        (self.open, self.used) = (open, Instant::now());
        let p = self.dir.join(OPEN);
        let _ = if open { std::fs::write(p, "") } else { std::fs::remove_file(p) };
    }
}

impl Drop for Mailbox {
    /// Kutuyu siler.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Kutuyu izler. Klasörü okumak da bir olaydır; o sayılsaydı kutuya her bakış yeni bir bakışı
/// başlatır, boşta duran pencere bir çekirdeği doldururdu.
fn watch(dir: &Path, wake: Sender<()>) -> Option<notify::RecommendedWatcher> {
    use notify::{EventKind, Watcher};
    let mut w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        if !e.is_ok_and(|e| matches!(e.kind, EventKind::Access(_))) {
            let _ = wake.send(());
        }
    })
    .ok()?;
    w.watch(dir, notify::RecursiveMode::NonRecursive).ok()?;
    Some(w)
}

/// Kutudaki istekleri alır. Önce adı değişir; gönderen bunu "alındı" diye okur.
fn take(dir: &Path) -> Vec<Request> {
    let mut v = Vec::new();
    if !dir.join(OPEN).exists() {
        return v;
    }
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        let own = p.with_extension("taken");
        if p.extension().is_some_and(|e| e == "json") && std::fs::rename(&p, &own).is_ok() {
            let r = std::fs::read(&own).ok().and_then(|b| serde_json::from_slice(&b).ok());
            v.extend(r);
            let _ = std::fs::remove_file(own);
        }
    }
    v
}

/// Sürecin kendisi ve üst süreçleri; pencerenin sahibi olan terminal bunların arasındadır.
fn ancestors() -> Vec<u32> {
    let mut v = vec![std::process::id()];
    while let Some(p) = v.last().filter(|p| **p > 1 && v.len() < 32) {
        let Ok(s) = std::fs::read_to_string(format!("/proc/{p}/stat")) else { break };
        // Program adı boşluk ve parantez içerebilir; üst süreç son parantezden sonra ikinci alandır.
        let up = s.rsplit(')').next().and_then(|r| r.split_whitespace().nth(1)?.parse().ok());
        let Some(up) = up.filter(|u| *u > 1) else { break };
        v.push(up);
    }
    v
}

/// Çıktısını yutarak komut çalıştırır; başarılıysa çıktısını döndürür.
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).stdin(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Penceremizi öne getiren KWin betiği. En yakın üst süreçten başlar;
/// terminalin birden çok penceresi varsa başlığa bakılır.
fn kwin_script(pids: &[u32], titles: &[String]) -> String {
    format!(
        "const pids = {};\nconst titles = {};\n\
         const all = workspace.windowList ? workspace.windowList() : workspace.clientList();\n\
         for (const pid of pids) {{\n\
         \x20 const own = all.filter(w => w.pid === pid && w.normalWindow);\n\
         \x20 const w = own.find(w => titles.some(t => w.caption.includes(t))) || own[0];\n\
         \x20 if (!w) continue;\n\
         \x20 w.minimized = false;\n\
         \x20 if (workspace.windowList) workspace.activeWindow = w; else workspace.activeClient = w;\n\
         \x20 break;\n}}\n",
        serde_json::json!(pids),
        serde_json::json!(titles)
    )
}

/// KWin üzerinden öne getirir. Wayland'de bir programın kendi penceresini öne almasının yolu budur.
fn raise_kwin(titles: &[String]) -> bool {
    let file = config::cache_dir().join(format!("raise-{}.js", std::process::id()));
    if config::write_private(&file, kwin_script(&ancestors(), titles).as_bytes()).is_err() {
        return false;
    }
    let name = format!("yont-{}", std::process::id());
    let call = |path: &str, face: &str, rest: &[&str]| {
        run("busctl", &[&["--user", "call", "org.kde.KWin", path, face], rest].concat())
    };
    let scripting = |rest: &[&str]| call("/Scripting", "org.kde.kwin.Scripting", rest);
    let path = file.to_string_lossy();
    let id = scripting(&["loadScript", "ss", &path, &name])
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<i32>().ok())
        .filter(|i| *i >= 0);
    let ok = id.is_some_and(|i| {
        // Plasma 6 ve 5'te betiğin adresi farklıdır.
        [format!("/Scripting/Script{i}"), format!("/{i}")]
            .iter()
            .any(|p| call(p, "org.kde.kwin.Script", &["run"]).is_some())
    });
    let _ = scripting(&["unloadScript", "s", &name]);
    let _ = std::fs::remove_file(file);
    ok
}

/// Terminal penceresini öne getirmeyi dener; masaüstü izin vermiyorsa `false`.
pub fn raise(titles: &[String]) -> bool {
    let var = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
    if var("XDG_CURRENT_DESKTOP").is_some_and(|d| d.contains("KDE")) && raise_kwin(titles) {
        return true;
    }
    // X11'de terminal pencerenin numarasını bildirir.
    let Some(id) = var("WINDOWID").filter(|_| var("WAYLAND_DISPLAY").is_none()) else {
        return false;
    };
    run("xdotool", &["windowactivate", &id]).is_some() || run("wmctrl", &["-ia", &id]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kutuya bakmak pencereyi yeniden uyandırmaz; gelen istek uyandırır.
    #[test]
    fn reading_does_not_wake() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(OPEN), "").unwrap();
        let (wake, woken) = channel();
        let _w = watch(t.path(), wake).unwrap();
        // macOS, izleme başlayınca eski olayları da gönderebilir.
        while woken.recv_timeout(Duration::from_millis(500)).is_ok() {}
        for _ in 0..5 {
            assert!(take(t.path()).is_empty());
        }
        assert!(woken.recv_timeout(Duration::from_millis(500)).is_err());
        std::fs::write(t.path().join("1.json"), "{\"files\": []}").unwrap();
        assert!(woken.recv_timeout(Duration::from_secs(10)).is_ok());
        assert_eq!(take(t.path()).len(), 1);
    }

    /// Kapanması beklenen dosyalar başka pencereye gönderilmez.
    #[test]
    fn waiting_files_stay() {
        let d = tempfile::Builder::new().tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let f = |n: &str| {
            let p = d.path().join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "").unwrap();
            (p, None)
        };
        assert!(allowed(&[f("a.txt")]));
        assert!(!allowed(&[f("a.txt"), f(".git/COMMIT_EDITMSG")]));
        assert!(!allowed(&[(d.path().join("yok"), None)]) && !allowed(&[]));
        let t = tempfile::NamedTempFile::new().unwrap();
        assert!(!allowed(&[(t.path().into(), None)]));
    }

    /// İstek yalnızca kabul eden kutudan alınır ve bir kez alınır.
    #[test]
    fn requests_are_taken_once() {
        let d = tempfile::tempdir().unwrap();
        let r = Request { files: vec![("/a".into(), Some((1, 2)))] };
        std::fs::write(d.path().join("5.json"), serde_json::to_vec(&r).unwrap()).unwrap();
        assert!(take(d.path()).is_empty());
        std::fs::write(d.path().join(OPEN), "").unwrap();
        let v = take(d.path());
        assert_eq!(v[0].files, r.files);
        assert!(take(d.path()).is_empty() && !d.path().join("5.json").exists());
    }

    /// Başlıktaki tırnak betiği bozamaz.
    #[test]
    fn script_escapes_titles() {
        let s = kwin_script(&[7], &["a\"; kotu(); \"".into()]);
        assert!(s.contains(r#"const titles = ["a\"; kotu(); \""];"#) && s.contains("[7]"), "{s}");
    }
}
