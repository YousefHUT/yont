//! Uzakta açık kalan yont. Tutucu süreç yont'u kendi sözde terminalinde çalıştırır ve bir soketi dinler;
//! bağlanan pencere ekranı görür, tuşları yollar. Bağlantı kopunca yont çalışmayı sürdürür.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pencere ile tutucu arasındaki dilin sürümü.
pub const VERSION: u32 = 1;

/// Yeni bağlanan terminali yont'un açtığı kiplere getirir; yont bunları yalnızca başlarken yazar.
const ENTER: &[u8] =
    b"\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1015h\x1b[?1006h\x1b[?2004h\x1b[6 q\x1b[2J";

/// Soket yolunun en uzun hâli: sınır macOS'ta 104, Linux'ta 108 bayttır.
const LONGEST: usize = 100;

/// Klasörün soketi. Klasörü yalnızca kullanıcı açabilir.
fn socket(dir: &Path) -> PathBuf {
    socket_in(&crate::config::state_dir().join("hold"), dir)
}

/// `at` içindeki soket; yolu sisteme uzun gelirse `/tmp` altında kullanıcıya özel bir klasörde durur.
fn socket_in(at: &Path, dir: &Path) -> PathBuf {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let _ = std::fs::create_dir_all(at);
    let _ = std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o700));
    let key = at.join(dir.strip_prefix("/").unwrap_or(dir));
    let name =
        |p: &Path| format!("{:016x}.sock", crate::config::hash(p.as_os_str().as_encoded_bytes()));
    let p = at.join(name(dir));
    let Some(me) = at.metadata().ok().filter(|_| p.as_os_str().len() > LONGEST).map(|m| m.uid())
    else {
        return p;
    };
    let short = PathBuf::from(format!("/tmp/yont-{me}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&short);
    // `/tmp` herkese açıktır: başkasının kurduğu ya da bağ olan klasör kullanılmaz.
    let own = short
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && m.uid() == me && m.mode() & 0o077 == 0);
    if own { short.join(name(&key)) } else { p }
}

/// Mesaj yazar: türü, uzunluğu, içeriği.
fn put(s: &mut UnixStream, kind: u8, data: &[u8]) -> std::io::Result<()> {
    let mut b = vec![kind];
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(data);
    s.write_all(&b)
}

/// Sıradaki mesajı okur.
fn take(s: &mut UnixStream) -> std::io::Result<(u8, Vec<u8>)> {
    let mut h = [0; 5];
    s.read_exact(&mut h)?;
    let n = u32::from_le_bytes([h[1], h[2], h[3], h[4]]) as usize;
    if n > 16 << 20 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut b = vec![0; n];
    s.read_exact(&mut b)?;
    Ok((h[0], b))
}

/// Terminalin boyunu mesaja çevirir.
fn size(cols: u16, rows: u16) -> [u8; 4] {
    let (c, r) = (cols.to_le_bytes(), rows.to_le_bytes());
    [c[0], c[1], r[0], r[1]]
}

/// Bu terminali klasörün yont'una bağlar; çalışmıyorsa başlatır. yont kapanınca 0 döner.
pub fn attach(dir: &Path) -> std::io::Result<u8> {
    let dir = dir.canonicalize()?;
    let at = socket(&dir);
    let mut s = match UnixStream::connect(&at) {
        Ok(s) => s,
        Err(_) => {
            start(&dir)?;
            let end = Instant::now() + Duration::from_secs(8);
            loop {
                match UnixStream::connect(&at) {
                    Ok(s) => break s,
                    Err(e) if Instant::now() > end => return Err(e),
                    Err(_) => std::thread::sleep(Duration::from_millis(30)),
                }
            }
        }
    };
    crossterm::terminal::enable_raw_mode()?;
    let now = || crossterm::terminal::size().unwrap_or((80, 24));
    let mut last = now();
    put(&mut s, b'r', &size(last.0, last.1))?;
    let (mut keys, mut sizes) = (s.try_clone()?, s.try_clone()?);
    // İki iş parçacığının mesajları araya girmesin.
    let turn = Arc::new(Mutex::new(()));
    let t2 = turn.clone();
    std::thread::spawn(move || {
        let (mut b, mut i) = ([0; 4096], std::io::stdin());
        while let Ok(n) = i.read(&mut b) {
            let _turn = t2.lock().unwrap();
            if n == 0 || put(&mut keys, b'i', &b[..n]).is_err() {
                break;
            }
        }
        // Terminal kapandı; okuyan taraf da bitsin.
        let _ = keys.shutdown(std::net::Shutdown::Both);
    });
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(120));
            let n = now();
            if n != last {
                last = n;
                let _turn = turn.lock().unwrap();
                if put(&mut sizes, b'r', &size(n.0, n.1)).is_err() {
                    return;
                }
            }
        }
    });
    let (mut b, mut o) = (vec![0; 64 << 10], std::io::stdout());
    while let Ok(n) = s.read(&mut b) {
        if n == 0 || o.write_all(&b[..n]).and_then(|()| o.flush()).is_err() {
            break;
        }
    }
    let _ = crossterm::terminal::disable_raw_mode();
    Ok(0)
}

/// Tutucuyu terminalden bağımsız başlatır: bağlantı kapanınca sinyal almaz.
fn start(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let mut c = Command::new(std::env::current_exe()?);
    c.arg("--far-hold").arg(dir).current_dir(dir);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // SAFETY: `setsid` çatallanmış çocukta güvenle çağrılabilir; bellek ayırmaz.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.spawn().map(drop)
}

/// Çalışan yont'u kapatır. Kaydedilmemiş metin kurtarma kopyasından geri gelir.
pub fn stop(dir: &Path) -> std::io::Result<u8> {
    let mut s = UnixStream::connect(socket(&dir.canonicalize()?))?;
    put(&mut s, b'q', &[])?;
    let _ = s.read_to_end(&mut Vec::new());
    Ok(0)
}

/// Tutucunun kendisi: yont'u başlatır, bitene kadar pencereleri kabul eder.
pub fn hold(dir: &Path) -> std::io::Result<u8> {
    run(dir, &std::env::current_exe()?, &[dir.as_os_str()])
}

/// Programı sözde terminalde çalıştırıp klasörün soketinden sunar.
fn run(dir: &Path, program: &Path, args: &[&std::ffi::OsStr]) -> std::io::Result<u8> {
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    let at = socket(dir);
    // Aynı anda başlayan ikinci tutucu birincinin soketini silmesin.
    if UnixStream::connect(&at).is_ok() {
        return Ok(0);
    }
    let _ = std::fs::remove_file(&at);
    let l = UnixListener::bind(&at)?;
    let bad = |e: Box<dyn std::error::Error + Send + Sync>| std::io::Error::other(e.to_string());
    let dim = |c, r| PtySize { cols: c, rows: r, pixel_width: 0, pixel_height: 0 };
    let pty = native_pty_system().openpty(dim(80, 24)).map_err(|e| bad(e.into()))?;
    let mut c = CommandBuilder::new(program);
    c.args(args);
    c.cwd(dir);
    c.env("TERM", "xterm-256color");
    c.env("COLORTERM", "truecolor");
    let mut child = pty.slave.spawn_command(c).map_err(|e| bad(e.into()))?;
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().map_err(|e| bad(e.into()))?;
    let writer = Arc::new(Mutex::new(pty.master.take_writer().map_err(|e| bad(e.into()))?));
    let killer = Arc::new(Mutex::new(child.clone_killer()));
    let master = Arc::new(Mutex::new(pty.master));
    // Ekranı gören tek pencere vardır; yenisi gelince eskisi ayrılır.
    let front: Arc<Mutex<Option<UnixStream>>> = Arc::default();
    let f2 = front.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            // Takılmış bir bağlantı yont'u bekletmesin.
            let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
            let (front, writer, master, killer) =
                (f2.clone(), writer.clone(), master.clone(), killer.clone());
            std::thread::spawn(move || {
                let Ok(mut r) = s.try_clone() else { return };
                let mut s = Some(s);
                while let Ok((kind, b)) = take(&mut r) {
                    match (kind, b.as_slice()) {
                        (b'i', b) => {
                            let mut w = writer.lock().unwrap();
                            if w.write_all(b).and_then(|()| w.flush()).is_err() {
                                return;
                            }
                        }
                        (b'r', &[a, b, c, d]) => {
                            let (cols, rows) = (
                                u16::from_le_bytes([a, b]).max(1),
                                u16::from_le_bytes([c, d]).max(1),
                            );
                            let m = master.lock().unwrap();
                            if let Some(mut s) = s.take() {
                                let _ = s.write_all(ENTER);
                                let old = front.lock().unwrap().replace(s);
                                if let Some(o) = old {
                                    let _ = o.shutdown(std::net::Shutdown::Both);
                                }
                                // Boy değişmeden ekran baştan çizilmez; bir an farklı verilir.
                                let _ = m.resize(dim(cols, rows.saturating_sub(1).max(1)));
                                std::thread::sleep(Duration::from_millis(60));
                            }
                            let _ = m.resize(dim(cols, rows));
                        }
                        (b'q', _) => {
                            let _ = killer.lock().unwrap().kill();
                        }
                        _ => {}
                    }
                }
            });
        }
    });
    let mut b = vec![0; 64 << 10];
    while let Ok(n) = reader.read(&mut b) {
        if n == 0 {
            break;
        }
        let mut f = front.lock().unwrap();
        if f.as_mut().is_some_and(|s| s.write_all(&b[..n]).is_err()) {
            *f = None;
        }
    }
    let _ = child.wait();
    let _ = std::fs::remove_file(&at);
    if let Some(s) = front.lock().unwrap().take() {
        let _ = s.shutdown(std::net::Shutdown::Both);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uzun yolda soket kısa ve yalnızca kullanıcının açabildiği bir klasöre taşınır.
    #[test]
    fn long_paths_fit() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir_in("/tmp").unwrap();
        let (near, deep) = (d.path().join("hold"), d.path().join("uzun".repeat(30)));
        assert!(socket_in(&near, Path::new("/a")).starts_with(&near));
        let at = socket_in(&deep, Path::new("/a"));
        assert!(at.as_os_str().len() <= LONGEST && at.starts_with("/tmp"), "{at:?}");
        assert_eq!(at.parent().unwrap().metadata().unwrap().permissions().mode() & 0o777, 0o700);
        assert!(at == socket_in(&deep, Path::new("/a")) && at != socket_in(&deep, Path::new("/b")));
        drop(UnixListener::bind(&at).unwrap());
        std::fs::remove_file(at).unwrap();
    }

    /// Pencere ayrılınca program sürer; yeni pencere kiplerle birlikte yeni boyu alır, eskisi düşer.
    #[test]
    fn keeps_running_without_a_window() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().canonicalize().unwrap();
        // Her satırı sırası ve terminalin boyuyla geri söyleyen küçük program.
        let text = "n=0; while read -r x; do n=$((n+1)); echo \"<$n:$x:$(stty size)>\"; \
                    [ \"$x\" = son ] && exit; done";
        let (t, at) = (dir.clone(), socket(&dir));
        let h = std::thread::Builder::new()
            .name(std::thread::current().name().unwrap().into())
            .spawn(move || run(&t, Path::new("/bin/sh"), &["-c".as_ref(), text.as_ref()]))
            .unwrap();
        let open = |cols: u16| {
            let end = Instant::now() + Duration::from_secs(5);
            let mut s = loop {
                match UnixStream::connect(&at) {
                    Ok(s) => break s,
                    Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                    Err(e) => panic!("{e}"),
                }
            };
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            put(&mut s, b'r', &size(cols, 30)).unwrap();
            s
        };
        let until = |s: &mut UnixStream, want: &str| {
            let (mut all, mut b) = (String::new(), [0; 1024]);
            while !all.contains(want) {
                let n = s.read(&mut b).unwrap_or(0);
                assert!(n > 0, "{want}: {all}");
                all += &String::from_utf8_lossy(&b[..n]);
            }
            all
        };
        let mut a = open(100);
        put(&mut a, b'i', b"bir\n").unwrap();
        assert!(until(&mut a, "<1:bir:30 100>").contains("\x1b[?1049h"));
        drop(a);
        std::thread::sleep(Duration::from_millis(100));
        let mut b = open(90);
        put(&mut b, b'i', b"iki\n").unwrap();
        until(&mut b, "<2:iki:30 90>");
        // İkinci pencere birincinin yerini alır.
        let mut c = open(80);
        put(&mut c, b'i', b"son\n").unwrap();
        until(&mut c, "<3:son:30 80>");
        let mut rest = Vec::new();
        b.read_to_end(&mut rest).unwrap();
        c.read_to_end(&mut rest).unwrap();
        h.join().unwrap().unwrap();
        assert!(!at.exists());
    }
}
