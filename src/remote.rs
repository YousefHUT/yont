//! SSH çalışma alanları: bağlantı, `sshfs` ile bağlama, uzaktan dosya listesi, arama ve komutlar.
//!
//! Uzak klasör `durum klasörü/ssh/<sunucu>/<uzaktaki tam yol>` altına bağlanır. Yerel yolun başı silinince
//! uzaktaki yol kalır; Git, terminal ve çalıştırma yolları böyle çevrilir.
//! Bağlantıyı sistemin `ssh` programı kurar; parola ve anahtar yont'tan geçmez.

use crate::project::{MAX_FILES, ProjectCmd, Query};
use crate::{Msg, Tx, config, s};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, Instant};

/// Sunucuya nasıl bağlanıldığı; her sunucu için hatırlanır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Klasör `sshfs` ile bağlanır, yont burada çalışır.
    Mount,
    /// yont uzaktaki makinede çalışır.
    Remote,
}

/// Uzaktaki makine hakkında ilk bağlanışta öğrenilenler.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Info {
    /// Kullanıcının ev klasörü.
    pub home: String,
    /// `uname -s` çıktısı.
    pub os: String,
    /// `uname -m` çıktısı.
    pub arch: String,
    /// Bulunan programlar ve yolları.
    pub tools: HashMap<String, PathBuf>,
}

/// Bağlantı neden kurulamadı.
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// Parola, anahtar parolası ya da sunucu onayı gerekiyor; kullanıcı terminalde yanıtlar.
    Ask,
    /// Başka bir neden.
    Other(String),
}

/// Bağlanmış uzak klasör. Son sahibi bırakınca bağ çözülür.
#[derive(Debug)]
pub struct Link {
    /// `~/.ssh/config` adı ya da `kullanıcı@adres`.
    pub host: String,
    /// Uzaktaki klasörün tam yolu.
    pub dir: String,
    /// Bağlandığı yerel klasör.
    pub mount: PathBuf,
    /// Makinenin bilgileri.
    pub info: Info,
    /// Bağlantı çalışıyor.
    up: AtomicBool,
}

/// Açık bağlar. Sahipleri çalışma alanlarıdır.
static LINKS: RwLock<Vec<Weak<Link>>> = RwLock::new(Vec::new());
/// Çalışma alanı açılana kadar elde tutulan yeni bağ.
static FRESH: Mutex<Vec<Arc<Link>>> = Mutex::new(Vec::new());
/// Bu çalışmada tanınmış makineler.
static KNOWN: Mutex<BTreeMap<String, Info>> = Mutex::new(BTreeMap::new());

/// Uzakta aranan programlar: çalıştırma seçeneklerinin kullandıkları.
const TOOLS: &str = "git rg cargo go python3 python node npm pnpm yarn bun deno make cmake ninja \
    gcc g++ cc clang gdb java gradle mvn dotnet ruby bundle php composer perl lua luajit julia \
    Rscript swift dart flutter zig bash sh docker podman colcon ros2 pio idf.py nasm ld qemu-arm \
    tsx ts-node";

/// Kabuğa verilen metni tırnaklar. `fish` tek tırnak içinde `\`'yı özel saydığı için o dışarıda yazılır.
pub fn quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+:@%=,".contains(c)) {
        return s.into();
    }
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out += r"'\''",
            '\\' => out += r"'\\'",
            c => out.push(c),
        }
    }
    out + "'"
}

/// Bağların durduğu klasör. Önbellekte değildir: onu temizleyen bir program bağlı klasörün içine
/// girip uzaktaki dosyaları silebilirdi.
fn root() -> PathBuf {
    // Testlerde klasör iş parçacığının adına bağlıdır; bağ ise bütün parçacıklarda aynı yerdedir.
    if cfg!(test) { config::test_root() } else { config::state_dir() }.join("ssh")
}

/// Kullanıcınınki yerine okunacak `ssh` ayar dosyası; denemelerde kullanılır.
fn own_config() -> Option<PathBuf> {
    #[cfg(all(test, unix))]
    if let Some(p) = tests::CONFIG.get() {
        return Some(p.clone());
    }
    std::env::var_os("YONT_SSH_CONFIG").map(PathBuf::from)
}

/// Adı klasör adı olarak yazar; yol ayıran ve gizli ad yapan karakterler kaçırılır.
fn folder(host: &str) -> String {
    let mut out = String::new();
    for (i, c) in host.chars().enumerate() {
        if c == '/' || c == '%' || c == '\\' || (i == 0 && c == '.') {
            out += &format!("%{:02x}", c as u32);
        } else {
            out.push(c);
        }
    }
    out
}

/// `folder` işinin tersi.
fn unfolder(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out += &rest[..i];
        let c = rest.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(c.map_or('%', char::from));
        rest = rest.get(i + if c.is_some() { 3 } else { 1 }..).unwrap_or("");
    }
    out + rest
}

/// Uzak klasörün bağlanacağı yerel yol.
pub fn local(host: &str, dir: &str) -> PathBuf {
    root().join(folder(host)).join(dir.trim_start_matches('/'))
}

/// Yerel yol bir bağın altındaysa sunucusu ve uzaktaki yolu; bağ açık olmasa da çözülür.
pub fn parse(p: &Path) -> Option<(String, String)> {
    let rest = p.strip_prefix(root()).ok()?;
    let mut it = rest.components();
    let host = it.next()?.as_os_str().to_str()?;
    // `.use` gibi kendi klasörlerimiz sunucu değildir.
    if host.starts_with('.') {
        return None;
    }
    Some((unfolder(host), format!("/{}", it.as_path().to_string_lossy())))
}

/// Listelerde görünen yazılış: `robot:/home/pi/proje`.
pub fn label(p: &Path) -> Option<String> {
    let (h, d) = parse(p)?;
    let home = KNOWN.lock().unwrap().get(&h).map(|i| i.home.clone()).unwrap_or_default();
    let short =
        d.strip_prefix(&home).filter(|r| !home.is_empty() && (r.is_empty() || r.starts_with('/')));
    Some(format!("{h}:{}", short.map_or(d.clone(), |r| format!("~{r}"))))
}

/// Yolun altında durduğu açık bağ.
pub fn at(p: &Path) -> Option<Arc<Link>> {
    // Yerel yollarda kilit bile alınmaz.
    let (host, dir) = parse(p)?;
    let all = LINKS.read().unwrap();
    let mine = |l: &Arc<Link>| l.host == host;
    let mut v: Vec<Arc<Link>> = all.iter().filter_map(Weak::upgrade).filter(mine).collect();
    // Aynı sunucuda iki klasör açıksa en yakını; deponun kökü bağın üstünde olabilir.
    let near = |l: &Arc<Link>| {
        let under = Path::new(&dir).starts_with(&l.dir);
        (under, if under { l.dir.len() } else { 0 })
    };
    v.sort_by_key(near);
    v.pop()
}

// ---- ssh ----

/// Bağlantının paylaşıldığı soketin klasörü. Soket yolu kısa olmak zorundadır.
fn sockets() -> PathBuf {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir());
    let own = run.unwrap_or_else(std::env::temp_dir);
    #[cfg(unix)]
    // SAFETY: `getuid` her zaman başarılıdır ve belleğe dokunmaz.
    let who = unsafe { libc::getuid() };
    #[cfg(not(unix))]
    let who = 0;
    let p = own.join(format!("yont-ssh-{who}"));
    let _ = std::fs::create_dir(&p);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700));
    }
    p
}

/// Ortak `ssh` seçenekleri. Yanıt vermeyen bağlantı 9 saniyede kopmuş sayılır.
fn options() -> Vec<String> {
    let mut v = Vec::new();
    // Denemelerde kullanıcının kendi ayarına dokunulmaz.
    if let Some(c) = own_config() {
        v.extend(["-F".into(), c.to_string_lossy().into_owned()]);
    }
    let mut o = vec!["ServerAliveInterval=3", "ServerAliveCountMax=3", "ConnectTimeout=10"]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
    // Windows'un `ssh`'ı bağlantı paylaşmaz.
    if cfg!(unix) {
        o.push(format!("ControlPath={}/%C", sockets().display()));
    }
    v.extend(o.into_iter().flat_map(|o| ["-o".into(), o]));
    v
}

/// Terminaldeki `ssh` yalnızca hatalarını yazsın; "bağlantı kapandı" satırı programın çıktısına karışmasın.
/// Satır başındaki `~` da programa gider; `ssh` onu kendi kaçış tuşu saymaz.
const QUIET: [&str; 4] = ["-o", "LogLevel=ERROR", "-e", "none"];

/// Bağlantıyı kurup arka planda açık bırakan komutun argümanları.
fn master(host: &str) -> Vec<String> {
    let mut v = options();
    if cfg!(unix) {
        let o = ["ControlMaster=auto", "ControlPersist=600"];
        v.extend(o.into_iter().flat_map(|o| ["-o".into(), o.into()]));
    }
    v.extend(["-T".into(), "--".into(), host.into(), "true".into()]);
    v
}

/// Kullanıcının terminalde yanıtlayacağı bağlanma komutu. Sorular terminale doğrudan yazılır;
/// hata metni dosyaya gider, çünkü arkada kalan bağlantı onu açık tutar.
pub fn login(host: &str) -> (String, PathBuf) {
    /// Aynı anda iki sunucuya bağlanılırsa dosyalar karışmaz.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let err = root().join(format!(".login-{}-{n}", std::process::id()));
    let _ = std::fs::create_dir_all(root());
    let args: Vec<String> = master(host).iter().map(|a| quote(a)).collect();
    (format!("ssh {} 2>{}", args.join(" "), quote(&err.to_string_lossy())), err)
}

/// Uzakta `sh` ile betik çalıştıran komut; parola sormaz.
fn far(host: &str, script: &str) -> Command {
    let mut c = Command::new("ssh");
    c.args(options()).args(["-o", "BatchMode=yes", "-T", "--", host]);
    c.arg(format!("exec sh -c {}", quote(script)));
    c.stdin(Stdio::null());
    c
}

/// Komutu en çok `limit` bekler; süresi dolanı kapatır. Yanıtsız bağlantı böyle anlaşılır.
fn wait(mut c: Command, input: Option<Vec<u8>>, limit: Duration) -> std::io::Result<Output> {
    if input.is_some() {
        c.stdin(Stdio::piped());
    }
    let mut p = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let (Some(mut i), Some(b)) = (p.stdin.take(), input) {
        std::thread::spawn(move || i.write_all(&b));
    }
    let id = p.id();
    let (tx, rx) = channel();
    std::thread::spawn(move || tx.send(p.wait_with_output()));
    match rx.recv_timeout(limit) {
        Ok(r) => r,
        Err(_) => {
            kill(id);
            Err(std::io::ErrorKind::TimedOut.into())
        }
    }
}

/// Süreci zorla kapatır.
fn kill(pid: u32) {
    #[cfg(unix)]
    // SAFETY: kimlik bizim başlattığımız bir sürecindir; çağrı yalnızca sinyal gönderir.
    unsafe {
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(not(unix))]
    let _ = Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output();
}

/// Süreç yaşıyor.
fn alive(pid: u32) -> bool {
    #[cfg(unix)]
    // SAFETY: 0 sinyali göndermez, yalnızca sürecin varlığına bakar.
    return unsafe { libc::kill(pid as i32, 0) } == 0;
    #[cfg(not(unix))]
    return pid == std::process::id();
}

/// Adres `ssh`'a seçenek gibi görünmemeli.
pub fn valid(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && !host.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// Hata, kullanıcının yanıtlayacağı bir soru yüzünden mi.
fn asks(err: &str) -> bool {
    [
        "Permission denied",
        "Host key verification failed",
        "passphrase",
        "authentication",
        "Authentication",
    ]
    .iter()
    .any(|m| err.contains(m))
}

/// `ssh` hatasının kullanıcıya gösterilecek satırı.
pub fn reason(err: &str) -> String {
    let own =
        |l: &&str| !l.trim().is_empty() && !l.starts_with("Warning:") && !l.starts_with("** ");
    let l = err.lines().rev().find(own).unwrap_or("").trim();
    if l.is_empty() { s!("bağlantı kurulamadı", "could not connect").into() } else { l.into() }
}

/// Soru sormadan bağlanır ve makineyi tanır.
pub fn connect(host: &str) -> Result<Info, Fail> {
    if !valid(host) {
        return Err(Fail::Other(s!("geçersiz adres", "invalid address").into()));
    }
    // Arkada kalan bağlantı borudan kopmaz; hata metni dosyadan okunur.
    let (_, log) = login(host);
    let err = std::fs::File::create(&log).map_err(|e| Fail::Other(e.to_string()))?;
    let mut c = Command::new("ssh");
    c.args(["-o", "BatchMode=yes"]).args(master(host));
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(err);
    let ok = c.status();
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    match ok {
        Ok(s) if s.success() => probe(host),
        Ok(_) if asks(&text) => Err(Fail::Ask),
        Ok(_) => Err(Fail::Other(reason(&text))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(Fail::Other(crate::tools::missing("ssh")))
        }
        Err(e) => Err(Fail::Other(e.to_string())),
    }
}

/// Makinenin sistemini, ev klasörünü ve programlarını öğrenir.
pub fn probe(host: &str) -> Result<Info, Fail> {
    if let Some(i) = KNOWN.lock().unwrap().get(host) {
        return Ok(i.clone());
    }
    // Programlar kullanıcının kendi kabuğunun yolunda aranır; kabuğun açılış yazıları işaretle atlanır.
    let find = format!("echo yont-tools; for t in {TOOLS}; do command -v $t; done; true");
    let script = format!(
        "echo yont-info; uname -s; uname -m; echo \"$HOME\"; exec \"${{SHELL:-/bin/sh}}\" -lc {}",
        quote(&format!("exec sh -c {}", quote(&find)))
    );
    let o = wait(far(host, &script), None, Duration::from_secs(20))
        .map_err(|e| Fail::Other(crate::document::io_text(&e)))?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let mut it = t.lines().skip_while(|l| *l != "yont-info").skip(1).map(String::from);
    let (Some(os), Some(arch), Some(home)) = (it.next(), it.next(), it.next()) else {
        let e = String::from_utf8_lossy(&o.stderr);
        return Err(Fail::Other(if e.trim().is_empty() {
            s!("sunucuda POSIX kabuğu yok", "the server has no POSIX shell").into()
        } else {
            reason(&e)
        }));
    };
    let tools = it
        .skip_while(|l| l != "yont-tools")
        .skip(1)
        .filter(|l| l.starts_with('/'))
        .filter_map(|l| Some((l.rsplit('/').next()?.to_string(), PathBuf::from(l))))
        .collect();
    let i = Info { home, os, arch, tools };
    KNOWN.lock().unwrap().insert(host.into(), i.clone());
    Ok(i)
}

/// `~/.ssh/config` içindeki adlar, yazıldığı sırayla. Desenler (`*`) atlanır.
pub fn hosts() -> Vec<String> {
    let own = own_config();
    let mut out = Vec::new();
    let base = config::home().join(".ssh");
    read_hosts(&own.unwrap_or_else(|| base.join("config")), &base, 0, &mut out);
    out
}

/// Ayar dosyasını ve `Include` ile eklediklerini okur.
fn read_hosts(p: &Path, base: &Path, depth: usize, out: &mut Vec<String>) {
    let Ok(t) = std::fs::read_to_string(p) else { return };
    for l in t.lines() {
        let l = l.trim().replacen('=', " ", 1);
        let mut w = l.split_whitespace();
        match w.next().map(str::to_lowercase).as_deref() {
            Some("host") => {
                let own = |h: &&str| !h.contains(['*', '?', '!']) && valid(h);
                for h in w.filter(own).map(|h| h.trim_matches('"').to_string()) {
                    if !out.contains(&h) {
                        out.push(h);
                    }
                }
            }
            Some("include") if depth < 4 => {
                for x in w {
                    let x = x.trim_matches('"');
                    let x = match x.strip_prefix("~/") {
                        Some(r) => config::home().join(r),
                        None => base.join(x),
                    };
                    // Yalnızca dosya adında `*` desteklenir; en yaygın kullanım `config.d/*`'dir.
                    let name = x.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let Some((a, z)) = name.split_once('*') else {
                        read_hosts(&x, base, depth + 1, out);
                        continue;
                    };
                    let dir = std::fs::read_dir(x.parent().unwrap_or(base)).into_iter().flatten();
                    let mut v: Vec<PathBuf> = dir.flatten().map(|e| e.path()).collect();
                    v.sort();
                    for p in v.into_iter().filter(|p| {
                        let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        n.len() >= a.len() + z.len() && n.starts_with(a) && n.ends_with(z)
                    }) {
                        read_hosts(&p, base, depth + 1, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Uzak klasörün alt klasörleri; `dir` boşsa ev klasörü. Klasörün tam yolu da döner.
pub fn folders(host: &str, dir: &str) -> Result<(String, Vec<String>), String> {
    let at = match dir.strip_prefix('~') {
        Some(r) => format!("\"$HOME\"{}", if r.is_empty() { String::new() } else { quote(r) }),
        None if dir.is_empty() => "\"$HOME\"".into(),
        None => quote(dir),
    };
    let script = format!("cd -- {at} && pwd -P && ls -1ApL 2>/dev/null; true");
    let o = wait(far(host, &script), None, Duration::from_secs(15))
        .map_err(|e| crate::document::io_text(&e))?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let mut it = t.lines();
    let Some(full) = it.next().filter(|l| l.starts_with('/')) else {
        return Err(reason(&String::from_utf8_lossy(&o.stderr)));
    };
    let mut v: Vec<String> = it
        .filter_map(|l| l.strip_suffix('/'))
        .filter(|n| !n.starts_with('.'))
        .map(String::from)
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    Ok((full.into(), v))
}

// ---- bağlama ----

/// Bağlama neden kullanılamıyor; kullanılabiliyorsa `None`.
pub fn no_mount() -> Option<String> {
    if cfg!(windows) || cfg!(target_os = "android") {
        return Some(
            s!("bu sistemde klasör bağlanamaz", "this system cannot mount folders").into(),
        );
    }
    crate::run::Env::system().which("sshfs").is_none().then(|| crate::tools::missing("sshfs"))
}

/// Sistemdeki bütün bağlama noktaları.
fn mounts() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        // `stat` kopmuş bağda takılır; çekirdeğin listesi takılmaz.
        let t = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        let plain = |s: &str| {
            let b = s.as_bytes();
            let (mut out, mut i) = (Vec::new(), 0);
            while i < b.len() {
                let oct = s.get(i + 1..i + 4).filter(|_| b[i] == b'\\');
                match oct.and_then(|o| u8::from_str_radix(o, 8).ok()) {
                    Some(c) => {
                        out.push(c);
                        i += 4;
                    }
                    None => {
                        out.push(b[i]);
                        i += 1;
                    }
                }
            }
            PathBuf::from(String::from_utf8_lossy(&out).into_owned())
        };
        t.lines().filter_map(|l| l.split(' ').nth(1)).map(plain).collect()
    }
    #[cfg(not(target_os = "linux"))]
    {
        // `kaynak on /yol (seçenekler)`
        let Ok(o) = Command::new("mount").output() else { return Vec::new() };
        let t = String::from_utf8_lossy(&o.stdout);
        let path = |l: &str| Some(PathBuf::from(l.split_once(" on ")?.1.rsplit_once(" (")?.0));
        t.lines().filter_map(path).collect()
    }
}

/// Yol bir bağlama noktası.
pub(crate) fn mounted(p: &Path) -> bool {
    mounts().iter().any(|m| m == p)
}

/// Yolun kendisinde ya da altında bağlı bir klasör var.
pub(crate) fn mounted_in(p: &Path) -> bool {
    let real = p.canonicalize().unwrap_or_else(|_| p.into());
    mounts().iter().any(|m| m.starts_with(p) || m.starts_with(&real))
}

/// Çözülmüş bağlardan kalan boş klasörleri siler; bağlı olana ve içi dolu olana dokunmaz.
pub(crate) fn forget_folders() {
    // Testlerde bu klasör bütün testlerindir.
    if !cfg!(test) {
        sweep();
        prune(&root());
    }
}

/// Klasörü yalnızca içi boşsa, altındakilerden başlayarak siler.
fn prune(p: &Path) {
    if mounted(p) {
        return;
    }
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            prune(&e.path());
        }
    }
    let _ = std::fs::remove_dir(p);
}

/// Bağı çözer. `force` kullanımda olan ya da yanıt vermeyen bağı da bırakır.
fn unmount(p: &Path, force: bool) {
    let run = |c: &str, a: &[&str]| {
        Command::new(c).args(a).arg(p).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    };
    let flag = if force { "-uz" } else { "-u" };
    if cfg!(target_os = "linux") {
        let _ = run("fusermount3", &[flag]) || run("fusermount", &[flag]);
    } else {
        let _ = run("umount", if force { &["-f"] } else { &[] });
    }
    lock(p, true);
}

/// Bağlı değilken klasöre yazılmasını engeller: kopunca kaydedilen dosya yerel diskte kaybolmasın.
fn lock(p: &Path, on: bool) {
    #[cfg(unix)]
    if !on || !mounted(p) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if on { 0o500 } else { 0o700 };
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (p, on);
}

/// Bağın kullanıcılarının yazıldığı klasör: her yont penceresi bir dosyadır.
fn users(mount: &Path) -> PathBuf {
    root().join(".use").join(format!("{:016x}", config::hash(mount.as_os_str().as_encoded_bytes())))
}

/// Bağı kullanan, hâlâ açık başka yont var.
fn shared(mount: &Path) -> bool {
    let me = std::process::id();
    let pid = |e: std::fs::DirEntry| e.file_name().to_str()?.parse::<u32>().ok();
    let all = std::fs::read_dir(users(mount)).into_iter().flatten().flatten();
    all.filter_map(pid).any(|p| p != me && alive(p))
}

/// Çökmüş yont'lardan kalan bağları çözer.
pub fn sweep() {
    for d in std::fs::read_dir(root().join(".use")).into_iter().flatten().flatten() {
        let Ok(m) = std::fs::read_to_string(d.path().join("mount")) else { continue };
        let m = PathBuf::from(m);
        if !shared(&m) {
            if mounted(&m) {
                unmount(&m, true);
            }
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
}

/// `sshfs`'i başlatır ve bağ hazır olana kadar bekler.
fn attach(host: &str, dir: &str, mount: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| crate::document::io_text(&e);
    std::fs::create_dir_all(mount).map_err(io)?;
    if mounted(mount) {
        if shared(mount) {
            return Ok(());
        }
        unmount(mount, true);
    }
    lock(mount, false);
    // Seçenekler virgülle, komut boşlukla ayrılır; ikisi de kaçırılır.
    let esc = |a: &String| a.replace('\\', r"\\").replace(',', r"\,").replace(' ', r"\ ");
    let ssh: Vec<String> =
        options().iter().chain(&["-o".into(), "BatchMode=yes".into()]).map(esc).collect();
    let mut o = format!(
        "ssh_command=ssh {},transform_symlinks,dcache_timeout=2,idmap=user,auto_cache",
        ssh.join(" ")
    );
    if cfg!(target_os = "macos") {
        o += ",volname=yont";
    }
    let log = users(mount).with_extension("log");
    let _ = std::fs::create_dir_all(users(mount));
    let err = std::fs::File::create(&log).map_err(io)?;
    let mut c = Command::new("sshfs");
    c.arg(format!("{host}:{dir}")).arg(mount).args(["-f", "-o", &o]);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(err);
    #[cfg(unix)]
    {
        // Terminaldeki Ctrl+C bağı düşürmesin.
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let mut p = c.spawn().map_err(io)?;
    let _ = std::fs::write(users(mount).join("pid"), p.id().to_string());
    let _ = std::fs::write(users(mount).join("mount"), mount.to_string_lossy().as_bytes());
    let end = Instant::now() + Duration::from_secs(20);
    let r = loop {
        if mounted(mount) {
            break Ok(());
        }
        if let Ok(Some(_)) = p.try_wait() {
            break Err(reason(&std::fs::read_to_string(&log).unwrap_or_default()));
        }
        if Instant::now() > end {
            kill(p.id());
            break Err(s!("bağlama zaman aşımına uğradı", "mounting timed out").into());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let _ = std::fs::remove_file(&log);
    // Biten `sshfs` yetim süreç olarak kalmasın.
    std::thread::spawn(move || p.wait());
    if r.is_err() {
        lock(mount, true);
    }
    r
}

/// Bu yont beklenmedik biçimde biterse (pencerenin kapatılması, çökme) bağı çözen küçük bekçi.
/// yont bağı kendisi bıraktığında kaydını siler, bekçi de biter.
fn guard(mount: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let free = if cfg!(target_os = "linux") {
            "fusermount3 -uz \"$m\" || fusermount -uz \"$m\""
        } else {
            "umount -f \"$m\""
        };
        let script = format!(
            "me=$1 u=$2 m=$3; while [ -e \"$u/$me\" ] && kill -0 $me; do sleep 2; done; \
             [ -e \"$u/$me\" ] || exit 0; rm -f \"$u/$me\"; \
             for p in \"$u\"/*; do p=${{p##*/}}; case $p in *[!0-9]*) ;; *) kill -0 $p && exit 0;; esac; done; \
             {free}; chmod 500 \"$m\"; rm -rf \"$u\""
        );
        let mut c = Command::new("sh");
        c.args(["-c", &script, "yont-bekci", &std::process::id().to_string()]);
        c.arg(users(mount)).arg(mount).process_group(0);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Ok(mut p) = c.spawn() {
            std::thread::spawn(move || p.wait());
        }
    }
    #[cfg(not(unix))]
    let _ = mount;
}

/// Uzak klasörü bağlar. Açıksa var olan bağ kullanılır.
pub fn mount(host: &str, dir: &str) -> Result<Arc<Link>, String> {
    if let Some(e) = no_mount() {
        return Err(e);
    }
    let info = probe(host).map_err(|e| match e {
        Fail::Ask => s!("oturum açılmadı", "not signed in").to_string(),
        Fail::Other(e) => e,
    })?;
    let dir = folders(host, dir)?.0;
    let at = local(host, &dir);
    let open = LINKS.read().unwrap().iter().filter_map(Weak::upgrade).find(|l| l.mount == at);
    if let Some(l) = open {
        return Ok(l);
    }
    attach(host, &dir, &at)?;
    let _ = std::fs::write(users(&at).join(std::process::id().to_string()), "");
    guard(&at);
    OPEN.lock().unwrap().push(at.clone());
    let l = Arc::new(Link { host: host.into(), dir, mount: at, info, up: AtomicBool::new(true) });
    let mut all = LINKS.write().unwrap();
    all.retain(|l| l.strong_count() > 0);
    all.push(Arc::downgrade(&l));
    FRESH.lock().unwrap().push(l.clone());
    Ok(l)
}

/// Çalışma alanı bağın sahibi olur.
pub fn take(root: &Path) -> Option<Arc<Link>> {
    let l = at(root).filter(|l| l.mount == root);
    FRESH.lock().unwrap().retain(|f| f.mount != root);
    l
}

impl Drop for Link {
    /// Son çalışma alanı kapandı.
    fn drop(&mut self) {
        release(&self.mount);
    }
}

/// Bu yont'un bağladığı klasörler.
static OPEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Bağı bırakır; başka yont kullanmıyorsa çözer. İkinci çağrı bir şey yapmaz.
fn release(mount: &Path) {
    let mut open = OPEN.lock().unwrap();
    let Some(i) = open.iter().position(|p| p == mount) else { return };
    open.remove(i);
    let _ = std::fs::remove_file(users(mount).join(std::process::id().to_string()));
    if shared(mount) {
        return;
    }
    if mounted(mount) {
        unmount(mount, false);
        if mounted(mount) {
            unmount(mount, true);
        }
    }
    let _ = std::fs::remove_dir_all(users(mount));
}

/// Program kapanırken kalan bağları çözer; arka plandaki iş bir bağı o an tutuyor olabilir.
pub fn close() {
    let all = OPEN.lock().unwrap().clone();
    all.iter().for_each(|p| release(p));
}

impl Link {
    /// Bağlantı çalışıyor.
    pub fn up(&self) -> bool {
        self.up.load(Ordering::Relaxed)
    }

    /// Yerel yolun uzaktaki karşılığı.
    pub fn far(&self, p: &Path) -> String {
        parse(p).map_or_else(|| self.dir.clone(), |x| x.1)
    }

    /// Komut metnindeki yerel yolları uzaktakilere çevirir.
    pub fn text(&self, s: &str) -> String {
        s.replace(&*root().join(folder(&self.host)).to_string_lossy(), "")
    }

    /// Uzaktaki yolun yerel karşılığı.
    pub fn near(&self, p: &str) -> PathBuf {
        local(&self.host, p)
    }

    /// Uzakta `sh` betiği çalıştıran komut.
    pub fn sh(&self, script: &str) -> Command {
        far(&self.host, script)
    }

    /// Uzakta `git` çalıştırır; yolları çağıran verir.
    pub fn git(&self, dir: &Path, args: &[&str]) -> Command {
        let a: Vec<String> = args.iter().map(|a| quote(a)).collect();
        self.sh(&format!(
            "export GIT_TERMINAL_PROMPT=0 GIT_OPTIONAL_LOCKS=0 LC_ALL=C.UTF-8 \
             GIT_SSH_COMMAND=\"${{GIT_SSH_COMMAND:-ssh -oBatchMode=yes}}\"; exec git -C {} {}",
            quote(&self.far(dir)),
            a.join(" ")
        ))
    }

    /// Uzaktaki kabuğu terminalde açan `ssh` argümanları; `cmd` varsa yalnızca onu çalıştırır.
    pub fn shell(&self, dir: &Path, cmd: Option<&str>) -> Vec<String> {
        let what = match cmd {
            // Kullanıcının kabuğu kendi ayarlarıyla açılır: `cargo` gibi araçların yolu orada yazar.
            Some(c) => format!("-lc {}", quote(&self.text(c))),
            None => "-l".into(),
        };
        let script = format!(
            "cd -- {} 2>/dev/null; export COLORTERM=truecolor; exec \"${{SHELL:-/bin/sh}}\" {what}",
            quote(&self.far(dir))
        );
        let mut v = options();
        v.extend(QUIET.iter().chain(&["-t", "--", &self.host]).map(|a| a.to_string()));
        v.push(format!("exec sh -c {}", quote(&script)));
        v
    }

    /// Dosyanın şu anki içeriği; yoksa `None`. Bağın önbelleği birkaç saniye eski kalabildiği için
    /// üstüne yazmadan önce buna bakılır.
    pub fn cat(&self, p: &Path) -> std::io::Result<Option<Vec<u8>>> {
        let f = quote(&self.far(p));
        let c = self.sh(&format!("[ -e {f} ] || exit 44; exec cat -- {f}"));
        let o = wait(c, None, Duration::from_secs(60))?;
        match o.status.code() {
            Some(0) => Ok(Some(o.stdout)),
            Some(44) => Ok(None),
            _ => Err(std::io::Error::other(reason(&String::from_utf8_lossy(&o.stderr)))),
        }
    }

    /// Dosyanın bağlar (symlink) çözülmüş yolu; klasörün dışını gösteriyorsa `None`. Bağ burada izlenirse
    /// bu bilgisayardaki aynı adlı dosya açılabilirdi, o yüzden uzakta çözülür.
    pub fn resolve(&self, p: &Path) -> Option<PathBuf> {
        let rest = p.strip_prefix(&self.mount).ok()?;
        let mut at = self.mount.clone();
        let link = rest.components().any(|c| {
            at.push(c);
            at.symlink_metadata().is_ok_and(|m| m.is_symlink())
        });
        if !link {
            return Some(p.into());
        }
        let c = self.sh(&format!("readlink -f -- {}", quote(&self.far(p))));
        let o = wait(c, None, Duration::from_secs(8)).ok()?;
        let t = String::from_utf8_lossy(&o.stdout);
        let real = t.trim_end_matches('\n');
        let inside = Path::new(real).starts_with(&self.dir);
        inside.then(|| self.near(real))
    }

    /// Yanıt vermeyen bağı hemen bırakır: takılmış okumalar hata alıp döner.
    fn drop_mount(&self) {
        self.up.store(false, Ordering::Relaxed);
        let pid = std::fs::read_to_string(users(&self.mount).join("pid")).ok();
        unmount(&self.mount, true);
        if let Some(p) = pid.and_then(|p| p.trim().parse().ok()) {
            kill(p);
        }
        lock(&self.mount, true);
    }

    /// Kopmuş bağlantıyı yeniden kurar.
    fn revive(&self) -> Result<(), Fail> {
        connect(&self.host)?;
        attach(&self.host, &self.dir, &self.mount).map_err(Fail::Other)?;
        let _ = std::fs::write(users(&self.mount).join(std::process::id().to_string()), "");
        self.up.store(true, Ordering::Relaxed);
        Ok(())
    }
}

// ---- uzakta yont ----

/// Uzakta çalışacak yont'un durumu.
#[derive(Debug, Clone, PartialEq)]
pub enum Ready {
    /// Hazır; programın yolu.
    Yes(String),
    /// Bu bilgisayardaki dosya kopyalanacak: boyutu (MB).
    Copy(u64),
    /// Uygun dosya GitHub'daki yayından alınacak: adı.
    Download(&'static str),
}

/// Kopyalanan programın uzaktaki yolu.
fn place() -> String {
    format!(".cache/yont/bin/yont-{}", env!("CARGO_PKG_VERSION"))
}

/// Uzaktaki programın bu yont'la konuşabildiğini gösteren satır.
pub fn greeting() -> String {
    #[cfg(unix)]
    let n = crate::hold::VERSION;
    #[cfg(not(unix))]
    let n = 1;
    format!("yont-far {n} {}", env!("CARGO_PKG_VERSION"))
}

/// Makineye uyan yayın dosyası.
fn asset(i: &Info) -> Option<&'static str> {
    Some(match (i.os.as_str(), i.arch.as_str()) {
        ("Linux", "x86_64") => "yont-linux-x86_64.tar.gz",
        ("Linux", "aarch64" | "arm64") => "yont-linux-aarch64.tar.gz",
        ("Darwin", "arm64") => "yont-macos-arm64.tar.gz",
        ("Darwin", "x86_64") => "yont-macos-x86_64.tar.gz",
        _ => return None,
    })
}

/// Bu bilgisayarın kendi programı uzakta da çalışabilir.
fn same_kind(i: &Info) -> bool {
    let os = if cfg!(target_os = "macos") { "Darwin" } else { "Linux" };
    let arch = if i.arch == "arm64" { "aarch64" } else { &i.arch };
    cfg!(any(target_os = "linux", target_os = "macos"))
        && i.os == os
        && arch == std::env::consts::ARCH
}

/// Uzakta uygun bir yont var mı, yoksa nereden gelecek.
pub fn ready(host: &str) -> Result<Ready, String> {
    let other = |e: Fail| match e {
        Fail::Ask => s!("oturum açılmadı", "not signed in").to_string(),
        Fail::Other(e) => e,
    };
    let info = probe(host).map_err(other)?;
    if let Some(p) = installed(host)? {
        return Ok(Ready::Yes(p));
    }
    if same_kind(&info)
        && let Ok(m) = std::env::current_exe().and_then(|p| p.metadata())
    {
        return Ok(Ready::Copy(m.len() >> 20));
    }
    asset(&info).map(Ready::Download).ok_or_else(|| {
        crate::f!("{} {} için yont yok", "there is no Yont for {} {}", info.os, info.arch)
    })
}

/// Uzaktaki, bu sürümle konuşabilen yont'un yolu.
fn installed(host: &str) -> Result<Option<String>, String> {
    let script = format!(
        "for p in \"$HOME/{}\" \"$(command -v yont)\"; do \
         [ -x \"$p\" ] && [ \"$(\"$p\" --far-version 2>/dev/null)\" = {} ] && echo \"P$p\" && break; done; true",
        place(),
        quote(&greeting())
    );
    let o = wait(far(host, &script), None, Duration::from_secs(20))
        .map_err(|e| crate::document::io_text(&e))?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    Ok(t.lines().find_map(|l| l.strip_prefix('P')).map(String::from))
}

/// yont'u uzağa kopyalar ve çalıştığını denetler; yolunu döndürür. `how` `ready` işinin yanıtıdır.
pub fn install(host: &str, how: &Ready) -> Result<String, String> {
    let io = |e: std::io::Error| crate::document::io_text(&e);
    // Geçici klasör iş bitince silinir.
    let tmp = root().join(format!(".get-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(io)?;
    let r = (|| {
        let exe = match how {
            Ready::Yes(p) => return Ok(p.clone()),
            Ready::Copy(_) => std::env::current_exe().map_err(io)?,
            Ready::Download(name) => crate::fetch::release(name, &tmp)?,
        };
        // Uzak bağlantıyı tanımayan eski yayın karşıya boşuna kopyalanmaz.
        if matches!(how, Ready::Download(_)) && !knows_far(&exe) {
            return Err(s!(
                "GitHub'daki yont sürümü uzakta çalışmayı henüz bilmiyor",
                "The Yont release on GitHub cannot run remotely yet"
            )
            .into());
        }
        let to = place();
        let script = format!(
            "cd && umask 077 && mkdir -p .cache/yont/bin && cat > {to}.tmp && chmod 700 {to}.tmp && mv -f {to}.tmp {to}"
        );
        let mut c = far(host, &script);
        c.stdin(std::fs::File::open(&exe).map_err(io)?);
        let o = wait(c, None, Duration::from_secs(600)).map_err(io)?;
        if !o.status.success() {
            return Err(reason(&String::from_utf8_lossy(&o.stderr)));
        }
        if let Some(p) = installed(host)? {
            return Ok(p);
        }
        let _ = uninstall(host);
        Err(s!("kopyalanan yont orada çalışmadı", "the copied Yont did not run there").into())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// Program uzakta çalışabilen bir yont: karşılama satırı içindedir.
fn knows_far(exe: &Path) -> bool {
    let key = b"yont-far ";
    std::fs::read(exe).is_ok_and(|b| b.windows(key.len()).any(|w| w == key))
}

/// Kopyalanmış yont'ları silen komut; klasörler yalnızca boş kaldıysa silinir.
const UNINSTALL: &str =
    "cd && rm -f .cache/yont/bin/yont-*; rmdir .cache/yont/bin .cache/yont 2>/dev/null; true";

/// Uzağa kopyalanmış yont'ları siler; kullanıcının kendi kurduğuna dokunmaz.
pub fn uninstall(host: &str) -> Result<(), String> {
    let o = wait(far(host, UNINSTALL), None, Duration::from_secs(20))
        .map_err(|e| crate::document::io_text(&e))?;
    if o.status.success() { Ok(()) } else { Err(reason(&String::from_utf8_lossy(&o.stderr))) }
}

/// Makineye uyan yayın dosyası: buradan kopyalanan program orada açılmadıysa denenir.
pub fn published(host: &str) -> Option<Ready> {
    let info = KNOWN.lock().unwrap().get(host).cloned()?;
    asset(&info).map(Ready::Download)
}

/// Uzakta hiç ayar yoksa buradaki ayarları, temaları, dil paketlerini ve notları götürür.
pub fn send_settings(host: &str, text: &str) {
    let tmp = root().join(format!(".cfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    if std::fs::create_dir_all(&tmp).is_err()
        || std::fs::write(tmp.join("config.toml"), text).is_err()
    {
        return;
    }
    let own = [crate::theme::dir(), crate::packs::dir(), crate::notes::dir()];
    for (d, from) in ["themes", "languages", "notes"].into_iter().zip(own) {
        let all = std::fs::read_dir(from).into_iter().flatten().flatten();
        for e in all.filter(|e| e.path().is_file()) {
            let _ = std::fs::create_dir_all(tmp.join(d));
            let _ = std::fs::copy(e.path(), tmp.join(d).join(e.file_name()));
        }
    }
    let tar = Command::new("tar").arg("-C").arg(&tmp).args(["-cf", "-", "."]).output();
    let _ = std::fs::remove_dir_all(&tmp);
    if let Ok(o) = tar.map(|o| o.stdout) {
        let script = "d=\"${XDG_CONFIG_HOME:-$HOME/.config}/yont\"; \
                      [ -n \"$YONT_HOME\" ] && d=\"$YONT_HOME/config\"; [ -e \"$d/config.toml\" ] && exit 0; \
                      mkdir -p \"$d\" && tar -C \"$d\" -xf -";
        let _ = wait(far(host, script), Some(o), Duration::from_secs(30));
    }
}

/// Uzaktaki yont'un ekranını bu terminale bağlayan `ssh` argümanları.
pub fn view(host: &str, bin: &str, dir: &str) -> Vec<String> {
    let script = format!("exec {} --far-attach {}", quote(bin), quote(dir));
    let mut v = options();
    v.extend(QUIET.iter().chain(&["-t", "--", host]).map(|a| a.to_string()));
    v.push(format!("exec sh -c {}", quote(&script)));
    v
}

/// Uzaktaki yont'u kapatır.
pub fn stop(host: &str, bin: &str, dir: &str) {
    let c = far(host, &format!("{} --far-stop {}", quote(bin), quote(dir)));
    let _ = wait(c, None, Duration::from_secs(10));
}

// ---- liste ve izleme ----

/// Klasördeki bir girdi.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Adı.
    pub name: String,
    /// Klasör.
    pub dir: bool,
    /// Gizli ya da Git'in yok saydığı.
    pub hidden: bool,
}

/// Uzak klasörlerin içerikleri, yerel yollarıyla.
pub type Listing = HashMap<PathBuf, Vec<Entry>>;

/// Bağlantının durumu.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Çalışıyor.
    Up,
    /// Koptu, yeniden deneniyor.
    Down,
    /// Yeniden bağlanmak için kullanıcının yanıtı gerekiyor.
    Ask,
}

/// Uzaktan alınan dosya listesi ve yok sayılanlar.
fn scan(l: &Link) -> Result<(Vec<String>, HashSet<String>), String> {
    let prune =
        "-name .git -o -name node_modules -o -name target -o -name .venv -o -name __pycache__";
    // Ev klasörü ve `/` taranmaz; yalnızca en üstteki dosyalar listelenir.
    let list = if l.dir == l.info.home || l.dir == "/" {
        "find . -maxdepth 1 -type f -print0".to_string()
    } else {
        format!(
            "if git rev-parse --git-dir >/dev/null 2>&1; then git ls-files -z -co --exclude-standard; \
             printf '\\0\\0'; git ls-files -z -oi --exclude-standard --directory; \
             else find . \\( {prune} \\) -prune -o -type f -print0; fi"
        )
    };
    let script = format!("cd -- {} && {{ {list}; }} 2>/dev/null | head -c 40000000", quote(&l.dir));
    let o = wait(l.sh(&script), None, Duration::from_secs(60))
        .map_err(|e| crate::document::io_text(&e))?;
    if o.status.code() == Some(255) {
        return Err(reason(&String::from_utf8_lossy(&o.stderr)));
    }
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let (a, b) = t.split_once("\0\0\0").or_else(|| t.split_once("\0\0")).unwrap_or((&t, ""));
    let split = |s: &str| -> Vec<String> {
        let own = |p: &str| p.strip_prefix("./").unwrap_or(p).to_string();
        s.split('\0').filter(|p| !p.is_empty()).map(own).collect()
    };
    let mut files = split(a);
    files.sort();
    files.dedup();
    files.truncate(MAX_FILES);
    let ignored = split(b).into_iter().map(|p| p.trim_end_matches('/').to_string()).collect();
    Ok((files, ignored))
}

/// Klasörlerin içeriği ve izlenen dosyaların durumu tek bağlantıda okunur.
fn look(
    l: &Link,
    dirs: &[PathBuf],
    docs: &[PathBuf],
    ignored: &HashSet<String>,
) -> Result<(Listing, HashMap<PathBuf, String>), String> {
    let list = |v: &[PathBuf]| v.iter().map(|p| quote(&l.far(p))).collect::<Vec<_>>().join(" ");
    let (dirs, docs, top) = (list(dirs), list(docs), quote(&l.dir));
    // `stat`'ın yazımı GNU, BusyBox ve BSD'de ayrıdır. Son iki dakikada değişenler de bildirilir.
    let depth = if l.dir == l.info.home || l.dir == "/" { "-maxdepth 1" } else { "" };
    let script = format!(
        r#"st() {{
  [ $# -gt 0 ] || return 0
  stat -c 'S%Y %s %n' -- "$@" 2>/dev/null || stat -f 'S%m %z %N' -- "$@" 2>/dev/null
}}
for d in {dirs}; do
  printf 'D%s\n' "$d"
  ls -1ApL -- "$d" 2>/dev/null | sed 's/^/E/'
done
for f in {docs} {top}/.git/index {top}/.git/HEAD; do st "$f"; done
find {top} {depth} \( -name .git -o -name node_modules -o -name target -o -name .venv \) -prune \
  -o -type f -mmin -2 -print 2>/dev/null | head -n 200 | while IFS= read -r f; do st "$f"; done
echo Z"#
    );
    let o = wait(l.sh(&script), None, Duration::from_secs(12))
        .map_err(|e| crate::document::io_text(&e))?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    if !t.ends_with("Z\n") {
        return Err(reason(&String::from_utf8_lossy(&o.stderr)));
    }
    let (mut out, mut stats) = (Listing::new(), HashMap::new());
    let mut at: Option<PathBuf> = None;
    for line in t.lines() {
        let Some(rest) = line.get(1..) else { continue };
        match line.as_bytes()[0] {
            b'D' => {
                let p = l.near(rest);
                out.insert(p.clone(), Vec::new());
                at = Some(p);
            }
            b'E' => {
                let Some(d) = &at else { continue };
                let (name, dir) = rest.strip_suffix('/').map_or((rest, false), |n| (n, true));
                if name == ".git" {
                    continue;
                }
                let full = d.join(name);
                let rel = full.strip_prefix(&l.mount).map(|r| r.to_string_lossy().into_owned());
                let hidden = name.starts_with('.')
                    || rel.is_ok_and(|r| {
                        // Yok sayılan klasörün içindekiler de yok sayılır.
                        Path::new(&r).ancestors().any(|a| ignored.contains(&*a.to_string_lossy()))
                    });
                out.get_mut(d).expect("klasör").push(Entry { name: name.into(), dir, hidden });
            }
            b'S' => {
                let mut w = rest.splitn(3, ' ');
                if let (Some(m), Some(n), Some(p)) = (w.next(), w.next(), w.next()) {
                    stats.insert(l.near(p), format!("{m} {n}"));
                }
            }
            _ => {}
        }
    }
    Ok((out, stats))
}

/// Yoklamalar ve yeniden bağlanma denemeleri arasındaki en kısa süre; testlerde beklememek için kısadır.
const TICK: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 4000 });

/// Uzak alanı izler: dosyaları listeler, açık dosya ve klasörlerin değişimini bildirir, kopunca yeniden bağlanır.
pub fn watch(l: Arc<Link>, out: Tx) -> Sender<ProjectCmd> {
    let (tx, rx) = channel::<ProjectCmd>();
    // İş parçacığı bağın sahibi değildir; alan kapanınca bağ çözülebilsin.
    let link = Arc::downgrade(&l);
    drop(l);
    std::thread::Builder::new()
        .name("remote".into())
        .spawn(move || {
            let (mut dirs, mut docs): (Vec<PathBuf>, Vec<PathBuf>) = (Vec::new(), Vec::new());
            let (mut files, mut ignored) = (Vec::new(), HashSet::new());
            let (mut last, mut stats): (Listing, HashMap<PathBuf, String>) = Default::default();
            let (mut rescan, mut first, mut asked) = (true, true, false);
            loop {
                let Some(l) = link.upgrade() else { return };
                if !l.up() {
                    match l.revive() {
                        Ok(()) => {
                            (rescan, asked) = (true, false);
                            let _ = out.send(Msg::Link(State::Up));
                        }
                        Err(Fail::Ask) if !asked => {
                            asked = true;
                            let _ = out.send(Msg::Link(State::Ask));
                        }
                        Err(_) => {}
                    }
                }
                let start = Instant::now();
                let mut lost = false;
                if l.up() && std::mem::take(&mut rescan) {
                    match scan(&l) {
                        Ok((f, i)) => {
                            ignored = i;
                            if f != files || first {
                                files = f;
                                if out.send(Msg::Files(Arc::new(files.clone()))).is_err() {
                                    return;
                                }
                            }
                        }
                        Err(_) => (lost, rescan) = (true, true),
                    }
                }
                if l.up() && !lost {
                    match look(&l, &dirs, &docs, &ignored) {
                        Ok((d, s)) => {
                            let mut changed: Vec<PathBuf> = s
                                .iter()
                                .filter(|(p, v)| !first && stats.get(*p) != Some(*v))
                                .map(|(p, _)| p.clone())
                                .collect();
                            // Açık dosya silindiyse durumu hiç gelmez.
                            changed.extend(
                                docs.iter()
                                    .filter(|p| stats.contains_key(*p) && !s.contains_key(*p))
                                    .cloned(),
                            );
                            // Eskiyen kayıtlar da tutulur: iki dakikayı geçen dosya yeniden değişmiş sayılmaz.
                            docs.iter().filter(|p| !s.contains_key(*p)).for_each(|p| {
                                stats.remove(p);
                            });
                            stats.extend(s);
                            if d != last {
                                let new =
                                    d.iter().any(|(k, v)| last.get(k).is_some_and(|o| o != v));
                                rescan |= new;
                                last = d.clone();
                                let _ = out.send(Msg::Dirs(d));
                            }
                            first = false;
                            if !changed.is_empty() {
                                let _ = out.send(Msg::FsChanged(changed));
                            }
                        }
                        Err(_) => lost = true,
                    }
                }
                if lost {
                    l.drop_mount();
                    let _ = out.send(Msg::Link(State::Down));
                }
                let wait = if !l.up() {
                    TICK
                } else if rescan {
                    Duration::ZERO
                } else {
                    // Yavaş bağlantı yoklamayla dolmaz.
                    (start.elapsed() * 10).clamp(TICK, TICK * 8)
                };
                drop(l);
                let mut next = rx.recv_timeout(wait);
                loop {
                    match next {
                        Ok(ProjectCmd::Rescan) => rescan = true,
                        Ok(ProjectCmd::Dirs(v)) => dirs = v,
                        Ok(ProjectCmd::Docs(v)) => docs = v,
                        Ok(ProjectCmd::Watch(_)) => {}
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    next = rx.recv_timeout(Duration::from_millis(40));
                }
            }
        })
        .expect("iş parçacığı");
    tx
}

/// Uzakta arama: `grep` satırları bulur, eşleşmenin yeri burada aynı kuralla hesaplanır.
pub fn search(l: Arc<Link>, files: Arc<Vec<String>>, q: Query, gen_id: Arc<AtomicU64>, out: Tx) {
    let me = gen_id.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let done = |hits| {
            let _ = out.send(Msg::Search { generation: me, hits, done: true });
        };
        let Ok(re) = q.compile() else { return done(Vec::new()) };
        // Düzenli ifadenin yazımı Perl'inkine yakındır; `-P` yoksa `-E` denenir.
        let kind = if q.regex { "$k" } else { "-F" };
        let case = if q.case { "" } else { "-i" };
        let script = format!(
            "cd -- {} || exit 9; export LC_ALL=C.UTF-8; k=-P; echo a | grep -P a >/dev/null 2>&1 || k=-E; \
             xargs -0 grep -HnI {case} {kind} -e {} -- 2>/dev/null | head -n {}",
            quote(&l.dir),
            quote(&q.text),
            crate::project::MAX_HITS
        );
        let mut input = Vec::new();
        for f in files.iter() {
            input.extend_from_slice(f.as_bytes());
            input.push(0);
        }
        let Ok(o) = wait(l.sh(&script), Some(input), Duration::from_secs(60)) else {
            return done(Vec::new());
        };
        if gen_id.load(Ordering::Relaxed) != me {
            return;
        }
        let mut hits = Vec::new();
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            // Adında `:` olan dosya, listede bulunan en uzun adla ayrılır.
            let cut = line.match_indices(':').find_map(|(i, _)| {
                let (path, rest) = (&line[..i], &line[i + 1..]);
                let (n, text) = rest.split_once(':')?;
                let n: usize = n.parse().ok()?;
                files.binary_search_by(|f| f.as_str().cmp(path)).ok()?;
                Some((path, n, text))
            });
            let Some((path, n, text)) = cut else { continue };
            hits.extend(
                crate::project::hits(path, text, &re)
                    .into_iter()
                    .map(|h| crate::project::Hit { line: n.max(1) - 1, ..h }),
            );
        }
        hits.truncate(crate::project::MAX_HITS);
        done(hits);
    });
}

#[cfg(all(test, unix))]
#[path = "remote/tests.rs"]
pub mod tests;
