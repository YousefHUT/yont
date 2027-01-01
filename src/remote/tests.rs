//! SSH testleri. Bağlananlar bu bilgisayarda, kendi anahtarı ve kapısıyla çalışan bir `sshd` açar;
//! kullanıcının `~/.ssh` klasörüne dokunulmaz. `sshd` ya da `sshfs` yoksa atlanırlar.

use super::*;
use std::sync::OnceLock;

/// Deneme sunucusunun ayar dosyası.
pub static CONFIG: OnceLock<PathBuf> = OnceLock::new();

/// Sunucuyu durduran test ötekilerin bağlantısını koparmasın; sunucuyu kullananlar sırayla çalışır.
pub static GATE: Mutex<()> = Mutex::new(());

/// Deneme sunucusu.
pub struct Server {
    /// Anahtarlar ve ayarlar.
    pub dir: PathBuf,
    /// Dinlenen kapı.
    pub port: u16,
    /// Sunucunun süreci.
    child: Mutex<std::process::Child>,
}

impl Server {
    /// Sunucuyu (yeniden) başlatır.
    fn start(dir: &Path) -> std::process::Child {
        let c = Command::new("/usr/bin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(dir.join("sshd_config"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join("sshd.log")).unwrap())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        c
    }

    /// Bütün bağlantıları koparır ve sunucuyu kapatır.
    pub fn stop(&self) {
        let mut c = self.child.lock().unwrap();
        // Oturum süreçleri ayrıdır; hepsi bu sunucunun çocuğudur.
        let id = c.id().to_string();
        let kids = Command::new("pgrep").args(["-P", &id]).output().unwrap();
        for p in String::from_utf8_lossy(&kids.stdout).lines() {
            let sub = Command::new("pgrep").args(["-P", p]).output().unwrap();
            let sub = String::from_utf8_lossy(&sub.stdout).into_owned();
            sub.lines().chain([p]).filter_map(|p| p.parse().ok()).for_each(kill);
        }
        let _ = c.kill();
        let _ = c.wait();
    }

    /// Kapatılan sunucuyu geri getirir.
    pub fn back(&self) {
        *self.child.lock().unwrap() = Self::start(&self.dir);
    }
}

/// Ortak deneme sunucusu; araçlar yoksa `None`. Sunucular: `deneme`, parolalı anahtarla `kilitli`.
pub fn server() -> Option<&'static Server> {
    /// Bir kez kurulur.
    static S: OnceLock<Option<Server>> = OnceLock::new();
    S.get_or_init(|| {
        let env = crate::run::Env::system();
        if !Path::new("/usr/bin/sshd").exists()
            || env.which("sshfs").is_none()
            || !Path::new("/dev/fuse").exists()
        {
            return None;
        }
        let dir = config::test_root().join("sshd");
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.display();
        for (n, pass) in [("host", ""), ("key", ""), ("locked", "gizli söz")] {
            let p = dir.join(n);
            let _ = std::fs::remove_file(&p);
            let args = ["-q", "-t", "ed25519", "-N", pass, "-f"];
            assert!(Command::new("ssh-keygen").args(args).arg(p).status().unwrap().success());
        }
        let keys = ["key.pub", "locked.pub"].map(|k| std::fs::read_to_string(dir.join(k)).unwrap());
        std::fs::write(dir.join("keys"), keys.concat()).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        std::fs::write(
            dir.join("sshd_config"),
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host\nAuthorizedKeysFile {d}/keys\n\
                 StrictModes no\nUsePAM no\nPasswordAuthentication no\nPidFile none\n\
                 Subsystem sftp internal-sftp\n"
            ),
        )
        .unwrap();
        let host = std::fs::read_to_string(dir.join("host.pub")).unwrap();
        let known = format!("[127.0.0.1]:{port} {host}[localhost]:{port} {host}");
        std::fs::write(dir.join("known"), known).unwrap();
        // Açık bağlantı adrese göre paylaşılır; kilitli sunucu onu kullanmasın diye adresi ayrı yazılır.
        let one = |n: &str, at: &str, key: &str| {
            format!(
                "Host {n}\n  HostName {at}\n  Port {port}\n  IdentityFile {d}/{key}\n  \
                 IdentitiesOnly yes\n  IdentityAgent none\n  UserKnownHostsFile {d}/known\n"
            )
        };
        let text = one("deneme", "127.0.0.1", "key") + &one("kilitli", "localhost", "locked");
        std::fs::write(dir.join("config"), text).unwrap();
        CONFIG.set(dir.join("config")).unwrap();
        let child = Mutex::new(Server::start(&dir));
        // Test süreci nasıl biterse bitsin sunucu ve bağlantıları da kapanır.
        let me = std::process::id();
        let text = format!(
            "while kill -0 {me} 2>/dev/null; do sleep 1; done; \
             pkill -f '{d}/sshd_config'; pkill -f 'ssh.*{d}/config'"
        );
        let mut c = Command::new("sh");
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        c.args(["-c", &text]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut p = c.spawn().unwrap();
        std::thread::spawn(move || p.wait());
        Some(Server { dir, port, child })
    })
    .as_ref()
}

/// Sunucuyla paylaşılan açık bağlantıyı kapatır; sonraki bağlanma yeniden oturum açar.
pub fn forget(host: &str) {
    let mut c = Command::new("ssh");
    let _ = c.args(options()).args(["-O", "exit", host]).stderr(Stdio::null()).status();
}

/// Örnek uzak proje.
fn project() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    for (p, s) in [
        ("src/ana dosya.py", "def selam():\n    return 'Işık'\n"),
        ("src/b.py", "from a import selam\nselam()\n"),
        ("target/x.py", "selam\n"),
        ("it's \\ tuhaf.txt", "selam\n"),
        (".gizli", "selam\n"),
        (".gitignore", "target\n"),
    ] {
        let p = t.path().join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }
    t
}

/// Tırnaklanan metin sh, bash, zsh ve fish'te aynen geri gelir.
#[cfg(unix)]
#[test]
fn quoting() {
    let all = ["a b", "it's", r"c:\d\'e", "$HOME `x` \"y\"", "", "*?[a]", "çğ\nsatır", r"\\"];
    for sh in ["sh", "bash", "zsh", "fish", "dash"] {
        if crate::run::Env::system().which(sh).is_none() {
            continue;
        }
        for x in all {
            // İç içe tırnaklama da bozulmaz: betik `sh -c` ile bir kez daha açılır.
            let inner = format!("printf %s {}", quote(x));
            let o = Command::new(sh)
                .args(["-c", &format!("exec sh -c {}", quote(&inner))])
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&o.stdout), x, "{sh}");
        }
    }
}

/// Yerel yol uzaktaki yolu taşır; sunucu adındaki özel harfler geri çözülür.
#[test]
fn paths() {
    for h in ["robot", "pi@10.0.0.2", "a/b%", ".gizli"] {
        let p = local(h, "/home/pi/iş klasörü");
        assert_eq!(parse(&p), Some((h.into(), "/home/pi/iş klasörü".into())));
        assert_eq!(parse(&local(h, "/")), Some((h.into(), "/".into())));
        assert_eq!(label(&p).unwrap(), format!("{h}:/home/pi/iş klasörü"));
    }
    assert!(parse(Path::new("/tmp/a")).is_none() && parse(&root().join(".use/x")).is_none());
    for (h, ok) in [("a", true), ("-oProxyCommand=x", false), ("a b", false), ("", false)] {
        assert_eq!(valid(h), ok, "{h}");
    }
}

/// Ayar dosyasındaki adlar okunur; desenler atlanır, `Include` izlenir.
#[test]
fn config_hosts() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("config.d")).unwrap();
    std::fs::write(
        d.path().join("config"),
        "Include config.d/*.conf\nHost a b *.x !c\n  User y\nhost=d\nHost -kötü\n",
    )
    .unwrap();
    std::fs::write(d.path().join("config.d/1.conf"), "Host iç\n").unwrap();
    std::fs::write(d.path().join("config.d/2.yok"), "Host yok\n").unwrap();
    let mut v = Vec::new();
    read_hosts(&d.path().join("config"), d.path(), 0, &mut v);
    assert_eq!(v, ["iç", "a", "b", "d"]);
}

/// Bağlanma, tanıma, klasör listesi; parolalı anahtar ve bilinmeyen sunucu soru ister.
#[test]
fn connects() {
    let Some(s) = server() else { return };
    let _turn = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let i = connect("deneme").unwrap();
    assert_eq!(i.home, config::home().to_string_lossy());
    assert!(i.tools.contains_key("git") && i.os == "Linux", "{i:?}");
    forget("kilitli");
    assert_eq!(connect("kilitli"), Err(Fail::Ask));
    let t = project();
    let dir = t.path().canonicalize().unwrap();
    let (full, subs) = folders("deneme", &dir.to_string_lossy()).unwrap();
    assert_eq!(
        (full.as_str(), subs),
        (&*dir.to_string_lossy(), vec!["src".into(), "target".into()])
    );
    assert!(folders("deneme", "~").unwrap().0 == i.home && folders("deneme", "/yok").is_err());
    let Err(Fail::Other(e)) = connect("deneme-yok.invalid") else { panic!() };
    assert!(!e.is_empty());
    assert!(s.port > 0);
}

/// Bağlanan klasörde dosya, Git, arama ve izleme uzaktan çalışır; kopunca bırakılır ve geri gelir.
#[test]
fn mounts_and_recovers() {
    let Some(s) = server() else { return };
    let _turn = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let t = project();
    let dir = t.path().canonicalize().unwrap();
    let git = |a: &[&str]| {
        let o = Command::new("git").arg("-C").arg(&dir).args(a).output().unwrap();
        assert!(o.status.success(), "{a:?}");
    };
    git(&["init", "-q", "-b", "ana"]);
    git(&["add", "-A"]);
    git(&["-c", "user.name=a", "-c", "user.email=a@b", "commit", "-qm", "ilk"]);
    connect("deneme").unwrap();
    let l = mount("deneme", &dir.to_string_lossy()).unwrap();
    let m = l.mount.clone();
    assert_eq!(l.far(&m.join("src/b.py")), dir.join("src/b.py").to_string_lossy());
    assert_eq!(
        l.text(&format!("python {}/src/b.py", m.display())),
        format!("python {}/src/b.py", dir.display())
    );
    // Yazılan dosya uzakta görünür; var olanın üstüne atomik yazılır.
    config::write_atomic(&m.join("src/b.py"), b"selam()\n").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("src/b.py")).unwrap(), "selam()\n");
    // Dışarıyı gösteren bağ yerel dosyaya götürmez.
    std::os::unix::fs::symlink("/etc/hostname", dir.join("bag")).unwrap();
    std::os::unix::fs::symlink(dir.join("src/b.py"), dir.join("ic")).unwrap();
    std::os::unix::fs::symlink("../ic", dir.join("src/yukari")).unwrap();
    std::thread::sleep(Duration::from_millis(2100));
    let real = |p: &str| l.resolve(&m.join(p));
    assert_eq!((real("bag"), real("src/b.py")), (None, Some(m.join("src/b.py"))));
    assert_eq!((real("ic"), real("src/yukari")), (real("src/b.py"), real("src/b.py")));
    std::fs::remove_file(dir.join("src/yukari")).unwrap();
    std::fs::remove_file(dir.join("bag")).unwrap();
    std::fs::remove_file(dir.join("ic")).unwrap();

    // Git uzakta çalışır, yollar yerele çevrilir; depo bağlanan klasörün üstünde olabilir.
    let st = crate::git::status(&m, 5).unwrap();
    assert_eq!((st.top.clone(), st.branch.as_str(), st.log.len()), (m.clone(), "ana", 1));
    assert_eq!(st.letters().get(&m.join("src/b.py")), Some(&'M'));
    crate::git::stage(&m, &["src/b.py"]).unwrap();
    crate::git::set_index(&m, "src/b.py", "ara\n").unwrap();
    assert_eq!(crate::git::index_text(&m, "src/b.py").unwrap(), "ara\n");
    assert_eq!(crate::git::head_text(&m, "it's \\ tuhaf.txt").unwrap(), "selam\n");

    // Docker uzaktaki makinede sorulur; aynı bilgisayar olduğu için yerel listeyle aynıdır.
    let docker = |far| crate::docker::Runner { prog: "docker".into(), far };
    if let Ok(here) = docker(None).snapshot(None) {
        let there = docker(Some(l.clone())).snapshot(Some(&m.join("compose.yaml"))).unwrap();
        assert_eq!(there.images, here.images);
        assert_eq!(there.projects[0].dir, dir.to_string_lossy());
    }
    assert!(crate::ports::list(Some(&l)).unwrap().iter().any(|p| p.port == s.port));

    // Liste yok sayılanları içermez; arama yerel aramayla aynı sonucu verir.
    let (tx, rx) = crate::test_channel();
    let cmd = watch(l.clone(), tx.clone());
    let next = |what: &str, secs: u64, f: &mut dyn FnMut(Msg) -> bool| {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if rx.recv_timeout(Duration::from_millis(100)).is_ok_and(&mut *f) {
                return;
            }
        }
        panic!("gelmedi: {what}");
    };
    let mut files = Arc::default();
    next("liste", 8, &mut |m| matches!(m, Msg::Files(f) if { files = f.clone(); true }));
    let want = [".gitignore", ".gizli", "it's \\ tuhaf.txt", "src/ana dosya.py", "src/b.py"];
    assert_eq!(*files, want);
    for q in [
        Query { text: "SELAM".into(), ..Default::default() },
        Query { text: r"sel\w+\(".into(), regex: true, case: true },
        Query { text: "ışık".into(), ..Default::default() },
    ] {
        let run = |root: PathBuf, far: bool| {
            let (tx, rx) = crate::test_channel();
            let g = Arc::new(AtomicU64::new(0));
            if far {
                search(l.clone(), files.clone(), q.clone(), g, tx);
            } else {
                crate::project::search(root, files.clone(), q.clone(), g, tx);
            }
            let Ok(Msg::Search { hits, done: true, .. }) = rx.recv_timeout(Duration::from_secs(8))
            else {
                panic!()
            };
            hits
        };
        let (a, b) = (run(dir.clone(), false), run(m.clone(), true));
        assert_eq!(a, b, "{q:?}");
        assert!(!a.is_empty() || q.text == "ışık", "{q:?}");
    }

    // Açık klasörlerin içeriği gelir; gizli ve yok sayılan işaretlidir.
    cmd.send(ProjectCmd::Dirs(vec![m.clone(), m.join("src")])).unwrap();
    cmd.send(ProjectCmd::Docs(vec![m.join("src/b.py")])).unwrap();
    let mut got = Listing::new();
    next(
        "klasörler",
        10,
        &mut |x| matches!(x, Msg::Dirs(d) if { got = d.clone(); got.len() == 2 }),
    );
    let e = |d: &Path, n: &str| got[d].iter().find(|e| e.name == n).cloned().unwrap();
    assert!(e(&m, "src").dir && !e(&m, "src").hidden && e(&m, "target").hidden);
    assert!(e(&m, ".gizli").hidden && !e(&m.join("src"), "ana dosya.py").dir);
    assert!(got[&m].iter().any(|e| e.name == "it's \\ tuhaf.txt"));
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(dir.join("src/b.py"), "başka\n").unwrap();
    std::fs::write(dir.join("src/yeni.py"), "x\n").unwrap();
    let (mut doc, mut new) = (false, false);
    next("değişim", 15, &mut |x| {
        match x {
            Msg::FsChanged(p) => doc |= p.contains(&m.join("src/b.py")),
            Msg::Files(f) => new |= f.contains(&"src/yeni.py".to_string()),
            _ => {}
        }
        doc && new
    });
    std::thread::sleep(Duration::from_millis(2100));
    assert_eq!(std::fs::read_to_string(m.join("src/b.py")).unwrap(), "başka\n");

    // Sunucu gidince bağ bırakılır, takılan okuma olmaz, yerel klasöre yazılamaz.
    s.stop();
    next("kopma", 25, &mut |x| matches!(x, Msg::Link(State::Down)));
    assert!(!l.up() && !mounted(&m));
    let start = Instant::now();
    assert!(std::fs::read(m.join("src/b.py")).is_err());
    assert!(config::write_atomic(&m.join("kayip"), b"x").is_err());
    assert!(start.elapsed() < Duration::from_secs(1));
    s.back();
    next("dönüş", 30, &mut |x| matches!(x, Msg::Link(State::Up)));
    assert_eq!(std::fs::read_to_string(m.join("src/b.py")).unwrap(), "başka\n");
    // Son sahip bırakınca bağ çözülür ve kayıt silinir.
    drop((cmd, l));
    FRESH.lock().unwrap().retain(|f| f.mount != m);
    let end = Instant::now() + Duration::from_secs(10);
    // Önce bağ, hemen ardından kaydı gider; ikisi de beklenir.
    while (mounted(&m) || users(&m).exists()) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!mounted(&m) && !users(&m).exists());
}

/// Eski yayın uzağa kopyalanmaz; kopyalanmış yont silinir, kullanıcının öteki dosyaları kalır.
#[test]
fn old_release() {
    let t = tempfile::tempdir().unwrap();
    let (old, new) = (t.path().join("old"), t.path().join("new"));
    std::fs::write(&old, "yont 0.7.1").unwrap();
    std::fs::write(&new, format!("\0\0{}\0", greeting())).unwrap();
    assert!(!knows_far(&old) && knows_far(&new) && !knows_far(&t.path().join("yok")));
    // Silme, başka bir ev klasöründe denenir.
    let c = t.path().join(".cache/yont");
    std::fs::create_dir_all(c.join("bin")).unwrap();
    for n in ["bin/yont-0.7.1", "bin/yont-0.8.0", "benim"] {
        std::fs::write(c.join(n), "").unwrap();
    }
    let sh = Command::new("sh").args(["-c", UNINSTALL]).env("HOME", t.path()).status().unwrap();
    assert!(sh.success() && !c.join("bin").exists() && c.join("benim").exists());
}

/// Boş kalan bağlama klasörleri silinir, içi dolu olan kalır.
#[test]
fn prunes_empty_folders() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("ssh");
    std::fs::create_dir_all(r.join("a/home/pi")).unwrap();
    std::fs::create_dir_all(r.join("b/x")).unwrap();
    std::fs::write(r.join("b/x/dosya"), "1").unwrap();
    prune(&r);
    assert!(!r.join("a").exists() && r.join("b/x/dosya").exists());
    assert!(mounted_in(Path::new("/")) && !mounted_in(t.path()));
}
