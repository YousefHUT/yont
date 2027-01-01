//! Dosya ağacı, dosya dizini, bulanık arama, projede arama ve izleme.

use crate::s;
use crate::{Msg, Tx};
use ignore::WalkBuilder;
use notify::{EventKind, RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// Listelenecek en çok dosya sayısı.
pub const MAX_FILES: usize = 200_000;

/// Klasörü gezen tarayıcı. `ignored` ise Git'in yok saydıkları da gelir.
fn walker(root: &Path, ignored: bool) -> WalkBuilder {
    let mut b = WalkBuilder::new(root);
    b.hidden(false)
        .git_ignore(!ignored)
        .git_exclude(!ignored)
        .git_global(!ignored)
        .ignore(!ignored)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| e.file_name() != ".git");
    b
}

/// Köke göre, `/` ile ayrılmış yol.
pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

// ---- ağaç ----

/// Dosya ağacının bir satırı.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Tam yol.
    pub path: PathBuf,
    /// Görünen ad.
    pub name: String,
    /// İç içe geçme düzeyi.
    pub depth: usize,
    /// Klasör mü.
    pub dir: bool,
    /// Klasör açılmış mı.
    pub open: bool,
}

/// Ağaçta saklanan dosya ya da klasör: noktayla başlar ya da bütün içeriği Git'e kapalıdır.
fn is_hidden(p: &Path) -> bool {
    let dot = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    // Python ortamları gibi klasörler kendilerini içlerindeki `*` kuralıyla saklar.
    let closed = || {
        std::fs::read_to_string(p.join(".gitignore")).is_ok_and(|t| {
            t.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')) == Some("*")
        })
    };
    dot || closed()
}

/// Proje panelindeki dosya ağacı.
pub struct Tree {
    /// Ağacın kökü.
    pub root: PathBuf,
    /// Görünen satırlar, yukarıdan aşağıya.
    pub rows: Vec<Row>,
    /// Noktayla başlayan ve Git'in yok saydığı dosyalar da görünür.
    pub show_hidden: bool,
    /// Açılmış klasörler.
    open: HashSet<PathBuf>,
    /// Süzgeç açıkken ağacın yerine gösterilen dosyalar.
    found: Option<Vec<PathBuf>>,
    /// Uzak alanda klasörlerin bilinen içeriği; yerel alanda yoktur, disk okunur.
    remote: Option<crate::remote::Listing>,
}

/// İçinde yalnızca bir klasör olan klasörün o tek klasörü.
fn only_dir(dir: &Path, hidden: bool) -> Option<PathBuf> {
    let seen = |e: &std::fs::DirEntry| {
        let n = e.file_name();
        n != ".git" && (hidden || !n.to_string_lossy().starts_with('.'))
    };
    let mut v = std::fs::read_dir(dir).ok()?.flatten().filter(seen);
    let first = v.next()?;
    let p = first.path();
    let one = v.next().is_none() && first.file_type().is_ok_and(|t| t.is_dir());
    (one && (hidden || !is_hidden(&p))).then_some(p)
}

impl Tree {
    /// Kökü okuyup ağacı kurar.
    pub fn new(root: &Path) -> Self {
        let remote = crate::remote::at(root).map(|_| Default::default());
        let mut t = Self { root: root.into(), remote, ..Self::empty() };
        t.refresh();
        t
    }

    /// Klasör açık değilken kullanılan boş ağaç.
    pub fn empty() -> Self {
        Self {
            root: PathBuf::new(),
            rows: Vec::new(),
            show_hidden: false,
            open: HashSet::new(),
            found: None,
            remote: None,
        }
    }

    /// Ağacı diskten yeniler; açık klasörler açık kalır.
    pub fn refresh(&mut self) {
        if self.root.as_os_str().is_empty() {
            return;
        }
        let mut rows = Vec::new();
        match &self.found {
            Some(v) => {
                rows.extend(v.iter().filter(|p| self.remote.is_some() || p.is_file()).map(|p| {
                    Row {
                        path: p.clone(),
                        name: p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                        depth: 0,
                        dir: false,
                        open: false,
                    }
                }))
            }
            None => self.fill(&self.root.clone(), 0, &mut rows),
        }
        self.rows = rows;
    }

    /// Klasörün satırlarını `out`'a ekler, açık olanların içine girer.
    fn fill(&self, dir: &Path, depth: usize, out: &mut Vec<Row>) {
        let far = self.remote.as_ref().map(|r| r.get(dir).map_or(&[][..], Vec::as_slice));
        let far = far.map(|v| {
            v.iter()
                .filter(|e| self.show_hidden || !e.hidden)
                .map(|e| (!e.dir, e.name.clone(), dir.join(&e.name)))
                .collect()
        });
        let mut v: Vec<(bool, String, PathBuf)> = far.unwrap_or_else(|| self.read(dir));
        v.sort_by_cached_key(|(file, name, _)| (*file, name.to_lowercase(), name.clone()));
        for (file, mut name, mut path) in v {
            // `src/main/java` gibi tek klasörlü yollar tek satırda durur.
            while !file
                && self.remote.is_none()
                && let Some(p) = only_dir(&path, self.show_hidden)
            {
                name = format!("{name}/{}", p.file_name().unwrap_or_default().to_string_lossy());
                path = p;
            }
            let open = !file && self.open.contains(&path);
            out.push(Row { path: path.clone(), name, depth, dir: !file, open });
            if open {
                self.fill(&path, depth + 1, out);
            }
        }
    }

    /// Yerel klasörün girdileri: (dosya mı, ad, yol).
    fn read(&self, dir: &Path) -> Vec<(bool, String, PathBuf)> {
        walker(dir, self.show_hidden)
            .max_depth(Some(1))
            .build()
            .flatten()
            .filter(|e| e.depth() == 1)
            .filter(|e| self.show_hidden || !is_hidden(e.path()))
            .map(|e| {
                let p = e.into_path();
                (!p.is_dir(), p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p)
            })
            .collect()
    }

    /// Uzak alanda içeriği gereken klasörler: kök ve açık olanlar. Yerel alanda boştur.
    pub fn wanted(&self) -> Vec<PathBuf> {
        if self.remote.is_none() {
            return Vec::new();
        }
        let mut v: Vec<PathBuf> = self.open.iter().cloned().chain([self.root.clone()]).collect();
        v.sort();
        v
    }

    /// Uzaktan gelen içerikleri ağaca koyar.
    pub fn listed(&mut self, l: crate::remote::Listing) {
        if let Some(r) = &mut self.remote {
            r.extend(l);
            self.refresh();
        }
    }

    /// Ağacın yerine yalnızca bu dosyaları gösterir; `None` ağaca döner.
    pub fn only(&mut self, files: Option<Vec<PathBuf>>) {
        self.found = files;
        self.refresh();
    }

    /// Bütün klasörleri kapatır.
    pub fn collapse(&mut self) {
        self.open.clear();
        self.refresh();
    }

    /// Klasörü açar ya da kapatır.
    pub fn toggle(&mut self, p: &Path) {
        if !self.open.remove(p) {
            self.open.insert(p.into());
        }
        self.refresh();
    }

    /// Dosyanın üst klasörlerini açar ve satırını bulur.
    pub fn reveal(&mut self, p: &Path) -> Option<usize> {
        if !p.starts_with(&self.root) {
            return None;
        }
        let mut changed = false;
        for a in p.ancestors().skip(1).take_while(|a| *a != self.root && a.starts_with(&self.root))
        {
            changed |= self.open.insert(a.into());
        }
        if changed {
            self.refresh();
        }
        self.rows.iter().position(|r| r.path == p)
    }
}

// ---- dosya bulma ----

/// En iyi eşleşmeler: (dizin, eşleşen karakterler).
pub fn fuzzy<'a>(
    items: impl Iterator<Item = &'a str>,
    query: &str,
    path: bool,
    limit: usize,
) -> Vec<(usize, Vec<u32>)> {
    use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
    use nucleo_matcher::{Config, Matcher, Utf32Str};
    if query.trim().is_empty() {
        return items.take(limit).enumerate().map(|(i, _)| (i, Vec::new())).collect();
    }
    let mut m = Matcher::new(if path { Config::DEFAULT.match_paths() } else { Config::DEFAULT });
    let pat = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    let mut idx = Vec::new();
    let mut v: Vec<(u32, usize, usize, Vec<u32>)> = items
        .enumerate()
        .filter_map(|(i, s)| {
            idx.clear();
            let score = pat.indices(Utf32Str::new(s, &mut buf), &mut m, &mut idx)?;
            Some((score, s.len(), i, idx.clone()))
        })
        .collect();
    v.sort_by_key(|(s, l, i, _)| (std::cmp::Reverse(*s), *l, *i));
    v.truncate(limit);
    v.into_iter().map(|(_, _, i, x)| (i, x)).collect()
}

// ---- projede arama ----

/// Aramanın bulduğu yer.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Köke göre dosya yolu.
    pub path: String,
    /// Satır numarası, sıfırdan başlar.
    pub line: usize,
    /// Satır içindeki karakter aralığı.
    pub col: usize,
    /// Eşleşmenin karakter uzunluğu.
    pub len: usize,
    /// Eşleşmenin bulunduğu satır.
    pub text: String,
}

/// Aranan metin ve seçenekleri.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// Aranan metin.
    pub text: String,
    /// Metin düzenli ifadedir.
    pub regex: bool,
    /// Büyük/küçük harf ayrılır.
    pub case: bool,
}

impl Query {
    /// Aramayı düzenli ifadeye çevirir; hatalı ifadede açıklama döner.
    pub fn compile(&self) -> Result<regex::Regex, String> {
        let p = if self.regex { self.text.clone() } else { regex::escape(&self.text) };
        regex::RegexBuilder::new(&p)
            .case_insensitive(!self.case)
            .multi_line(true)
            .build()
            .map_err(|_| s!("geçersiz düzenli ifade", "invalid regular expression").to_string())
    }
}

/// Aramanın durduğu sonuç sayısı.
pub const MAX_HITS: usize = 5000;

/// Yeni arama başlayınca eskisi `gen_id` üzerinden kendini durdurur.
pub fn search(root: PathBuf, files: Arc<Vec<String>>, q: Query, gen_id: Arc<AtomicU64>, out: Tx) {
    if let Some(l) = crate::remote::at(&root) {
        return crate::remote::search(l, files, q, gen_id, out);
    }
    let me = gen_id.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let Ok(re) = q.compile() else { return };
        let mut total = 0;
        let mut batch = Vec::new();
        for f in files.iter() {
            if gen_id.load(Ordering::Relaxed) != me {
                return;
            }
            let p = root.join(f);
            if std::fs::metadata(&p).map_or(true, |m| m.len() > 8 << 20) {
                continue;
            }
            let Ok(b) = std::fs::read(&p) else { continue };
            if b[..b.len().min(4096)].contains(&0) {
                continue;
            }
            for h in hits(f, &String::from_utf8_lossy(&b), &re) {
                batch.push(h);
                total += 1;
                if total >= MAX_HITS {
                    let _ = out.send(Msg::Search { generation: me, hits: batch, done: true });
                    return;
                }
            }
            if batch.len() >= 100 {
                let _ = out.send(Msg::Search {
                    generation: me,
                    hits: std::mem::take(&mut batch),
                    done: false,
                });
            }
        }
        let _ = out.send(Msg::Search { generation: me, hits: batch, done: true });
    });
}

/// Metindeki bütün eşleşmeler.
pub fn hits(path: &str, text: &str, re: &regex::Regex) -> Vec<Hit> {
    let mut out = Vec::new();
    for (i, l) in text.lines().enumerate() {
        for m in re.find_iter(l).filter(|m| !m.is_empty()) {
            let col = l[..m.start()].chars().count();
            out.push(Hit {
                path: path.into(),
                line: i,
                col,
                len: m.as_str().chars().count(),
                text: l.chars().take(400).collect(),
            });
        }
    }
    out
}

// ---- dizin ve izleme ----

/// Projedeki dosyaları ve izlenecek klasörleri toplar.
fn scan(root: &Path) -> (Vec<String>, BTreeSet<PathBuf>) {
    let mut files = Vec::new();
    let mut dirs = BTreeSet::from([root.to_path_buf()]);
    let depth = crate::app::shallow(root).then_some(1);
    for e in walker(root, false).max_depth(depth).build().flatten() {
        match e.file_type() {
            Some(t) if t.is_dir() => {
                dirs.insert(e.into_path());
            }
            Some(_) if files.len() < MAX_FILES => files.push(rel(root, e.path())),
            _ => {}
        }
    }
    files.sort();
    (files, dirs)
}

/// Proje iş parçacığına gönderilen komutlar.
pub enum ProjectCmd {
    /// Dosya listesini baştan tara.
    Rescan,
    /// Proje dışındaki açık dosyanın klasörünü de izle.
    Watch(PathBuf),
    /// Uzak alanda içeriği görünen klasörler.
    Dirs(Vec<PathBuf>),
    /// Uzak alanda değişimi izlenecek açık dosyalar.
    Docs(Vec<PathBuf>),
}

/// Dizini çıkarır, değişiklikleri izler. Yok sayılan klasörler (`target`, `node_modules`) izlenmez.
/// `root` yoksa (tek dosya) hiçbir şey taranmaz, yalnızca `Watch` ile verilen klasörler izlenir.
pub fn spawn(root: Option<PathBuf>, out: Tx) -> Sender<ProjectCmd> {
    if let Some(l) = root.as_deref().and_then(crate::remote::at) {
        return crate::remote::watch(l, out);
    }
    /// İş parçacığına gelen olaylar.
    enum Ev {
        /// Çalışma alanı kapandı.
        Stop,
        /// Arayüzden gelen komut.
        Cmd(ProjectCmd),
        /// Diskteki değişiklik.
        Fs(notify::Event),
    }
    let (tx, rx) = channel::<ProjectCmd>();
    std::thread::Builder::new()
        .name("project".into())
        .spawn(move || {
            let (ev_tx, ev_rx) = channel::<Ev>();
            let t2 = ev_tx.clone();
            std::thread::spawn(move || {
                for c in rx {
                    if t2.send(Ev::Cmd(c)).is_err() {
                        return;
                    }
                }
                let _ = t2.send(Ev::Stop);
            });
            let mut watcher =
                notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
                    if let Ok(e) = e
                        && !matches!(e.kind, EventKind::Access(_))
                    {
                        let _ = ev_tx.send(Ev::Fs(e));
                    }
                })
                .ok();
            let mut watched: HashSet<PathBuf> = HashSet::new();
            // Linux'ta klasörler tek tek izlenir; diğer sistemlerde kök özyinelemeli izlenir.
            let per_dir = cfg!(any(target_os = "linux", target_os = "android"));
            /// Klasörü izlemeye alır.
            fn watch(
                p: &Path,
                watched: &mut HashSet<PathBuf>,
                w: &mut Option<notify::RecommendedWatcher>,
                rec: bool,
            ) {
                if !watched.contains(p)
                    && let Some(w) = w
                    && w.watch(
                        p,
                        if rec { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive },
                    )
                    .is_ok()
                {
                    watched.insert(p.into());
                }
            }
            let bare = root.is_none();
            let root = root.unwrap_or_default();
            let git = root.join(".git");
            let mut rescan = true;
            let mut changed: BTreeSet<PathBuf> = BTreeSet::new();
            let mut lost: Vec<PathBuf> = Vec::new();
            loop {
                if std::mem::take(&mut rescan) && !bare {
                    let (files, dirs) = scan(&root);
                    if out.send(Msg::Files(Arc::new(files))).is_err() {
                        return;
                    }
                    if per_dir {
                        for d in &dirs {
                            watch(d, &mut watched, &mut watcher, false);
                        }
                        for d in [git.clone(), git.join("refs/heads")] {
                            if d.is_dir() {
                                watch(&d, &mut watched, &mut watcher, false);
                            }
                        }
                    } else {
                        watch(&root, &mut watched, &mut watcher, !crate::app::shallow(&root));
                    }
                }
                let Ok(first) = ev_rx.recv() else { return };
                let mut next = Some(first);
                // Art arda gelen yazmalar tek bildirimde toplanır.
                loop {
                    match next.take() {
                        Some(Ev::Stop) => return,
                        Some(Ev::Cmd(ProjectCmd::Rescan)) => rescan = true,
                        Some(Ev::Cmd(ProjectCmd::Watch(p))) => {
                            watch(&p, &mut watched, &mut watcher, false)
                        }
                        Some(Ev::Cmd(ProjectCmd::Dirs(_) | ProjectCmd::Docs(_))) => {}
                        Some(Ev::Fs(e)) => {
                            let structural = matches!(
                                e.kind,
                                EventKind::Create(_)
                                    | EventKind::Remove(_)
                                    | EventKind::Modify(notify::event::ModifyKind::Name(_))
                            );
                            // macOS, izleme başlayınca klasörün eski "oluşturuldu" olayını da gönderir;
                            // orada izleme yola bağlıdır ve yeniden kurulmaz.
                            let drops =
                                structural && (per_dir || !matches!(e.kind, EventKind::Create(_)));
                            for p in e.paths {
                                let in_git = p.starts_with(&git);
                                if in_git && p.extension().is_some_and(|e| e == "lock") {
                                    continue;
                                }
                                if structural && !in_git {
                                    rescan = true;
                                }
                                // Silinip yeniden oluşan klasörün izlemesi düşer; tekrar kurulmalı.
                                if drops
                                    && watched.remove(&p)
                                    && let Some(w) = &mut watcher
                                {
                                    let _ = w.unwatch(&p);
                                    lost.push(p.clone());
                                }
                                changed.insert(p);
                            }
                        }
                        None => {}
                    }
                    match ev_rx.recv_timeout(Duration::from_millis(60)) {
                        Ok(e) if changed.len() < 5000 => next = Some(e),
                        Ok(_) | Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                // Silinip hemen yeniden oluşan klasör izlenmeyi sürdürür.
                for p in lost.drain(..).filter(|p| p.is_dir()) {
                    let rec = !per_dir && p == root && !crate::app::shallow(&root);
                    watch(&p, &mut watched, &mut watcher, rec);
                }
                if !changed.is_empty()
                    && out
                        .send(Msg::FsChanged(std::mem::take(&mut changed).into_iter().collect()))
                        .is_err()
                {
                    return;
                }
            }
        })
        .expect("iş parçacığı");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Örnek dosyalı geçici proje.
    fn project() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (p, s) in [
            ("src/main.rs", "fn main() {\n    selam();\n}\n"),
            ("src/Işık kaynağı.rs", "fn selam() {} // selam\n"),
            ("target/x.rs", "selam"),
            (".gitignore", "target\n"),
            ("a.md", "# A"),
        ] {
            let p = t.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        }
        t
    }

    /// Silinip yeniden oluşan klasör izlenmeye devam eder.
    #[test]
    fn folder_watched_alone() {
        // Klasör için gelen "silindi/oluştu" olayı izlemeyi düşürür; klasör duruyorsa yeniden kurulmalı.
        let t = tempfile::tempdir().unwrap();
        let dir = crate::app::strip_unc(t.path().canonicalize().unwrap()).join("k");
        std::fs::create_dir(&dir).unwrap();
        let (tx, rx) = crate::test_channel();
        let cmd = spawn(None, tx);
        cmd.send(ProjectCmd::Watch(dir.clone())).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        std::fs::remove_dir(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        std::fs::write(dir.join("a"), "1").unwrap();
        let end = Instant::now() + Duration::from_secs(8);
        while Instant::now() < end {
            if let Ok(Msg::FsChanged(p)) = rx.recv_timeout(Duration::from_millis(100))
                && p.contains(&dir.join("a"))
            {
                return;
            }
        }
        panic!("değişiklik görülmedi");
    }

    /// Ağaç sıralanır, açılır, dosyaya kadar açılır.
    #[test]
    fn tree() {
        let t = project();
        let mut tree = Tree::new(t.path());
        let names = |t: &Tree| t.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        // Gizli klasörün kendisi de görünmez; içindeki `*` kuralıyla saklanan da gizlidir.
        for (d, f) in [(".venv", "a.py"), ("ortam", ".gitignore"), (".bos", "x")] {
            std::fs::create_dir(t.path().join(d)).unwrap();
            std::fs::write(t.path().join(d).join(f), "# pip\n*\n").unwrap();
        }
        tree.refresh();
        assert_eq!(names(&tree), ["src", "a.md"]);
        assert_eq!(tree.reveal(&t.path().join("src/main.rs")), Some(2));
        tree.show_hidden = true;
        tree.collapse();
        assert_eq!(names(&tree), [".bos", ".venv", "ortam", "src", "target", ".gitignore", "a.md"]);
    }

    /// Bulanık arama en iyi eşleşmeyi başa koyar.
    #[test]
    fn fuzzy_match() {
        let v = ["src/app/mod.rs", "src/main.rs", "README.md"];
        assert_eq!(fuzzy(v.into_iter(), "main", true, 9)[0].0, 1);
        assert_eq!(fuzzy(v.into_iter(), "", true, 9).len(), 3);
    }

    /// Dosyalar listelenir, aranır ve değişiklikler bildirilir.
    #[test]
    fn index_search_watch() {
        let t = project();
        let root = crate::app::strip_unc(t.path().canonicalize().unwrap());
        let (tx, rx) = crate::test_channel();
        let _cmd = spawn(Some(root.clone()), tx.clone());
        let Ok(Msg::Files(f)) = rx.recv_timeout(Duration::from_secs(5)) else { panic!() };
        assert_eq!(*f, [".gitignore", "a.md", "src/Işık kaynağı.rs", "src/main.rs"]);
        search(
            root.clone(),
            f,
            Query { text: "SELAM".into(), ..Default::default() },
            Arc::new(AtomicU64::new(0)),
            tx,
        );
        let Ok(Msg::Search { hits, done: true, .. }) = rx.recv_timeout(Duration::from_secs(5))
        else {
            panic!()
        };
        assert_eq!(hits.len(), 3);
        assert_eq!((hits[2].path.as_str(), hits[2].line, hits[2].col), ("src/main.rs", 1, 4));
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(root.join("src/yeni.rs"), "x").unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        let (mut fs, mut files) = (false, false);
        while Instant::now() < end && !(fs && files) {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Msg::FsChanged(p)) => fs |= p.contains(&root.join("src/yeni.rs")),
                Ok(Msg::Files(f)) => files |= f.contains(&"src/yeni.rs".into()),
                _ => {}
            }
        }
        assert!(fs && files);
    }
}
