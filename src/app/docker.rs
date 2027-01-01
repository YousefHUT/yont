//! Docker sekmesi: kapsayıcılar, imajlar, hacimler, ağlar ve compose projeleri. Portlar listesi de buradadır.

use super::overlay::{Item, Overlay, Picker};
use super::view::{fill, put};
use super::viewer::Viewer;
use super::*;
use crate::docker::{self, BUILT_IN, Container, Mark, Project, Runner, Snapshot, Stats};
use crate::ports::{self, Port};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer as Cells;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Sekmeye bakılırken listenin yenilenme aralığı.
const EVERY: Duration = Duration::from_secs(3);
/// Yük ölçümlerinin aralığı; ölçüm kendisi iki saniye sürer.
const STATS: Duration = Duration::from_secs(5);

/// Docker sekmesinin durumu.
#[derive(Default)]
pub struct View {
    /// Açık bölüm: kapsayıcılar, imajlar, hacimler, ağlar.
    part: usize,
    /// Seçili satır.
    sel: usize,
    /// Üstteki satır.
    scroll: usize,
    /// Yazılan süzgeç.
    query: String,
    /// Docker'ın son bilinen hâli.
    snap: Option<Snapshot>,
    /// Docker'a ulaşılamama nedeni.
    error: Option<String>,
    /// Çalışanların yükü.
    stats: Stats,
    /// Süren işler: nesnenin kimliği ve ne yapıldığı.
    busy: Vec<(String, String)>,
    /// Liste ve yük okunuyor.
    reading: (bool, bool),
    /// Sıradaki okumaların zamanı.
    due: (Option<Instant>, Option<Instant>),
}

/// Sekmedeki iş.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    /// Sekmeyi açar.
    Open,
    /// Bölüme geçer.
    Part(usize),
    /// Satırı seçer.
    Row(usize),
    /// Satırın menüsünü açar.
    Menu(usize),
    /// Komutu arka planda çalıştırır: (nesne, ne yapıldığı, argümanlar).
    Run(String, String, Vec<String>),
    /// Önce sorar, sonra çalıştırır: (soru, düğme, iş).
    Ask(String, String, Box<Do>),
    /// Komutu terminalde çalıştırır: (sekmenin adı, argümanlar, bitince bekle).
    Term(String, Vec<String>, bool),
    /// Nesnenin bütün bilgisini gösterir: (ad, argümanlar).
    Inspect(String, Vec<String>),
    /// Kapıyı tarayıcıda açar.
    Browse(u16),
    /// Dosyadaki satır düğmesi.
    Mark(PathBuf, Mark),
    /// Listeyi hemen yeniler.
    Refresh,
    /// Portlar listesini açar.
    Ports,
    /// Kapının menüsünü açar.
    Port(Port),
    /// Kapıyı dinleyen süreci kapatır.
    Stop(u32, String),
}

/// Sekmenin bir satırı.
enum Row {
    /// Compose projesi: (proje, çalışan, toplam).
    Project(Project, usize, usize),
    /// Kapsayıcı; projenin içindeyse girintilidir.
    Container(Container, bool),
    /// Öteki nesneler: (kimlik, ad, açıklama, soluk mu).
    Other(String, String, String, bool),
}

impl Row {
    /// Yenilemeler arasında değişmeyen kimliği.
    fn key(&self) -> (u8, String) {
        match self {
            Self::Project(p, ..) => (0, p.name.clone()),
            Self::Container(c, _) => (1, c.id.clone()),
            Self::Other(id, name, ..) => (2, format!("{id} {name}")),
        }
    }
}

/// Düğme: yazısı ve işi.
type Button = (&'static str, Do);

/// Metin dilimlerini argüman listesine çevirir.
fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// Bölümlerin adları.
fn parts() -> [&'static str; 4] {
    [
        s!("Kapsayıcılar", "Containers"),
        s!("İmajlar", "Images"),
        s!("Hacimler", "Volumes"),
        s!("Ağlar", "Networks"),
    ]
}

/// Projenin compose komutu.
fn of(p: &Project, what: &[&str]) -> Vec<String> {
    let mut v = docker::compose(p);
    v.extend(args(what));
    v
}

/// Satırın düğmeleri, soldan sağa. Yer yetmezse soldakiler düşer; hepsi menüde de vardır.
fn buttons(r: &Row) -> Vec<Button> {
    match r {
        Row::Project(p, up, _) => {
            let term = |w: &[&str]| Do::Term(format!("compose {}", p.name), of(p, w), true);
            let mut v = vec![(s!("Yeniden derle", "Rebuild"), term(&["up", "-d", "--build"]))];
            if *up > 0 {
                let t = s!("durduruluyor", "stopping").to_string();
                v.push((s!("Durdur", "Stop"), Do::Run(p.name.clone(), t, of(p, &["stop"]))));
                v.push((s!("Günlük", "Logs"), term(&["logs", "-f", "--tail", "200"])));
            } else {
                v.push((s!("Başlat", "Start"), term(&["up", "-d"])));
            }
            v
        }
        Row::Container(c, _) => {
            let run = |t: &str, w: &str| Do::Run(c.id.clone(), t.into(), args(&[w, &c.id]));
            let logs =
                Do::Term(c.name.clone(), args(&["logs", "-f", "--tail", "500", &c.id]), true);
            if c.up() {
                vec![
                    (s!("Durdur", "Stop"), run(s!("durduruluyor", "stopping"), "stop")),
                    (s!("Günlük", "Logs"), logs),
                    (s!("Kabuk", "Shell"), shell(c)),
                ]
            } else {
                vec![
                    (s!("Başlat", "Start"), run(s!("başlatılıyor", "starting"), "start")),
                    (s!("Günlük", "Logs"), logs),
                ]
            }
        }
        Row::Other(..) => Vec::new(),
    }
}

/// Kapsayıcının içinde kabuk açar: `bash` yoksa `sh`.
fn shell(c: &Container) -> Do {
    let find = "command -v bash >/dev/null 2>&1 && exec bash; exec sh";
    Do::Term(c.name.clone(), args(&["exec", "-it", &c.id, "sh", "-c", find]), false)
}

/// Nesneyi silmeyi soran iş.
fn remove(id: &str, text: String, what: &[&str]) -> Do {
    let run = Do::Run(id.into(), s!("siliniyor", "removing").into(), args(what));
    Do::Ask(text, s!("Sil", "Delete").into(), Box::new(run))
}

impl App {
    /// Kullanılacak `docker`: elle girilmiş yol, kurulu Docker ya da Podman; uzak alanda oradaki.
    fn docker(&self) -> Option<Runner> {
        if let Some(l) = &self.far.link {
            let has = |n: &&&str| l.info.tools.contains_key(**n);
            let prog = ["docker", "podman"].iter().find(has)?.to_string();
            return Some(Runner { prog, far: Some(l.clone()) });
        }
        let env = crate::run::Env::system();
        let own = self.state.programs.get("docker").filter(|p| p.is_file()).cloned();
        let p = own.or_else(|| env.which("docker")).or_else(|| env.which("podman"))?;
        Some(Runner { prog: p.to_string_lossy().into_owned(), far: None })
    }

    /// Sekme görünüyor.
    fn docker_shown(&self) -> bool {
        self.front && self.panes.iter().any(|p| matches!(p.tabs.get(p.active), Some(Tab::Docker)))
    }

    /// Sekmenin sıradaki yenilenme zamanı. Sekme görünmüyorsa hiçbir şey okunmaz.
    pub(super) fn docker_deadline(&self) -> Option<Instant> {
        let v = self.docker_shown().then_some(&self.docker_view)?;
        // Hiç okunmadıysa hemen okunur.
        let at =
            |due: Option<Instant>, busy: bool| (!busy).then(|| due.unwrap_or_else(Instant::now));
        [at(v.due.0, v.reading.0), at(v.due.1, v.reading.1)].into_iter().flatten().min()
    }

    /// Zamanı gelen okumaları başlatır.
    pub(super) fn docker_tick(&mut self) {
        if !self.docker_shown() {
            return;
        }
        let now = Instant::now();
        let v = &self.docker_view;
        // Uzun süre dokunulmayan pencere Docker'ı yoklamaz; ilk tuşta sürer.
        let rest = self.used.elapsed() > Duration::from_secs(600);
        let want = |due: Option<Instant>, busy: bool| !busy && due.is_none_or(|d| d <= now);
        let (list, stats) = (want(v.due.0, v.reading.0), want(v.due.1, v.reading.1));
        if rest {
            self.docker_view.due = (Some(now + EVERY), Some(now + STATS));
            return;
        }
        if list {
            self.docker_read();
        }
        let up =
            self.docker_view.snap.as_ref().is_some_and(|s| s.containers.iter().any(Container::up));
        if let Some(r) = self.docker().filter(|_| stats && up && self.docker_view.part == 0) {
            self.docker_view.reading.1 = true;
            self.job(
                move || r.stats(),
                |a, s| {
                    let v = &mut a.docker_view;
                    (v.stats, v.reading.1, v.due.1) = (s, false, Some(Instant::now() + STATS));
                },
            );
        } else if stats {
            self.docker_view.due.1 = Some(now + STATS);
        }
    }

    /// Listeyi okutur.
    fn docker_read(&mut self) {
        let Some(r) = self.docker() else {
            let v = &mut self.docker_view;
            v.error = Some(match &self.far.link {
                Some(l) => {
                    let (label, h) = ("docker", l.host.clone());
                    f!("{label} {h} üzerinde kurulu değil", "{label} is not installed on {h}"; label, h)
                }
                None => crate::tools::missing("docker"),
            });
            v.due.0 = Some(Instant::now() + EVERY);
            return;
        };
        self.docker_view.reading.0 = true;
        let root = (!self.empty).then(|| self.root.clone());
        self.job(
            move || r.snapshot(root.and_then(|d| docker::compose_file(&d)).as_deref()),
            |a, r| {
                let was = a.docker_rows().get(a.docker_view.sel).map(Row::key);
                let v = &mut a.docker_view;
                (v.reading.0, v.due.0) = (false, Some(Instant::now() + EVERY));
                match r {
                    Ok(s) => (v.snap, v.error) = (Some(s), None),
                    Err(e) => (v.snap, v.error) = (None, Some(e)),
                }
                if v.stats.is_empty() {
                    v.due.1 = None;
                }
                // Satırlar yer değiştirse de aynı nesne seçili kalır.
                if let Some(i) = was.and_then(|k| a.docker_rows().iter().position(|r| r.key() == k))
                {
                    a.docker_view.sel = i;
                }
            },
        );
    }

    /// Açık bölümün, süzgece uyan satırları.
    fn docker_rows(&self) -> Vec<Row> {
        let v = &self.docker_view;
        let Some(s) = &v.snap else { return Vec::new() };
        let words: Vec<String> = v.query.split_whitespace().map(str::to_lowercase).collect();
        let hit = |t: &str| {
            let t = t.to_lowercase();
            words.iter().all(|w| t.contains(w.as_str()))
        };
        let other =
            |id: &str, name: &str, note: String, dim| Row::Other(id.into(), name.into(), note, dim);
        match v.part {
            0 => {
                let mut out = Vec::new();
                let text =
                    |c: &Container| format!("{} {} {} {}", c.name, c.image, c.project, c.status);
                for p in &s.projects {
                    let all = || s.containers.iter().filter(|c| c.project == p.name);
                    let own: Vec<Row> = all()
                        .filter(|c| hit(&text(c)))
                        .map(|c| Row::Container(c.clone(), true))
                        .collect();
                    if own.is_empty() && !hit(&p.name) {
                        continue;
                    }
                    let up = all().filter(|c| c.up()).count();
                    out.push(Row::Project(p.clone(), up, all().count()));
                    out.extend(own);
                }
                let alone = s.containers.iter().filter(|c| c.project.is_empty() && hit(&text(c)));
                out.extend(alone.map(|c| Row::Container(c.clone(), false)));
                out
            }
            1 => s
                .images
                .iter()
                .filter(|i| hit(&i.name))
                .map(|i| other(&i.id, &i.name, format!("{}  ·  {}", i.size, i.age), i.dangling))
                .collect(),
            2 => s
                .volumes
                .iter()
                .filter(|x| hit(&x.name))
                .map(|x| {
                    let free = if x.unused { s!("kullanılmıyor", "not in use") } else { "" };
                    other(&x.name, &x.name, free.into(), x.unused)
                })
                .collect(),
            _ => s
                .networks
                .iter()
                .filter(|n| hit(&n.name))
                .map(|n| other(&n.id, &n.name, n.driver.clone(), BUILT_IN.contains(&&*n.name)))
                .collect(),
        }
    }

    /// Sekmedeki işi yapar.
    pub fn docker_do(&mut self, d: Do) {
        match d {
            Do::Open => {
                let has = self.panes.iter().enumerate().find_map(|(k, p)| {
                    Some((k, p.tabs.iter().position(|t| matches!(t, Tab::Docker))?))
                });
                match has {
                    Some((k, i)) => {
                        self.pane = k;
                        self.panes[k].active = i;
                    }
                    None => self.push_tab(Tab::Docker),
                }
                (self.focus, self.drawer) = (Focus::Editor, false);
                self.docker_view.due = (None, None);
                self.docker_tick();
            }
            Do::Part(i) => {
                let v = &mut self.docker_view;
                (v.part, v.sel, v.scroll) = (i, 0, 0);
                v.query.clear();
            }
            Do::Row(i) => self.docker_view.sel = i,
            Do::Menu(i) => self.docker_menu(i),
            Do::Run(id, what, a) => self.docker_run(id, what, a),
            Do::Ask(text, yes, then) => {
                self.confirm(
                    text,
                    vec![(s!("Vazgeç", "Cancel"), Act::None), (&yes, Act::Docker(*then))],
                );
            }
            Do::Term(name, a, wait) => self.docker_term(&name, &a, wait, None),
            Do::Inspect(name, a) => self.docker_inspect(name, a),
            Do::Browse(p) => self.open_url(&format!("http://localhost:{p}")),
            Do::Mark(p, m) => self.docker_mark(&p, &m),
            Do::Refresh => {
                self.docker_view.due.0 = None;
                self.docker_tick();
            }
            Do::Ports => self.ports_list(),
            Do::Port(p) => self.port_menu(&p),
            Do::Stop(pid, name) => {
                let far = self.far.link.clone();
                self.job(
                    move || ports::stop(pid, far.as_deref()),
                    move |a, r| match r {
                        Ok(()) => {
                            a.say(Level::Good, f!("{name} kapatıldı", "{name} was stopped"; name))
                        }
                        Err(e) => a.say(Level::Bad, e),
                    },
                );
            }
        }
    }

    /// Komutu arka planda çalıştırır; bu sırada satırda ne yapıldığı yazar.
    fn docker_run(&mut self, id: String, what: String, a: Vec<String>) {
        let Some(r) = self.docker() else { return };
        self.docker_view.busy.push((id.clone(), what));
        self.job(
            move || r.run(&a.iter().map(String::as_str).collect::<Vec<_>>()),
            move |a, r| {
                a.docker_view.busy.retain(|b| b.0 != id);
                if let Err(e) = r {
                    a.say(Level::Bad, e);
                }
                a.docker_do(Do::Refresh);
            },
        );
    }

    /// Komutu terminal sekmesinde çalıştırır. `wait` ise çıktı, kullanıcı kapatana kadar ekranda kalır.
    fn docker_term(&mut self, name: &str, a: &[String], wait: bool, dir: Option<&Path>) {
        let Some(r) = self.docker() else {
            return self.tool_missing("docker", None);
        };
        let a: Vec<&str> = a.iter().map(String::as_str).collect();
        let line = r.line(&a);
        let end = s!("Bitti · Enter kapatır", "Finished · Enter closes");
        let (sh, flag, cmd) = if cfg!(windows) {
            let cmd = if wait { format!("{line} & echo. & echo {end} & pause >nul") } else { line };
            ("cmd.exe", "/C", cmd)
        } else {
            let tail =
                format!("; printf '\\n\\033[2m%s\\033[0m' {}; read _", crate::run::quote(end));
            (terminal::sh(), "-c", if wait { line + &tail } else { line })
        };
        let size = (self.term_area.height.max(10), self.term_area.width.max(80));
        let (id, dir) = (self.id(), dir.unwrap_or(&self.root).to_path_buf());
        match Terminal::spawn(id, sh, &[flag, &cmd], &dir, &[], size, self.tx.clone()) {
            Ok(mut t) => {
                t.set_colors(self.theme.fg, self.theme.deep);
                t.fixed = Some(format!("◫ {name}"));
                self.terms.push(t);
                self.term = self.terms.len() - 1;
                (self.term_open, self.focus) = (true, Focus::Terminal);
                // Başlatılan kapsayıcı listede hemen görünsün.
                self.docker_view.due.0 = Some(Instant::now() + Duration::from_secs(1));
            }
            Err(e) => self.say(Level::Bad, e),
        }
    }

    /// `inspect` çıktısını salt okunur sekmede gösterir.
    fn docker_inspect(&mut self, name: String, a: Vec<String>) {
        let Some(r) = self.docker() else { return };
        self.job(
            move || r.run(&a.iter().map(String::as_str).collect::<Vec<_>>()),
            move |a, r| match r {
                Ok(t) => {
                    let v = Viewer::text(name, t.trim_end(), &a.theme);
                    a.show_viewer(v);
                }
                Err(e) => a.say(Level::Bad, e),
            },
        );
    }

    /// Compose ya da Dockerfile satırındaki düğme. Kaydedilmemiş dosya önce kaydedilir.
    fn docker_mark(&mut self, p: &Path, m: &Mark) {
        let id = self.docs.iter().find(|d| d.d.path.as_deref() == Some(p)).map(|d| d.d.id);
        if let Some(id) = id.filter(|i| self.doc(*i).is_some_and(|d| d.d.is_dirty()))
            && !self.save(id, false)
        {
            return;
        }
        let dir = p.parent().unwrap_or(&self.root).to_path_buf();
        let far = |p: &Path| match &self.far.link {
            Some(l) => l.far(p),
            None => p.to_string_lossy().into_owned(),
        };
        let (file, at) = (far(p), far(&dir));
        let name = docker::image_name(&dir);
        let (title, a) = match m {
            Mark::All => (format!("compose {name}"), args(&["compose", "-f", &file, "up", "-d"])),
            Mark::Service(x) => (x.clone(), args(&["compose", "-f", &file, "up", "-d", x])),
            Mark::Build => (name.clone(), args(&["build", "-t", &name, "-f", &file, &at])),
        };
        self.docker_term(&title, &a, true, Some(&dir));
    }

    /// Satırın bütün işleri.
    fn docker_menu(&mut self, i: usize) {
        self.docker_view.sel = i;
        let rows = self.docker_rows();
        let Some(r) = rows.get(i) else { return };
        let item = |t: &str, d: Do| Item::new(t, "", Act::Docker(d));
        let sep = || Item::new(super::menus::SEPARATOR, "", Act::None);
        let mut v: Vec<Item> = buttons(r).into_iter().map(|(t, d)| item(t, d)).collect();
        match r {
            Row::Project(p, ..) => {
                let run = |t: &str, w: &[&str]| Do::Run(p.name.clone(), t.into(), of(p, w));
                v.push(item(
                    s!("Yeniden başlat", "Restart"),
                    run(s!("yeniden başlatılıyor", "restarting"), &["restart"]),
                ));
                let first = p.files.split(',').next().unwrap_or("").to_string();
                if !first.is_empty() {
                    let at = self
                        .far
                        .link
                        .as_ref()
                        .map_or_else(|| first.clone().into(), |l| l.near(&first));
                    v.push(Item::new(
                        s!("Compose dosyasını aç", "Open the compose file"),
                        "",
                        Act::Open(at, None),
                    ));
                }
                v.push(sep());
                let n = &p.name;
                let text = f!(
                    "{n} projesinin kapsayıcıları ve ağı silinsin mi?\nHacimlerdeki veriler kalır.",
                    "Remove the containers and network of {n}?\nData in volumes is kept."; n);
                let run = run(s!("kaldırılıyor", "removing"), &["down"]);
                v.push(item(
                    s!("Kaldır…", "Remove…"),
                    Do::Ask(text, s!("Kaldır", "Remove").into(), Box::new(run)),
                ));
            }
            Row::Container(c, _) => {
                let run = |t: &str, w: &str| Do::Run(c.id.clone(), t.into(), args(&[w, &c.id]));
                if c.up() {
                    v.push(item(
                        s!("Yeniden başlat", "Restart"),
                        run(s!("yeniden başlatılıyor", "restarting"), "restart"),
                    ));
                }
                // Uzaktaki kapı bu bilgisayarın tarayıcısında açılmaz.
                for (p, ..) in c.ports.iter().filter(|p| p.2 && self.far.link.is_none()).take(6) {
                    v.push(item(
                        &f!("Tarayıcıda aç: {p}", "Open in the browser: {p}"; p),
                        Do::Browse(*p),
                    ));
                }
                v.push(sep());
                v.push(item(
                    s!("Ayrıntılar", "Details"),
                    Do::Inspect(c.name.clone(), args(&["inspect", &c.id])),
                ));
                v.push(Item::new(
                    s!("Kimliğini kopyala", "Copy ID"),
                    "",
                    Act::CopyText(c.id.clone()),
                ));
                if !c.up() {
                    let n = &c.name;
                    let text = f!(
                        "{n} kapsayıcısı silinsin mi?\nİçinde değişen dosyalar gider, hacimlerdeki veriler kalır.",
                        "Delete the container {n}?\nFiles changed inside it are lost, data in volumes is kept."; n);
                    v.push(item(s!("Sil…", "Delete…"), remove(&c.id, text, &["rm", &c.id])));
                }
            }
            Row::Other(id, name, ..) => {
                let kind = ["", "image", "volume", "network"][self.docker_view.part];
                if kind == "image" {
                    v.push(item(
                        s!("Terminalde çalıştır", "Run in the terminal"),
                        Do::Term(name.clone(), args(&["run", "--rm", "-it", id]), true),
                    ));
                }
                v.push(item(
                    s!("Ayrıntılar", "Details"),
                    Do::Inspect(name.clone(), args(&[kind, "inspect", id])),
                ));
                v.push(Item::new(
                    s!("Adını kopyala", "Copy name"),
                    "",
                    Act::CopyText(name.clone()),
                ));
                let text = match kind {
                    "image" => f!("{name} imajı silinsin mi?", "Delete the image {name}?"; name),
                    "volume" => f!(
                        "{name} hacmi silinsin mi?\nİçindeki bütün veriler silinir, geri alınamaz.",
                        "Delete the volume {name}?\nAll data in it is deleted and cannot be recovered."; name),
                    _ => f!("{name} ağı silinsin mi?", "Delete the network {name}?"; name),
                };
                if !BUILT_IN.contains(&name.as_str()) || kind != "network" {
                    // Adı olan imajda yalnızca o etiket silinir.
                    let what = if kind == "image" && name.contains(':') { name } else { id };
                    v.push(item(s!("Sil…", "Delete…"), remove(id, text, &[kind, "rm", what])));
                }
            }
        }
        let y = self.docker_line(i).unwrap_or(2);
        let x = self.panes[self.pane].area.right().saturating_sub(36);
        self.menu((x, y), v);
    }

    /// Satırın ekrandaki yeri.
    fn docker_line(&self, i: usize) -> Option<u16> {
        let own = |h: &&(Rect, Hit)| h.1 == Hit::Act(Act::Docker(Do::Row(i)));
        self.hits.iter().find(own).map(|h| h.0.y + 1)
    }

    /// Kullanılmayanları temizleyen iş; temizlenecek bir şey yoksa `None`.
    fn docker_prune(&self) -> Option<Do> {
        let s = self.docker_view.snap.as_ref()?;
        let (names, kind): (Vec<String>, _) = match self.docker_view.part {
            0 => {
                let off = |c: &&Container| !c.up() && c.project.is_empty();
                // Compose projelerinin duran kapsayıcıları da silinirdi; yalnızca listelenenler silinir.
                (s.containers.iter().filter(off).map(|c| c.name.clone()).collect(), "rm")
            }
            1 => (s.images.iter().filter(|i| i.dangling).map(|i| i.id.clone()).collect(), "rmi"),
            _ => return None,
        };
        if names.is_empty() {
            return None;
        }
        let n = names.len();
        let list = names.iter().take(8).cloned().collect::<Vec<_>>().join("\n");
        let more = if n > 8 { "\n…" } else { "" };
        let text = if kind == "rm" {
            f!("Duran {n} kapsayıcı silinsin mi?", "Delete {n} stopped containers?"; n)
        } else {
            f!("Adı kalmamış {n} imaj silinsin mi?", "Delete {n} untagged images?"; n)
        };
        let mut a = args(&[kind]);
        a.extend(names);
        let run = Do::Run(String::new(), s!("siliniyor", "removing").into(), a);
        Some(Do::Ask(format!("{text}\n{list}{more}"), s!("Sil", "Delete").into(), Box::new(run)))
    }

    /// Sekmenin tuşları; işlenmeyen tuşta `false`.
    pub(super) fn docker_key(&mut self, k: &KeyEvent, cmd: Option<Command>) -> bool {
        let rows = self.docker_rows();
        let n = rows.len();
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let page = self.panes[self.pane].area.height.saturating_sub(4).max(1) as usize;
        let v = &mut self.docker_view;
        v.sel = v.sel.min(n.saturating_sub(1));
        let turn = |v: &View, by: usize| Do::Part((v.part + by) % 4);
        match k.code {
            _ if cmd == Some(Command::Find) => {}
            KeyCode::Up => v.sel = v.sel.saturating_sub(1),
            KeyCode::Down => v.sel = (v.sel + 1).min(n.saturating_sub(1)),
            KeyCode::PageUp => v.sel = v.sel.saturating_sub(page),
            KeyCode::PageDown => v.sel = (v.sel + page).min(n.saturating_sub(1)),
            KeyCode::Home => v.sel = 0,
            KeyCode::End => v.sel = n.saturating_sub(1),
            KeyCode::Tab | KeyCode::Right if plain && k.modifiers.is_empty() => {
                let d = turn(v, 1);
                self.docker_do(d);
            }
            KeyCode::BackTab | KeyCode::Left if plain => {
                let d = turn(v, 3);
                self.docker_do(d);
            }
            KeyCode::Enter if n > 0 => {
                let i = v.sel;
                self.docker_menu(i);
            }
            KeyCode::Delete if n > 0 => {
                // Silme de menüdeki soruyu sorar.
                let i = v.sel;
                self.docker_menu(i);
                let last = match self.overlay.take() {
                    Some(Overlay::Pick(p)) => p.items.into_iter().next_back().map(|i| i.act),
                    _ => None,
                };
                match last {
                    Some(Act::Docker(d @ Do::Ask(..))) => self.docker_do(d),
                    _ => self.say(
                        Level::Info,
                        s!(
                            "Çalışan kapsayıcı önce durdurulmalı",
                            "Stop the running container first"
                        ),
                    ),
                }
            }
            KeyCode::Esc if !v.query.is_empty() => v.query.clear(),
            KeyCode::Backspace => {
                v.query.pop();
            }
            KeyCode::Char(c) if plain && (c != ' ' || !v.query.is_empty()) => {
                v.query.push(c);
                v.sel = 0;
            }
            _ => return cmd.is_none(),
        }
        true
    }

    /// Tekerlekle kaydırır.
    pub(super) fn docker_wheel(&mut self, d: isize) {
        let n = self.docker_rows().len() as isize;
        let v = &mut self.docker_view;
        v.sel = (v.sel as isize + d).clamp(0, (n - 1).max(0)) as usize;
    }

    /// Sekmeyi çizer.
    pub(super) fn draw_docker(&mut self, c: &mut Cells, r: Rect) {
        let t = self.theme;
        let base = Style::new().bg(t.bg);
        fill(c, r, base.fg(t.fg));
        let bar = Rect { height: 1, ..r };
        fill(c, bar, Style::new().bg(t.panel));
        let snap = self.docker_view.snap.clone().unwrap_or_default();
        let count =
            [snap.containers.len(), snap.images.len(), snap.volumes.len(), snap.networks.len()];
        let mut x = r.x;
        for (i, p) in parts().into_iter().enumerate() {
            let on = i == self.docker_view.part;
            let st = Style::new().bg(if on { t.raised } else { t.panel });
            let st = if on { st.fg(t.accent).add_modifier(Modifier::BOLD) } else { st.fg(t.sub) };
            let w = put(c, x, r.y, r.right().saturating_sub(x), &format!(" {p} {} ", count[i]), st);
            self.hits.push((Rect { x, width: w, ..bar }, Hit::Act(Act::Docker(Do::Part(i)))));
            x += w;
        }
        // Sağda süzgeç ya da bölümün işi.
        let rest = Rect { x, width: r.right().saturating_sub(x + 1), ..bar };
        let st = Style::new().bg(t.panel);
        if !self.docker_view.query.is_empty() {
            let q = format!("⌕ {}▏", self.docker_view.query);
            let w = (q.width() as u16).min(rest.width);
            put(c, rest.right() - w, r.y, w, &q, st.fg(t.fg));
        } else if let Some(d) = self.docker_prune() {
            let b = s!(" Kullanılmayanları sil… ", " Delete unused… ").to_string();
            self.buttons(c, rest, vec![(b, st.fg(t.dim), Act::Docker(d))]);
        }
        let body = Rect { y: r.y + 1, height: r.height.saturating_sub(1), ..r };
        if let Some(e) = self.docker_view.error.clone() {
            let tip = docker::advice(&e).unwrap_or("");
            let lines = [e.as_str()].into_iter().chain(tip.lines());
            for (i, l) in lines.enumerate().take(body.height.saturating_sub(1) as usize) {
                let col = if i == 0 { t.red } else { t.sub };
                put(c, r.x + 2, body.y + 1 + i as u16, r.width.saturating_sub(3), l, base.fg(col));
            }
            return;
        }
        if self.docker_view.snap.is_none() {
            put(c, r.x + 2, body.y + 1, r.width - 2, s!("Okunuyor…", "Loading…"), base.fg(t.dim));
            return;
        }
        let rows = self.docker_rows();
        if rows.is_empty() {
            let m = if self.docker_view.query.is_empty() {
                s!("Burada bir şey yok", "Nothing here")
            } else {
                s!("Eşleşme yok", "No matches")
            };
            put(c, r.x + 2, body.y + 1, r.width - 2, m, base.fg(t.dim));
            return;
        }
        let h = body.height as usize;
        let v = &mut self.docker_view;
        v.sel = v.sel.min(rows.len() - 1);
        v.scroll = v.scroll.clamp((v.sel + 1).saturating_sub(h), v.sel);
        let (sel, scroll) = (v.sel, v.scroll);
        // Ad sütunu en uzun ada göre açılır, ama satırın yarısını geçmez.
        let name = |r: &Row| match r {
            Row::Project(p, ..) => p.name.width(),
            Row::Container(c, inner) => c.name.width() + 2 * usize::from(*inner),
            Row::Other(_, n, ..) => n.width(),
        };
        let wide =
            rows.iter().map(name).max().unwrap_or(0).min(r.width as usize * 2 / 5).max(8) as u16;
        for (i, row) in rows.iter().enumerate().skip(scroll).take(h) {
            let line = Rect { y: body.y + (i - scroll) as u16, height: 1, ..body };
            self.docker_row(c, line, i, row, i == sel, wide);
        }
        super::editor_view::scrollbar(
            c,
            Rect { x: r.right() - 1, width: 1, ..body },
            rows.len(),
            scroll,
            h,
            &t,
        );
    }

    /// Bir satırı, düğmeleriyle çizer.
    fn docker_row(&mut self, c: &mut Cells, line: Rect, i: usize, row: &Row, on: bool, wide: u16) {
        let t = self.theme;
        let bg = Style::new().bg(if on { t.raised } else { t.bg });
        fill(c, line, bg);
        self.hits.push((line, Hit::Act(Act::Docker(Do::Row(i)))));
        // Düğmeler yalnızca seçili satırda öne çıkar.
        let b = if on { bg.bg(t.select).fg(t.fg) } else { bg.bg(t.panel).fg(t.sub) };
        let mut all: Vec<(String, Style, Act)> =
            buttons(row).into_iter().map(|(s, d)| (format!(" {s} "), b, Act::Docker(d))).collect();
        all.push((" ⋯ ".into(), b, Act::Docker(Do::Menu(i))));
        // Ada yer kalsın diye dar bölmede yalnızca `⋯` durur.
        let need: usize = all.iter().map(|b| b.0.width() + 1).sum();
        if (line.width as usize) < need + wide as usize + 8 {
            all.drain(..all.len() - 1);
        }
        let inner = Rect { width: line.width.saturating_sub(2), ..line };
        let end = line.x + self.buttons(c, inner, all);
        let mut x = line.x + 1;
        let mut cell = |x: &mut u16, w: u16, s: &str, st: Style| {
            let room = end.saturating_sub(*x);
            if room > 1 {
                let k = put(c, *x, line.y, w.min(room - 1), s, st);
                *x += if w == u16::MAX { k } else { w } + 2;
            }
        };
        let id = match row {
            Row::Project(p, ..) => &p.name,
            Row::Container(c, _) => &c.id,
            Row::Other(id, ..) => id,
        };
        let busy = self.docker_view.busy.iter().find(|b| b.0 == *id).map(|b| format!("{}…", b.1));
        match row {
            Row::Project(p, up, n) => {
                let col = if *up == 0 {
                    t.faint
                } else if up == n {
                    t.green
                } else {
                    t.yellow
                };
                cell(&mut x, 1, "◈", bg.fg(col));
                x -= 1;
                let st = bg.fg(t.accent).add_modifier(Modifier::BOLD);
                cell(&mut x, wide, &p.name, st);
                let note = busy.unwrap_or_else(|| match n {
                    0 => s!("compose · henüz başlatılmadı", "compose · not started yet").into(),
                    _ => f!("compose · {up}/{n} çalışıyor", "compose · {up}/{n} running"; up, n),
                });
                cell(&mut x, u16::MAX, &note, bg.fg(t.sub));
            }
            Row::Container(k, inner) => {
                let (dot, col) = match k.state.as_str() {
                    "running" if k.status.contains("unhealthy") => ("●", t.red),
                    "running" => ("●", t.green),
                    "paused" | "restarting" => ("●", t.yellow),
                    _ => ("○", t.faint),
                };
                x += 2 * u16::from(*inner);
                cell(&mut x, 1, dot, bg.fg(col));
                x -= 1;
                let st = bg.fg(if k.up() { t.fg } else { t.sub });
                cell(&mut x, wide - 2 * u16::from(*inner), &k.name, st);
                if let Some(b) = busy {
                    return cell(&mut x, u16::MAX, &b, bg.fg(t.orange));
                }
                let ports: Vec<String> = k
                    .ports
                    .iter()
                    .take(3)
                    .map(|(a, b, _)| if a == b { a.to_string() } else { format!("{a}→{b}") })
                    .collect();
                if let Some((cpu, mem)) = self.docker_view.stats.get(&k.id).filter(|_| k.up()) {
                    cell(&mut x, 7, cpu, bg.fg(t.yellow));
                    cell(&mut x, 9, mem, bg.fg(t.orange));
                } else if k.up() {
                    x += 20;
                }
                if !ports.is_empty() {
                    cell(&mut x, u16::MAX, &ports.join(" "), bg.fg(t.blue));
                }
                cell(&mut x, u16::MAX, &k.image, bg.fg(t.dim));
                cell(&mut x, u16::MAX, &k.status, bg.fg(t.faint));
            }
            Row::Other(_, n, note, dim) => {
                cell(&mut x, wide, n, bg.fg(if *dim { t.dim } else { t.fg }));
                cell(&mut x, u16::MAX, &busy.unwrap_or_else(|| note.clone()), bg.fg(t.dim));
            }
        }
    }

    // ---- portlar ----

    /// Dinlenen kapıları okuyup listeler. Docker kapıları kapsayıcının adıyla yazılır.
    fn ports_list(&mut self) {
        let (far, docker) = (self.far.link.clone(), self.docker());
        self.say(Level::Info, s!("Portlar okunuyor…", "Reading ports…"));
        self.job(
            move || {
                let all = ports::list(far.as_deref())?;
                let snap = docker.and_then(|d| d.snapshot(None).ok()).unwrap_or_default();
                Ok::<_, String>((all, snap))
            },
            |a, r: Result<(Vec<Port>, Snapshot), String>| {
                let (all, snap) = match r {
                    Ok(x) => x,
                    Err(e) => return a.say(Level::Bad, e),
                };
                a.toast = None;
                if all.is_empty() {
                    return a.say(Level::Info, s!("Dinlenen kapı yok", "No ports are in use"));
                }
                let items = all
                    .into_iter()
                    .map(|mut p| {
                        let own = |c: &&Container| c.up() && c.ports.iter().any(|x| x.0 == p.port);
                        let c =
                            snap.containers.iter().find(own).map(|c| format!("docker: {}", c.name));
                        if let Some(c) = c {
                            // Kapıyı Docker açar; kapatmak kapsayıcıyı durdurmaktır.
                            (p.name, p.pid) = (c, None);
                        }
                        let who = if p.name.is_empty() {
                            s!("başka kullanıcının", "another user's")
                        } else {
                            &p.name
                        };
                        let label = format!("{:<6} {who}", p.port);
                        let note = if p.local {
                            s!("yalnızca bu bilgisayar", "this computer only")
                        } else {
                            ""
                        };
                        Item::new(label, note, Act::Docker(Do::Port(p)))
                    })
                    .collect();
                a.overlay = Some(Overlay::Pick(Picker::list(s!("Portlar", "Ports"), items)));
            },
        );
    }

    /// Seçilen kapıyla yapılabilecekler.
    fn port_menu(&mut self, p: &Port) {
        let mut v = Vec::new();
        if self.far.link.is_none() {
            let t = s!("Tarayıcıda aç", "Open in the browser");
            v.push(Item::new(t, format!("localhost:{}", p.port), Act::Docker(Do::Browse(p.port))));
        }
        v.push(Item::new(
            s!("Kopyala", "Copy"),
            p.port.to_string(),
            Act::CopyText(p.port.to_string()),
        ));
        if let Some(pid) = p.pid {
            let name = &p.name;
            let text = f!(
                "{name} ({pid}) kapatılsın mı?\nKaydedilmemiş işi varsa kaybolabilir.",
                "Stop {name} ({pid})?\nAny unsaved work in it may be lost."; name, pid);
            let yes = s!("Kapat", "Stop").to_string();
            let ask = Do::Ask(text, yes, Box::new(Do::Stop(pid, name.clone())));
            v.push(Item::new(
                s!("Programı kapat…", "Stop the program…"),
                name.clone(),
                Act::Docker(ask),
            ));
        }
        let title = format!("{} · {}", p.port, p.name);
        self.overlay = Some(Overlay::Pick(Picker::list(title.trim_end_matches(" · "), v)));
    }

    // ---- satır düğmeleri ----

    /// Compose ve Dockerfile'da satır sonuna düğme çizer.
    pub(super) fn draw_marks(&mut self, c: &mut Cells, k: usize, id: u64) {
        let Some((p, text)) = self.doc(id).and_then(|d| {
            let p = d.d.path.clone()?;
            let own = docker::is_compose(&p) || docker::is_dockerfile(&p);
            own.then(|| (p, d.d.buffer.text()))
        }) else {
            return;
        };
        let t = self.theme;
        let g = self.panes[k].geom.clone();
        let mut hits = Vec::new();
        if let Some(d) = self.doc(id) {
            let b = &d.d.buffer;
            for (line, m) in docker::marks(&p, &text) {
                let Some((x, y)) = g.screen_of(b, b.pos_at(line, usize::MAX >> 1)) else {
                    continue;
                };
                let s = match m {
                    Mark::All => s!(" ▶ Hepsini başlat ", " ▶ Start all "),
                    Mark::Service(_) => s!(" ▶ Başlat ", " ▶ Start "),
                    Mark::Build => s!(" ▶ Derle ", " ▶ Build "),
                };
                let (x, w) = (x + 2, s.width() as u16);
                if x + w < g.text.right() {
                    put(c, x, y, w, s, Style::new().bg(t.raised).fg(t.green));
                    let a = Act::Docker(Do::Mark(p.clone(), m));
                    hits.push((Rect { x, y, width: w, height: 1 }, Hit::Act(a)));
                }
            }
        }
        self.hits.extend(hits);
    }
}
