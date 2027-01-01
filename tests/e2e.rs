//! Derlenmiş `yont` ikilisini gerçek bir PTY içinde sürer; ekranı ve diskteki sonucu denetler.
#![cfg(unix)]

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Gerçek terminalde çalışan yont.
struct Yont {
    /// Ekranın çözülmüş içeriği.
    screen: Arc<Mutex<vt100::Parser>>,
    /// Programın yazdığı ham baytlar.
    raw: Arc<Mutex<Vec<u8>>>,
    /// Klavye ucu.
    input: Box<dyn Write + Send>,
    /// Süreç.
    child: Box<dyn portable_pty::Child + Send + Sync>,
    /// Boyutun değiştirildiği uç.
    master: Box<dyn portable_pty::MasterPty + Send>,
    /// Ayar ve durum klasörü; test bitince silinir.
    home: tempfile::TempDir,
}

/// Boş ayarlarla başlatır.
fn start(root: &Path, args: &[&str], w: u16, h: u16) -> Yont {
    start_in(tempfile::tempdir().unwrap(), root, args, w, h)
}

/// Verilen ayar klasörüyle başlatır.
fn start_in(home: tempfile::TempDir, root: &Path, args: &[&str], w: u16, h: u16) -> Yont {
    let pair = native_pty_system()
        .openpty(PtySize { rows: h, cols: w, pixel_width: 0, pixel_height: 0 })
        .unwrap();
    // Dil sunucusu sorusu testlere karışmasın.
    let real = root.canonicalize().unwrap();
    if !home.path().join("state/state.json").exists() {
        std::fs::create_dir_all(home.path().join("state")).unwrap();
        std::fs::write(
            home.path().join("state/state.json"),
            format!(
                "{{\"lang\":{:?},\"trusted\":{{{:?}:false}}}}",
                std::env::var("YONT_TEST_LANG").unwrap_or("tr".into()),
                real.to_str().unwrap()
            ),
        )
        .unwrap();
    }
    let mut c = CommandBuilder::new(env!("CARGO_BIN_EXE_yont"));
    c.args(args);
    c.cwd(root);
    c.env("YONT_HOME", home.path());
    c.env("YONT_CLIPBOARD", "bellek");
    c.env("YONT_SSH_CONFIG", home.path().join("ssh_config"));
    c.env("SHELL", "/bin/sh");
    c.env("TERM", "xterm-256color");
    c.env("COLORTERM", "truecolor");
    // Testler gerçek masaüstünde pencere öne getirmesin.
    c.env_remove("XDG_CURRENT_DESKTOP");
    c.env_remove("WINDOWID");
    let child = pair.slave.spawn_command(c).unwrap();
    drop(pair.slave);
    let nz = |v| NonZeroU16::new(v).unwrap();
    let screen = Arc::new(Mutex::new(vt100::Parser::new(nz(h), nz(w), 0)));
    let raw = Arc::new(Mutex::new(Vec::new()));
    let mut r = pair.master.try_clone_reader().unwrap();
    let (s2, r2) = (screen.clone(), raw.clone());
    std::thread::spawn(move || {
        let mut b = [0; 16384];
        while let Ok(n) = r.read(&mut b) {
            if n == 0 {
                return;
            }
            s2.lock().unwrap().process(&b[..n]);
            r2.lock().unwrap().extend_from_slice(&b[..n]);
        }
    });
    let input = pair.master.take_writer().unwrap();
    Yont { screen, raw, input, child, master: pair.master, home }
}

impl Yont {
    /// Ekrandaki yazılar.
    fn text(&self) -> String {
        self.screen.lock().unwrap().screen().contents()
    }
    /// Klavyeden gelmiş gibi bayt gönderir.
    fn send(&mut self, s: &str) {
        self.input.write_all(s.as_bytes()).unwrap();
        self.input.flush().unwrap();
    }
    /// Yazı görünene kadar bekler.
    fn wait(&self, s: &str) {
        self.until(s, |t| t.contains(s));
    }
    /// Koşul sağlanana kadar bekler; olmazsa ekranı yazıp düşer.
    fn until(&self, what: &str, f: impl Fn(&str) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !f(&self.text()) {
            assert!(Instant::now() < end, "ekranda görünmedi: {what}\n{}", self.text());
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    /// Ekranda yazan metne tıklar.
    fn click(&mut self, s: &str) {
        let t = self.text();
        let (y, l) = t
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains(s))
            .unwrap_or_else(|| panic!("yok: {s}\n{t}"));
        let x = l[..l.find(s).unwrap()].chars().count() + 2;
        self.send(&format!("\x1b[<0;{x};{}M\x1b[<0;{x};{}m", y + 1, y + 1));
    }
    /// Kapanmasını bekler.
    fn exit(&mut self) {
        let end = Instant::now() + Duration::from_secs(5);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "kapanmadı\n{}", self.text());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Yont {
    /// Test yarıda kalırsa süreci kapatır.
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Dosya açılır, yazılır, kaydedilir; çıkınca terminal eski hâline döner.
#[test]
fn open_type_save_quit() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("merhaba.rs"), "fn main() {}\n").unwrap();
    let mut y = start(t.path(), &["."], 110, 32);
    y.wait("merhaba.rs");
    y.click("merhaba.rs");
    y.wait("fn main() {}");
    // End, sol, Enter: parantez üç satıra bölünür. Ctrl+Backspace (0x08) kelime siler.
    y.send("\x1b[F\x1b[D\rselam dünya\x08");
    y.wait("selam ");
    // Çok satırlı yapıştırma tek seferde gelir ve yapı korunur.
    y.send("\x1b[200~if x {\n    y();\n}\x1b[201~");
    y.wait("y();");
    y.send("\x13");
    y.wait("merhaba.rs kaydedildi");
    assert_eq!(
        std::fs::read_to_string(t.path().join("merhaba.rs")).unwrap(),
        "fn main() {\n    selam if x {\n    y();\n}\n}\n"
    );
    y.send("\x11");
    y.wait("Dosya bul");
    y.send("\x11");
    y.exit();
    std::thread::sleep(Duration::from_millis(50));
    let raw = y.raw.lock().unwrap().clone();
    let tail = String::from_utf8_lossy(&raw[raw.len().saturating_sub(300)..]).into_owned();
    for s in ["\x1b[?1049l", "\x1b[?1000l", "\x1b[?2004l", "\x1b[?25h"] {
        assert!(tail.contains(s), "{s:?} {tail:?}");
    }
}

/// Boyut değişimi çökme yaratmaz, öldürülen yont'un metni geri gelir.
#[test]
fn resizes_and_recovers_after_crash() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.txt"), "eski\n").unwrap();
    let mut y = start(t.path(), &["a.txt"], 120, 40);
    y.wait("eski");
    y.send("yeni ");
    y.wait("yeni eski");
    for (w, h) in [(44, 40), (80, 24), (120, 40)] {
        let nz = |v| NonZeroU16::new(v).unwrap();
        y.screen.lock().unwrap().set_size(nz(h), nz(w));
        y.master.resize(PtySize { rows: h, cols: w, pixel_width: 0, pixel_height: 0 }).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        y.wait("yeni eski");
        assert_eq!(y.text().contains(" Menü "), w == 44);
    }
    // Kurtarma dosyası en geç 2 saniyede yazılır; sonra süreç zorla öldürülür.
    std::thread::sleep(Duration::from_millis(2300));
    y.child.kill().unwrap();
    y.exit();
    assert_eq!(std::fs::read_to_string(t.path().join("a.txt")).unwrap(), "eski\n");
    let home = std::mem::replace(&mut y.home, tempfile::tempdir().unwrap());
    let mut y = start_in(home, t.path(), &["."], 100, 30);
    y.wait("kaydedilmemiş metin kaldı");
    y.send("\r");
    y.wait("yeni eski");
}

/// Terminaldeki programın değiştirdiği dosya yenilenir.
#[test]
fn terminal_program_edits_file() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.txt"), "bir\n").unwrap();
    let mut y = start(t.path(), &["a.txt"], 120, 36);
    y.wait("bir");
    y.send("\x1bt");
    y.until("kabuk", |s| s.contains("$ ") || s.contains("# "));
    y.send("printf 'bir\\nAI yazdi\\n' > a.txt; echo bitti$((40+2))\r");
    y.wait("bitti42");
    y.wait("1 dosya değişti");
    assert!(
        y.text().lines().any(|l| l.contains("◆") && l.contains("2") && l.contains("AI yazdi")),
        "{}",
        y.text()
    );
}

/// İngilizce arayüzde Türkçe metin kalmaz.
#[test]
fn english_interface() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.md"), "# Title\n").unwrap();
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("state")).unwrap();
    std::fs::write(home.path().join("state/state.json"), "{\"lang\":\"en\"}").unwrap();
    let mut y = start_in(home, t.path(), &["a.md"], 130, 40);
    y.wait("File  Edit  View");
    let turkish = |s: &str| s.chars().filter(|c| "çğıöşüÇĞİÖŞÜ".contains(*c)).collect::<String>();
    // Paneller, menüler ve yardım: hiçbirinde Türkçe harf kalmamalı.
    for k in [
        "\x1b1", "\x1b2", "\x1b3", "\x1b4", "\x1b5", "\x1b6", "\x1bm", "\x1b[C", "\x1b[C", "\x1b",
        "\x05", "\x1b", "\x06", "\x1b", "\x1bOP",
    ] {
        y.send(k);
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(turkish(&y.text()), "", "{k:?}\n{}", y.text());
    }
    y.wait("yont shortcuts");
}

/// Her dilde menü ve paneller çizilir.
#[test]
fn all_languages() {
    // Her dilde menü adı görünmeli, menüler ve paneller geniş ve dar ekranda çizilebilmeli.
    let langs = [
        ("de", "Bearbeiten"),
        ("es", "Archivo"),
        ("fr", "Affichage"),
        ("pt", "Exibir"),
        ("ru", "Правка"),
        ("zh", "视图"),
        ("ja", "ファイル"),
    ];
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.md"), "# x\n").unwrap();
    let all: Vec<_> = langs
        .iter()
        .map(|(code, word)| {
            let home = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(home.path().join("state")).unwrap();
            std::fs::write(
                home.path().join("state/state.json"),
                format!("{{\"lang\":\"{code}\"}}"),
            )
            .unwrap();
            (word, start_in(home, t.path(), &["a.md"], 130, 40))
        })
        .collect();
    for (word, mut y) in all {
        y.wait(word);
        for k in [
            "\x1b2", "\x1b3", "\x1b4", "\x1b5", "\x1b6", "\x1b1", "\x1bm", "\x1b[C", "\x1b[C",
            "\x1b", "\x1bOP",
        ] {
            y.send(k);
            std::thread::sleep(Duration::from_millis(40));
        }
        y.wait("Ctrl+P");
        for (w, h) in [(44, 40), (66, 20)] {
            let nz = |v| NonZeroU16::new(v).unwrap();
            y.screen.lock().unwrap().set_size(nz(h), nz(w));
            y.master.resize(PtySize { rows: h, cols: w, pixel_width: 0, pixel_height: 0 }).unwrap();
            std::thread::sleep(Duration::from_millis(80));
        }
        assert!(y.child.try_wait().unwrap().is_none(), "{word}: kapandı\n{}", y.text());
    }
}

/// `--continue` ve `--session` pencereyi geri açar.
#[test]
fn session_options() {
    let t = tempfile::tempdir().unwrap();
    for (d, f) in [("bir", "ilk.txt"), ("iki", "son.txt")] {
        std::fs::create_dir_all(t.path().join(d)).unwrap();
        std::fs::write(t.path().join(d).join(f), format!("{d} metni\n")).unwrap();
    }
    let home = tempfile::tempdir().unwrap();
    let run = |home: &tempfile::TempDir, args: &[&str]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_yont"))
            .args(args)
            .current_dir(t.path())
            .env("YONT_HOME", home.path())
            .output()
            .unwrap();
        let s = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (o.status.code().unwrap(), s(&o.stdout) + &s(&o.stderr))
    };
    std::fs::create_dir_all(home.path().join("state")).unwrap();
    std::fs::write(home.path().join("state/state.json"), "{\"lang\":\"tr\"}").unwrap();
    assert_eq!(run(&home, &["-s", "yok"]).0, 2);
    assert_eq!(run(&home, &["-c", "-s", "x"]).0, 2);
    // Yanlış yazılmış ad, kalanını dosya sanıp yeni oturum açmaz.
    let (code, out) = run(&home, &["-s", "taş", "bos"]);
    assert!(code == 2 && out.contains("taş adında oturum yok"), "{out}");
    // Yeni oturum klasörlerle oluşur, dosya açılır, normal çıkılır.
    let mut y = start_in(home, t.path(), &["-s", "taş ev", "bir", "iki"], 120, 30);
    y.wait("ilk.txt");
    y.click("ilk.txt");
    y.wait("bir metni");
    let quit = |y: &mut Yont| {
        y.send("\x05");
        y.wait("Komutlar");
        y.send("yont: çık\r");
        y.exit();
        std::mem::replace(&mut y.home, tempfile::tempdir().unwrap())
    };
    let home = quit(&mut y);
    let (code, out) = run(&home, &["--sessions"]);
    assert!(code == 0 && out.contains("taş ev") && out.contains("iki"), "{out}");
    assert!(run(&home, &["--session-names"]).1.starts_with("taş ev\t"));
    // Klasörsüz yont hiçbir çalışma alanı açmaz, oturumu listeler.
    let mut y = start_in(home, t.path(), &[], 120, 30);
    y.wait("◈ taş ev  bir, iki");
    assert!(y.text().contains("Açık klasör yok") && !y.text().contains("ilk.txt"));
    y.click("◈ taş ev");
    y.wait("bir metni");
    let home = quit(&mut y);
    for args in [&["-c"][..], &["-s", "TAŞ EV"], &["-s", "taş", "ev"]] {
        let copy = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(copy.path().join("state")).unwrap();
        for f in ["state.json", "sessions.json"] {
            std::fs::copy(home.path().join("state").join(f), copy.path().join("state").join(f))
                .unwrap();
        }
        let y = start_in(copy, t.path(), args, 120, 30);
        y.wait("bir metni");
        y.wait("▸ iki");
    }
}

/// Terminalsiz başlatma, seçili terminalde yeniden açar.
#[cfg(target_os = "linux")]
#[test]
fn start_without_terminal() {
    // Dosya yöneticisi yont'u terminalsiz çalıştırınca seçili terminalde yeniden açılır.
    let t = tempfile::tempdir().unwrap();
    let (log, term) = (t.path().join("log"), t.path().join("terminal"));
    std::fs::write(&term, format!("#!/bin/sh\nprintf '%s' \"$*\" > '{}'\nexit 7\n", log.display()))
        .unwrap();
    std::fs::set_permissions(&term, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let run = |guard: bool| {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_yont"));
        c.arg("bir dosya.txt").env("YONT_HOME", t.path()).env("TERMINAL", &term);
        c.env("DISPLAY", ":99").stdin(std::process::Stdio::null());
        if guard {
            c.env("YONT_WINDOW", "1");
        }
        c.output().unwrap().status.code().unwrap()
    };
    assert_eq!(run(false), 7);
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(args.starts_with("-e /") && args.trim().ends_with("yont bir dosya.txt"), "{args}");
    std::fs::remove_file(&log).unwrap();
    assert_eq!((run(true), log.exists()), (2, false));
}

/// Vim kipi ayardan açılır; imleç Normal'de blok, yazarken çizgidir ve çıkışta eski hâline döner.
#[test]
fn vim_cursor_shape() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.txt"), "bir iki\n").unwrap();
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/config.toml"), "vim = true\n").unwrap();
    let mut y = start_in(home, t.path(), &["a.txt"], 100, 30);
    y.wait("NORMAL");
    let sent = |y: &Yont, s: &[u8]| y.raw.lock().unwrap().windows(s.len()).any(|w| w == s);
    assert!(sent(&y, b"\x1b[2 q"));
    y.raw.lock().unwrap().clear();
    y.send("cw");
    y.wait("INSERT");
    y.send("yeni\x1b");
    y.wait("NORMAL");
    assert!(sent(&y, b"\x1b[6 q") && y.text().contains("yeni iki"), "{}", y.text());
    y.send(":wq\r");
    y.until("kapandı", |s| !s.contains("a.txt"));
    assert_eq!(std::fs::read_to_string(t.path().join("a.txt")).unwrap(), "yeni iki\n");
}

/// Dosya yöneticisinden açılan ikinci dosya, açık tek dosya penceresine sekme olarak gelir.
#[cfg(target_os = "linux")]
#[test]
fn second_file_joins_open_window() {
    // Geçici klasördeki dosyalar gönderilmez; bu yüzden derleme klasörü kullanılır.
    let t = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    for n in ["bir.txt", "iki not.txt", "uc.txt"] {
        std::fs::write(t.path().join(n), format!("{n} metni\n")).unwrap();
    }
    std::fs::create_dir(t.path().join("proje")).unwrap();
    let (log, term) = (t.path().join("log"), t.path().join("terminal"));
    std::fs::write(&term, format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 7\n", log.display()))
        .unwrap();
    std::fs::set_permissions(&term, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let desktop = |home: &Path, n: &str| {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_yont"));
        c.arg(t.path().join(n)).env("YONT_HOME", home).env("TERMINAL", &term).env("DISPLAY", ":99");
        c.env_remove("YONT_WINDOW").env_remove("XDG_CURRENT_DESKTOP");
        c.stdin(std::process::Stdio::null()).output().unwrap().status.code().unwrap()
    };
    let home = tempfile::tempdir().unwrap();
    let path = home.path().to_path_buf();
    // Açık pencere yokken yeni terminal açılır.
    std::fs::create_dir_all(path.join("state/windows/999999999")).unwrap();
    assert_eq!((desktop(&path, "bir.txt"), log.exists()), (7, true));
    std::fs::remove_file(&log).unwrap();
    let first = t.path().join("bir.txt");
    let mut y = start_in(home, t.path(), &[first.to_str().unwrap()], 110, 30);
    y.wait("bir.txt metni");
    y.send("taslak ");
    y.wait("taslak bir");
    assert_eq!(desktop(&path, "iki not.txt"), 0);
    y.wait("iki not.txt metni");
    // İlk sekme ve kaydedilmemiş yazısı durur; kenar paneli açılmaz.
    assert!(y.text().contains("bir.txt") && !y.text().contains("Özet"), "{}", y.text());
    let sent =
        |y: &Yont, s: &str| y.raw.lock().unwrap().windows(s.len()).any(|w| w == s.as_bytes());
    y.until("başlık", |_| sent(&y, "yont · iki not.txt"));
    y.click("bir.txt");
    y.wait("taslak bir");
    assert!(!log.exists());
    // Aynı dosya ikinci kez açılınca yeni sekme oluşmaz.
    assert_eq!(desktop(&path, "iki not.txt"), 0);
    y.wait("iki not.txt metni");
    assert_eq!(y.text().lines().next().unwrap().matches("iki not.txt").count(), 1);
    // Kapanan pencerenin kutusu kalmaz.
    drop(y);
    assert_eq!(desktop(&path, "uc.txt"), 7);
}

/// Yalnızca bu test için çalışan SSH sunucusu. Uzak tarafın ev klasörü de geçicidir.
#[cfg(target_os = "linux")]
struct Sshd {
    /// Anahtarlar, ayar ve uzaktaki ev klasörü.
    dir: std::path::PathBuf,
    /// Sunucunun süreci.
    child: std::process::Child,
}

#[cfg(target_os = "linux")]
impl Sshd {
    /// Sunucuyu kurar ve istemcinin ayar dosyasını yazar.
    fn new(dir: &Path, config: &Path) -> Self {
        let d = dir.display();
        for n in ["host", "key"] {
            let args = ["-q", "-t", "ed25519", "-N", "", "-f"];
            let ok = std::process::Command::new("ssh-keygen").args(args).arg(dir.join(n)).status();
            assert!(ok.unwrap().success());
        }
        std::fs::create_dir(dir.join("ev")).unwrap();
        std::fs::copy(dir.join("key.pub"), dir.join("keys")).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        std::fs::write(
            dir.join("sshd_config"),
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host\nAuthorizedKeysFile {d}/keys\n\
                 StrictModes no\nUsePAM no\nPidFile none\n\
                 SetEnv HOME={d}/ev YONT_HOME={d}/ev/y SHELL=/bin/sh YONT_CLIPBOARD=bellek\n"
            ),
        )
        .unwrap();
        let host = std::fs::read_to_string(dir.join("host.pub")).unwrap();
        std::fs::write(dir.join("known"), format!("[127.0.0.1]:{port} {host}")).unwrap();
        std::fs::write(
            config,
            format!(
                "Host deneme\n  HostName 127.0.0.1\n  Port {port}\n  IdentityFile {d}/key\n  \
                 IdentitiesOnly yes\n  IdentityAgent none\n  UserKnownHostsFile {d}/known\n"
            ),
        )
        .unwrap();
        Self { dir: dir.into(), child: Self::run(dir) }
    }

    /// Sunucuyu başlatır.
    fn run(dir: &Path) -> std::process::Child {
        let c = std::process::Command::new("/usr/bin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(dir.join("sshd_config"))
            .stderr(std::fs::File::create(dir.join("log")).unwrap())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        c
    }

    /// Sunucuyu ve bütün oturumlarını öldürür.
    fn stop(&mut self) {
        let kids = |p: &str| {
            let o = std::process::Command::new("pgrep").args(["-P", p]).output().unwrap();
            let t = String::from_utf8_lossy(&o.stdout).into_owned();
            t.lines().map(String::from).collect::<Vec<_>>()
        };
        for a in kids(&self.child.id().to_string()) {
            let mut v = kids(&a);
            v.push(a);
            let _ = std::process::Command::new("kill").arg("-9").args(v).status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(target_os = "linux")]
impl Drop for Sshd {
    /// Uzakta açık kalan yont'u ve sunucuyu kapatır.
    fn drop(&mut self) {
        self.stop();
        let own = self.dir.display().to_string();
        let _ = std::process::Command::new("pkill").args(["-9", "-f", &own]).status();
    }
}

/// Uzakta yont: kopyalanır, buradan kullanılır; bağlantı kopunca kaydedilmemiş metin orada durur.
#[cfg(target_os = "linux")]
#[test]
fn remote_yont() {
    if !Path::new("/usr/bin/sshd").exists() {
        return;
    }
    let (d, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dir = d.path().canonicalize().unwrap();
    let mut server = Sshd::new(&dir, &home.path().join("ssh_config"));
    let (here, there) = (dir.join("burada"), dir.join("orada"));
    std::fs::create_dir(&here).unwrap();
    std::fs::create_dir(&there).unwrap();
    std::fs::write(here.join("yerel.txt"), "yerel\n").unwrap();
    std::fs::write(there.join("uzak.txt"), "uzak metin\n").unwrap();
    let mut y = start_in(home, &here, &["."], 100, 30);
    y.wait("yerel.txt");
    y.send("\x05SSH");
    y.wait("SSH'ye bağlan…");
    y.send("\r");
    y.wait("deneme");
    y.send("\r");
    y.wait("nasıl bağlanılsın?");
    y.send("\x1b[B\r");
    y.wait("✓ Bu klasörü aç");
    y.send(&format!("{}\r", there.display()));
    y.until("klasör", |t| t.lines().any(|l| l.contains("✓ Bu klasörü aç") && l.contains("orada")));
    y.send("\r");
    y.wait("üzerine yont kopyalansın mı?");
    y.send("\r");
    // Uzaktaki yont bu pencerede, kendi dosyalarıyla ve buradaki dille açılır.
    let end = Instant::now() + Duration::from_secs(60);
    while !(y.text().contains("uzak.txt") && y.text().contains("Görünüm")) {
        assert!(Instant::now() < end, "{}", y.text());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(y.text().lines().next().unwrap().contains("⇄ orada · deneme"), "{}", y.text());
    let bin = dir.join("ev/.cache/yont/bin");
    assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);
    y.send("\x10uzak.txt\r");
    y.wait("uzak metin");
    y.send("yeni ");
    y.wait("yeni uzak metin");

    // Alanlar arasında geçilir; uzaktaki olduğu gibi kalır.
    y.send("\x1be");
    y.until("yerel alan", |t| t.contains("yerel.txt") && !t.contains("yeni uzak"));
    y.send("\x1be");
    y.wait("yeni uzak metin");
    // Pencere boyu uzağa da gider.
    y.master.resize(PtySize { rows: 24, cols: 90, pixel_width: 0, pixel_height: 0 }).unwrap();
    let nz = |v| NonZeroU16::new(v).unwrap();
    y.screen.lock().unwrap().screen_mut().set_size(nz(24), nz(90));
    y.until("yeni boy", |t| t.lines().count() == 24 && t.lines().last().unwrap().contains(">_"));

    // Bağlantı kopar ve döner: kaydedilmemiş metin uzaktaki yont'ta durur.
    server.stop();
    y.wait("Bağlantı koptu");
    server.child = Sshd::run(&dir);
    let end = Instant::now() + Duration::from_secs(20);
    while !y.text().contains("yeni uzak metin") {
        assert!(Instant::now() < end, "{}", y.text());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(std::fs::read_to_string(there.join("uzak.txt")).unwrap(), "uzak metin\n");
    y.send("\x13");
    y.until("kayıt", |_| {
        std::fs::read_to_string(there.join("uzak.txt")).unwrap() == "yeni uzak metin\n"
    });
    // Uzaktaki yont kapanınca alan da kapanır, geride soket ve süreç kalmaz.
    y.send("\x1b[21~");
    y.until("kapandı", |t| t.contains("yerel.txt") && !t.contains("⇄"));
    let holds = || std::fs::read_dir(dir.join("ev/y/state/hold")).unwrap();
    assert_eq!(holds().count(), 0);
    // Yol ve program hatırlanır: ikinci bağlanışta soru yok. Alanı kapatırken uzaktaki de kapatılabilir.
    y.send("\x05SSH");
    y.wait("SSH'ye bağlan…");
    y.send("\r");
    y.wait("uzakta yont çalışır");
    y.send("\r");
    y.wait("✓ Bu klasörü aç");
    y.send(&format!("{}\r", there.display()));
    y.until("klasör", |t| t.lines().any(|l| l.contains("✓ Bu klasörü aç") && l.contains("orada")));
    y.send("\r");
    y.until("yeniden açıldı", |t| t.contains("⇄ orada · deneme") && t.contains("uzak.txt"));
    assert_eq!(holds().count(), 1);
    y.click("× ");
    y.wait("üzerindeki yont kapatılsın mı?");
    y.click("Onu da kapat");
    y.until("kapandı", |t| t.contains("yerel.txt") && !t.contains("⇄"));
    y.until("uzaktaki de kapandı", |_| holds().count() == 0);
    y.send("\x1b[21~");
    y.exit();
}
