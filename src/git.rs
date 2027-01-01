//! Git işlemleri: sistemdeki `git` çağrılır, kullanıcının ayarı ve kancaları geçerli kalır.

use crate::{f, s};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `git status` çıktısındaki bir dosya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Depo köküne göre yol.
    pub path: String,
    /// Dizindeki (hazırlanan) durum harfi; boşluk değişiklik yok demektir.
    pub index: char,
    /// Çalışma klasöründeki değişikliğin harfi.
    pub work: char,
    /// Yeniden adlandırıldıysa eski yolu.
    pub from: Option<String>,
}

impl Entry {
    /// Commit'e hazırlanmış değişikliği var.
    pub fn staged(&self) -> bool {
        !matches!(self.index, ' ' | '?' | '!') && !self.conflict()
    }
    /// Hazırlanmamış değişikliği var.
    pub fn unstaged(&self) -> bool {
        self.work != ' ' || self.conflict()
    }
    /// Git'in henüz izlemediği dosya.
    pub fn untracked(&self) -> bool {
        self.index == '?'
    }
    /// Birleştirme çakışması var.
    pub fn conflict(&self) -> bool {
        matches!((self.index, self.work), ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D'))
    }
    /// Dosya listesinde görünen tek harf.
    pub fn letter(&self) -> char {
        if self.conflict() {
            '!'
        } else if self.untracked() {
            '+'
        } else if self.work != ' ' {
            self.work
        } else {
            self.index
        }
    }
}

/// Deponun anlık durumu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// Bulunulan dal.
    pub branch: String,
    /// Dalın uzak karşılığı var.
    pub upstream: bool,
    /// Gönderilmemiş commit sayısı.
    pub ahead: usize,
    /// Alınmamış commit sayısı.
    pub behind: usize,
    /// Değişen dosyalar.
    pub entries: Vec<Entry>,
    /// Son commitler: (kısa kimlik, başlık, Unix saniyesi).
    pub log: Vec<(String, String, String)>,
    /// Git deposunun kökü; proje klasörü deponun alt klasörü olabilir.
    pub top: PathBuf,
}

impl Status {
    /// Tam yoldan durum harfine tablo.
    pub fn letters(&self) -> HashMap<PathBuf, char> {
        self.entries.iter().map(|e| (self.top.join(&e.path), e.letter())).collect()
    }
}

/// Unix zamanından geçen süre.
pub fn ago(unix: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let s = now.saturating_sub(unix.parse().unwrap_or(now));
    match s {
        0..=59 => s!("az önce", "just now").into(),
        60..=3599 => f!("{} dk", "{} min", s / 60),
        3600..=86399 => f!("{} saat", "{} hours", s / 3600),
        86400..=2591999 => f!("{} gün", "{} days", s / 86400),
        2592000..=31535999 => f!("{} ay", "{} months", s / 2592000),
        _ => f!("{} yıl", "{} years", s / 31536000),
    }
}

/// Ayarları sabitlenmiş, soru sormayan `git` komutu. Uzak alanda aynı komut orada çalışır.
fn cmd<A: AsRef<str>>(dir: &Path, args: &[A]) -> Command {
    let fixed = ["-c", "core.quotepath=off", "-c", "color.ui=false"];
    let all: Vec<&str> = fixed.into_iter().chain(args.iter().map(AsRef::as_ref)).collect();
    if let Some(l) = crate::remote::at(dir) {
        return l.git(dir, &all);
    }
    let mut c = Command::new("git");
    c.arg("-C").arg(dir).args(all);
    // Parola sorusu arayüzü kilitlemesin; gerekirse terminalde çalıştırılır.
    c.env("GIT_TERMINAL_PROMPT", "0").env("GIT_OPTIONAL_LOCKS", "0").env("LC_ALL", "C.UTF-8");
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        c.env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes");
    }
    c.stdin(Stdio::null());
    c
}

/// `git` komutunu çalıştırıp çıktısını döndürür.
fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    finish(cmd(dir, args).output())
}

/// Komutu verilen yollarla kurar.
fn cmd_paths(dir: &Path, args: &[&str], paths: &[&str]) -> Command {
    let mut all: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    all.push("--".into());
    all.extend(literal(paths));
    cmd(dir, &all)
}

/// Biten sürecin çıktısı ya da okunur hata metni.
fn finish(o: std::io::Result<std::process::Output>) -> Result<Vec<u8>, String> {
    match o {
        Ok(o) if o.status.success() => Ok(o.stdout),
        Ok(o) => {
            let e = String::from_utf8_lossy(&o.stderr);
            let e = if e.trim().is_empty() { String::from_utf8_lossy(&o.stdout) } else { e };
            Err(e.trim().to_string())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(crate::tools::missing("git")),
        Err(e) => Err(e.to_string()),
    }
}

/// Çıktı baytlarını metne çevirir.
fn text(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).into_owned()
}

/// Klasörün bağlı olduğu deponun kökü.
pub fn top(dir: &Path) -> Result<PathBuf, String> {
    let t = text(run(dir, &["rev-parse", "--show-toplevel"])?);
    Ok(match crate::remote::at(dir) {
        Some(l) => l.near(t.trim_end()),
        None => PathBuf::from(t.trim_end()),
    })
}

/// `log`: kaç commit listelensin.
pub fn status(dir: &Path, log: usize) -> Result<Status, String> {
    let top = top(dir)?;
    let out = run(&top, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"])?;
    let mut s = Status { top: top.clone(), ..Default::default() };
    let raw = text(out);
    let mut it = raw.split('\0');
    let dot = |c: Option<char>| c.filter(|c| *c != '.').unwrap_or(' ');
    while let Some(l) = it.next() {
        if let Some(b) = l.strip_prefix("# branch.head ") {
            s.branch = b.into();
        } else if let Some(ab) = l.strip_prefix("# branch.ab ") {
            s.upstream = true;
            let mut n = ab.split(' ').map(|n| n[1..].parse().unwrap_or(0));
            (s.ahead, s.behind) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
        } else if let Some(p) = l.strip_prefix("? ") {
            s.entries.push(Entry { path: p.into(), index: '?', work: '?', from: None });
        } else if l.starts_with("1 ") || l.starts_with("2 ") || l.starts_with("u ") {
            let skip = match &l[..1] {
                "1" => 8,
                "2" => 9,
                _ => 10,
            };
            let mut xy = l[2..].chars();
            let (x, y) = (dot(xy.next()), dot(xy.next()));
            let path = l.splitn(skip + 1, ' ').nth(skip).unwrap_or("").to_string();
            let from = l.starts_with('2').then(|| it.next().unwrap_or("").to_string());
            s.entries.push(Entry { path, index: x, work: y, from });
        }
    }
    if let Ok(l) = run(&top, &["log", "-n", &log.to_string(), "--pretty=format:%h%x1f%s%x1f%ct"]) {
        s.log = text(l)
            .lines()
            .filter_map(|l| {
                let mut p = l.split('\x1f').map(String::from);
                Some((p.next()?, p.next()?, p.next()?))
            })
            .collect();
    }
    Ok(s)
}

/// Dosyanın son commit'teki hali. Yeni dosyada `None`.
pub fn head_text(top: &Path, path: &str) -> Option<String> {
    run(top, &["show", &format!("HEAD:{path}")]).ok().map(text)
}

/// Dosyanın commit'e hazırlanmış hâli.
pub fn index_text(top: &Path, path: &str) -> Option<String> {
    run(top, &["show", &format!(":{path}")]).ok().map(text)
}

/// Commit'in dokunduğu dosya.
#[derive(Debug, Clone, PartialEq)]
pub struct CommitFile {
    /// Değişikliğin türü: `A`, `M`, `D`, `R`…
    pub letter: char,
    /// Depo köküne göre yol.
    pub path: String,
    /// Yeniden adlandırıldıysa eski yolu.
    pub from: Option<String>,
    /// Eklenen ve silinen satır; ikili dosyada yok.
    pub count: Option<(usize, usize)>,
}

/// Commit sayfasında gösterilen bilgiler.
#[derive(Debug, Clone, PartialEq)]
pub struct Commit {
    /// Tam kimlik.
    pub id: String,
    /// Kısa kimlik.
    pub short: String,
    /// Yazarın adı.
    pub author: String,
    /// Yerel saatle tarih.
    pub date: String,
    /// Unix saniyesi.
    pub time: String,
    /// İlk ebeveyn; ilk commit'te yok.
    pub parent: Option<String>,
    /// Mesajın tamamı.
    pub message: String,
    /// Değişen dosyalar.
    pub files: Vec<CommitFile>,
}

/// Commit'in bilgilerini ve değişen dosyalarını okur.
pub fn commit_info(top: &Path, id: &str) -> Result<Commit, String> {
    let head = text(run(
        top,
        &[
            "show",
            "-s",
            "--date=format-local:%Y-%m-%d %H:%M",
            "--format=%H%x1f%h%x1f%an%x1f%ad%x1f%at%x1f%P%x1f%B",
            id,
        ],
    )?);
    let mut p = head.splitn(7, '\x1f').map(|s| s.trim_end().to_string());
    let mut next = || p.next().unwrap_or_default();
    let (id, short, author, date, time, parents, message) =
        (next(), next(), next(), next(), next(), next(), next());
    let parent = parents.split(' ').next().filter(|p| !p.is_empty()).map(String::from);
    let diff = |kind: &str| {
        let mut a = vec!["diff-tree", "-r", "-M", "-z", "--no-commit-id", kind];
        match &parent {
            Some(p) => a.extend([p.as_str(), id.as_str()]),
            None => a.extend(["--root", id.as_str()]),
        }
        run(top, &a).map(text)
    };
    let mut counts = HashMap::new();
    let nums = diff("--numstat")?;
    let mut it = nums.split('\0').filter(|s| !s.is_empty());
    while let Some(l) = it.next() {
        let mut c = l.splitn(3, '\t');
        let (a, d) = (c.next().unwrap_or(""), c.next().unwrap_or(""));
        let path = match c.next().unwrap_or("") {
            // Ad değişince iki yol ayrı alanlarda gelir.
            "" => {
                it.next();
                it.next().unwrap_or("")
            }
            p => p,
        };
        counts.insert(path.to_string(), a.parse().ok().zip(d.parse().ok()));
    }
    let names = diff("--name-status")?;
    let mut it = names.split('\0').filter(|s| !s.is_empty()).map(String::from);
    let mut files = Vec::new();
    while let Some(l) = it.next() {
        let letter = l.chars().next().unwrap_or('M');
        let from = matches!(letter, 'R' | 'C').then(|| it.next()).flatten();
        let Some(path) = it.next() else { break };
        let count = counts.get(&path).copied().flatten();
        files.push(CommitFile { letter, path, from, count });
    }
    Ok(Commit { id, short, author, date, time, parent, message, files })
}

/// Dosyanın commit'ten önceki ve sonraki metni.
pub fn commit_texts(top: &Path, c: &Commit, f: &CommitFile) -> (String, String) {
    let at = |id: &str, p: &str| {
        run(top, &["show", &format!("{id}:{p}")])
            .map(text)
            .unwrap_or_default()
            .replace("\r\n", "\n")
    };
    let old = match &c.parent {
        Some(p) if f.letter != 'A' => at(p, f.from.as_ref().unwrap_or(&f.path)),
        _ => String::new(),
    };
    (old, if f.letter == 'D' { String::new() } else { at(&c.id, &f.path) })
}

/// Yolları git'in desen saymayacağı biçime çevirir.
fn literal(paths: &[&str]) -> Vec<String> {
    // Köşeli parantez veya yıldız içeren adlar desen sayılmasın.
    paths.iter().map(|p| format!(":(top,literal){p}")).collect()
}

/// Komutu verilen yollarla çalıştırır.
fn with_paths(top: &Path, args: &[&str], paths: &[&str]) -> Result<(), String> {
    finish(cmd_paths(top, args, paths).output()).map(drop)
}

/// Depoda en az bir commit var.
pub fn has_head(top: &Path) -> bool {
    run(top, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

/// Dosyaları commit'e hazırlar.
pub fn stage(top: &Path, paths: &[&str]) -> Result<(), String> {
    with_paths(top, &["add", "-A"], paths)
}

/// Dosyaları hazırlananlardan çıkarır.
pub fn unstage(top: &Path, paths: &[&str]) -> Result<(), String> {
    if has_head(top) {
        with_paths(top, &["reset", "-q", "HEAD"], paths)
    } else {
        with_paths(top, &["rm", "-q", "--cached", "-r"], paths)
    }
}

/// Çalışma kopyasındaki değişikliği atar (izlenen dosya). Hazırlanmış hal kalır.
pub fn discard(top: &Path, path: &str) -> Result<(), String> {
    with_paths(top, &["checkout", "-q"], &[path])
}

/// Hazırlananları commit'ler, kısa bir özet döndürür.
pub fn commit(top: &Path, message: &str) -> Result<String, String> {
    let mut c = cmd(top, &["commit", "-q", "-F", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    c.stdin.take().unwrap().write_all(message.as_bytes()).map_err(|e| e.to_string())?;
    finish(c.wait_with_output())?;
    Ok(text(run(top, &["log", "-1", "--pretty=%h %s"])?).trim().into())
}

/// Yerel dallar, son kullanılan başta.
pub fn branches(top: &Path) -> Result<Vec<String>, String> {
    Ok(text(run(top, &["branch", "--sort=-committerdate", "--format=%(refname:short)"])?)
        .lines()
        .map(String::from)
        .collect())
}

/// Dala geçer; `create` ise önce oluşturur.
pub fn switch(top: &Path, name: &str, create: bool) -> Result<(), String> {
    let a: &[&str] = if create { &["switch", "-q", "-c", name] } else { &["switch", "-q", name] };
    run(top, a).map(drop)
}

/// `fetch`, `pull` (yalnızca ileri sarma) veya `push`.
pub fn remote(top: &Path, op: &str, st: &Status) -> Result<String, String> {
    let args: Vec<&str> = match op {
        "pull" => vec!["pull", "--ff-only", "-q"],
        "push" if !st.upstream => vec!["push", "-q", "-u", "origin", &st.branch],
        "push" => vec!["push", "-q"],
        _ => vec!["fetch", "-q", "--all", "--prune"],
    };
    run(top, &args).map(text)
}

/// Hata kullanıcı adı ya da parola istendiği için mi çıktı.
pub fn needs_auth(err: &str) -> bool {
    [
        "Authentication failed",
        "could not read Username",
        "Permission denied",
        "terminal prompts disabled",
        "Host key verification",
        "could not read Password",
    ]
    .iter()
    .any(|p| err.contains(p))
}

/// Son 500 commit'te birlikte değişen dosya çiftleri: (a, b, kez).
pub fn cochanges(top: &Path) -> Vec<(String, String, u32)> {
    let Ok(o) =
        run(top, &["log", "-n", "500", "--no-merges", "--name-only", "--pretty=format:%x1e", "-z"])
    else {
        return Vec::new();
    };
    let mut m: HashMap<(String, String), u32> = HashMap::new();
    for c in text(o).split('\x1e') {
        let mut f: Vec<&str> = c.split(['\0', '\n']).filter(|s| !s.is_empty()).collect();
        f.sort_unstable();
        f.dedup();
        // Toplu biçimlendirme gibi büyük commit'ler anlamlı bağ göstermez.
        if f.len() > 20 {
            continue;
        }
        for i in 0..f.len() {
            for j in i + 1..f.len() {
                *m.entry((f[i].into(), f[j].into())).or_default() += 1;
            }
        }
    }
    let mut v: Vec<_> =
        m.into_iter().filter(|(_, n)| *n >= 3).map(|((a, b), n)| (a, b, n)).collect();
    v.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.cmp(b)));
    v
}

// ---- satır farkı ----

/// İki metin arasındaki tek değişiklik parçası.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// 0 tabanlı satır aralıkları.
    pub old: std::ops::Range<usize>,
    /// Yeni metindeki satır aralığı.
    pub new: std::ops::Range<usize>,
}

/// İki metnin satır satır farkı.
pub fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    similar::capture_diff_slices(similar::Algorithm::Myers, &a, &b)
        .into_iter()
        .filter(|o| o.tag() != similar::DiffTag::Equal)
        .map(|o| Hunk { old: o.old_range(), new: o.new_range() })
        .collect()
}

/// `old` metnine yalnızca verilen parçayı uygular.
pub fn apply_hunk(old: &str, new: &str, h: &Hunk) -> String {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    [&a[..h.old.start], &b[h.new.clone()], &a[h.old.end..]].concat().concat()
}

/// Ekranda LF ile gösterilen metni dizine, dosyanın kendi satır sonuyla yazar.
pub fn stage_text(top: &Path, path: &str, content: &str) -> Result<(), String> {
    let old = run(top, &["show", &format!(":{path}")])
        .or_else(|_| run(top, &["show", &format!("HEAD:{path}")]))
        .unwrap_or_default();
    let old = String::from_utf8(old).map_err(|_| {
        s!(
            "dosya UTF-8 değil, parça yerine tamamını hazırla",
            "the file is not UTF-8, stage the whole file instead"
        )
        .to_string()
    })?;
    let (crlf, lf) = (old.matches("\r\n").count(), old.matches('\n').count());
    if crlf > 0 && crlf != lf {
        return Err(s!(
            "dosyada karışık satır sonu var, parça yerine tamamını hazırla",
            "the file has mixed line endings, stage the whole file instead"
        )
        .into());
    }
    if crlf > 0 {
        set_index(top, path, &content.replace('\n', "\r\n"))
    } else {
        set_index(top, path, content)
    }
}

/// Dizindeki içeriği verilen metinle değiştirir; çalışma kopyasına dokunmaz.
pub fn set_index(top: &Path, path: &str, content: &str) -> Result<(), String> {
    let mut c = cmd(top, &["hash-object", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    c.stdin.take().unwrap().write_all(content.as_bytes()).map_err(|e| e.to_string())?;
    let id = text(finish(c.wait_with_output())?);
    let ls = text(finish(cmd_paths(top, &["ls-files", "-s"], &[path]).output())?);
    let mode = ls.split(' ').next().filter(|m| m.len() == 6).unwrap_or("100644").to_string();
    // `--cacheinfo` virgülle ayrılır; adda virgül olabileceği için girdi akıştan verilir.
    let mut c = cmd(top, &["update-index", "--add", "-z", "--index-info"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    c.stdin
        .take()
        .unwrap()
        .write_all(format!("{mode} {}\t{path}\0", id.trim()).as_bytes())
        .map_err(|e| e.to_string())?;
    finish(c.wait_with_output()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ayarları sabit, boş geçici depo.
    fn repo() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let p = crate::app::strip_unc(t.path().canonicalize().unwrap());
        for a in [
            &["init", "-q", "-b", "ana"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@t"],
            &["config", "commit.gpgsign", "false"],
            &["config", "core.autocrlf", "false"],
            &["config", "core.hooksPath", "/yok"],
        ] {
            run(&p, a).unwrap();
        }
        (t, p)
    }

    /// Durum, hazırlama, commit ve dal işlemleri.
    #[test]
    fn status_stage_commit_branch() {
        let (_t, p) = repo();
        // Windows dosya adında tırnağa izin vermez.
        let f = if cfg!(windows) {
            "src/Işık kaynağı [1].rs"
        } else {
            "src/Işık \"kaynağı\" [1].rs"
        };
        std::fs::create_dir(p.join("src")).unwrap();
        std::fs::write(p.join(f), "a\nb\nc\nd\n").unwrap();
        let s = status(&p, 30).unwrap();
        assert_eq!(
            (s.branch.as_str(), s.entries[0].path.as_str(), s.entries[0].letter()),
            ("ana", f, '+')
        );
        // İlk commit öncesi hazırlama ve geri alma.
        stage(&p, &[f]).unwrap();
        assert!(status(&p, 30).unwrap().entries[0].staged());
        unstage(&p, &[f]).unwrap();
        assert!(status(&p, 30).unwrap().entries[0].untracked());
        stage(&p, &[f]).unwrap();
        assert!(commit(&p, "ilk: şey\n\ngövde").unwrap().ends_with("ilk: şey"));
        // Parça hazırlama: iki değişiklikten yalnızca ikincisi.
        let new = "A\nb\nc\nD\n";
        std::fs::write(p.join(f), new).unwrap();
        let old = index_text(&p, f).unwrap();
        let h = hunks(&old, new);
        assert_eq!(h.len(), 2);
        set_index(&p, f, &apply_hunk(&old, new, &h[1])).unwrap();
        assert_eq!(index_text(&p, f).unwrap(), "a\nb\nc\nD\n");
        assert_eq!(std::fs::read_to_string(p.join(f)).unwrap(), new);
        let e = &status(&p, 30).unwrap().entries[0];
        assert!(e.staged() && e.unstaged());
        discard(&p, f).unwrap();
        assert_eq!(std::fs::read_to_string(p.join(f)).unwrap(), "a\nb\nc\nD\n");
        assert_eq!(head_text(&p, f).unwrap(), "a\nb\nc\nd\n");
        // CRLF dosyada parça hazırlamak diğer satırların sonunu değiştirmez.
        std::fs::write(p.join("w.txt"), "1\r\n2\r\n").unwrap();
        stage(&p, &["w.txt"]).unwrap();
        stage_text(&p, "w.txt", "1\n2\n3\n").unwrap();
        assert_eq!(index_text(&p, "w.txt").unwrap(), "1\r\n2\r\n3\r\n");
        unstage(&p, &["w.txt"]).unwrap();
        switch(&p, "özellik/yeni", true).unwrap();
        assert_eq!(status(&p, 30).unwrap().branch, "özellik/yeni");
        assert!(branches(&p).unwrap().contains(&"ana".into()));
        assert!(switch(&p, "yok", false).is_err());
        assert_eq!(status(&p, 30).unwrap().log.len(), 1);
    }

    /// Yeniden adlandırma tanınır; depo dışında hata döner.
    #[test]
    fn rename_and_outside_repo() {
        let (_t, p) = repo();
        std::fs::write(p.join("a"), "bir\niki\nüç\n").unwrap();
        stage(&p, &["a"]).unwrap();
        commit(&p, "x").unwrap();
        std::fs::rename(p.join("a"), p.join("b c")).unwrap();
        stage(&p, &["a", "b c"]).unwrap();
        let s = status(&p, 30).unwrap();
        assert_eq!(
            (s.entries[0].path.as_str(), s.entries[0].from.as_deref(), s.entries.len()),
            ("b c", Some("a"), 1)
        );
        let t = tempfile::tempdir().unwrap();
        assert!(status(t.path(), 30).is_err());
    }

    /// Commit bilgileri: ekleme, silme, ad değiştirme ve ikili dosya.
    #[test]
    fn commit_details() {
        let (_t, p) = repo();
        let w = |f: &str, s: &[u8]| {
            std::fs::create_dir_all(p.join(f).parent().unwrap()).unwrap();
            std::fs::write(p.join(f), s).unwrap();
        };
        let all = |m: &str| {
            run(&p, &["add", "-A"]).unwrap();
            commit(&p, m).unwrap();
            commit_info(&p, "HEAD").unwrap()
        };
        let long = "bir\niki\nüç\ndört\nbeş\n";
        w("a.txt", long.as_bytes());
        w("sil.txt", b"x\ny\n");
        w("boş luk/Işık.rs", b"fn a() {}\n");
        // İlk commit'in ebeveyni yoktur; dosyalar eklenmiş görünür.
        let c = all("ilk: şey\n\ngövde satırı\n\nikinci");
        assert!(c.parent.is_none() && c.id.starts_with(&c.short));
        assert_eq!(c.message, "ilk: şey\n\ngövde satırı\n\nikinci");
        assert_eq!((c.files.len(), c.files[0].letter, c.files[0].count), (3, 'A', Some((5, 0))));
        assert!(c.files.iter().any(|f| f.path == "boş luk/Işık.rs"));
        // Ad değiştirme, silme, ikili dosya, değişiklik.
        std::fs::rename(p.join("a.txt"), p.join("b yeni.txt")).unwrap();
        w("b yeni.txt", (long.to_string() + "altı\n").as_bytes());
        std::fs::remove_file(p.join("sil.txt")).unwrap();
        w("r.bin", b"\0\x01\x02");
        w("boş luk/Işık.rs", b"fn b() {}\n");
        let c = all("ikinci");
        let get = |n: &str| c.files.iter().find(|f| f.path == n).unwrap().clone();
        let f = get("b yeni.txt");
        assert_eq!((f.letter, f.from.as_deref(), f.count), ('R', Some("a.txt"), Some((1, 0))));
        assert_eq!(commit_texts(&p, &c, &f), (long.into(), long.to_string() + "altı\n"));
        assert_eq!((get("sil.txt").letter, get("sil.txt").count), ('D', Some((0, 2))));
        assert_eq!(commit_texts(&p, &c, &get("sil.txt")), ("x\ny\n".into(), String::new()));
        assert_eq!((get("r.bin").letter, get("r.bin").count), ('A', None));
        assert_eq!(get("boş luk/Işık.rs").count, Some((1, 1)));
        // Birleştirme ilk ebeveyne göre karşılaştırılır.
        switch(&p, "yan", true).unwrap();
        w("yan.txt", b"1\n");
        all("yan iş");
        switch(&p, "ana", false).unwrap();
        w("ana.txt", b"1\n");
        all("ana iş");
        run(&p, &["merge", "-q", "--no-ff", "-m", "birleştir", "yan"]).unwrap();
        let c = commit_info(&p, "HEAD").unwrap();
        assert_eq!((c.files.len(), c.files[0].path.as_str()), (1, "yan.txt"));
    }
}
