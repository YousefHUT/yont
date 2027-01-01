//! Docker ve Podman: kapsayıcı, imaj, hacim, ağ ve compose bilgileri. Hepsi `docker` komutundan okunur;
//! uzak bağlam, Podman ve SSH alanı böylece kendiliğinden çalışır.

use crate::remote::Link;
use crate::s;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

/// `docker` komutunun bulunduğu yer.
#[derive(Debug, Clone)]
pub struct Runner {
    /// Program: yerelde yolu, uzakta adı.
    pub prog: String,
    /// Uzak alanda oradaki Docker kullanılır.
    pub far: Option<Arc<Link>>,
}

/// Bir kapsayıcı.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Container {
    /// Kısa kimliği.
    pub id: String,
    /// Adı.
    pub name: String,
    /// Kurulduğu imaj.
    pub image: String,
    /// `running`, `exited`, `paused`…
    pub state: String,
    /// Okunur durumu, ör. `Up 2 hours (healthy)`.
    pub status: String,
    /// Dışarı açtığı kapılar: (bilgisayardaki, içerideki, TCP mi).
    pub ports: Vec<(u16, u16, bool)>,
    /// Compose projesi; yoksa boş.
    pub project: String,
    /// Compose'daki hizmet adı.
    pub service: String,
}

impl Container {
    /// Çalışıyor.
    pub fn up(&self) -> bool {
        matches!(self.state.as_str(), "running" | "paused" | "restarting")
    }
}

/// Bir imaj.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// Kısa kimliği.
    pub id: String,
    /// Adı ve etiketi; adsızsa kimliği.
    pub name: String,
    /// Boyutu.
    pub size: String,
    /// Ne zaman oluştuğu.
    pub age: String,
    /// Adı kalmamış, yenisiyle değişmiş imaj.
    pub dangling: bool,
}

/// Bir hacim.
#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    /// Adı.
    pub name: String,
    /// Sürücüsü.
    pub driver: String,
    /// Hiçbir kapsayıcı kullanmıyor.
    pub unused: bool,
}

/// Bir ağ.
#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    /// Kısa kimliği.
    pub id: String,
    /// Adı.
    pub name: String,
    /// Sürücüsü.
    pub driver: String,
}

/// Bir compose projesi.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    /// Adı.
    pub name: String,
    /// Ayar dosyaları, virgülle ayrılmış.
    pub files: String,
    /// Klasörü.
    pub dir: String,
}

/// Docker'ın o anki hâli.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Kapsayıcılar; çalışanlar başta.
    pub containers: Vec<Container>,
    /// Compose projeleri, ada göre. Açık klasörün kendi projesi kapsayıcısı olmasa da buradadır.
    pub projects: Vec<Project>,
    /// İmajlar.
    pub images: Vec<Image>,
    /// Hacimler.
    pub volumes: Vec<Volume>,
    /// Ağlar.
    pub networks: Vec<Network>,
}

/// Çalışan kapsayıcının yükü: işlemci ve bellek.
pub type Stats = HashMap<String, (String, String)>;

/// Compose dosyasının tanınan adları, öncelik sırasıyla.
pub const COMPOSE: [&str; 4] =
    ["compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml"];

/// Her kapsayıcıda bulunan, silinemeyen ağlar.
pub const BUILT_IN: [&str; 3] = ["bridge", "host", "none"];

impl Runner {
    /// Argümanlarla kurulmuş komut; girdi istemez.
    pub fn cmd(&self, args: &[&str]) -> Command {
        let mut c = match &self.far {
            Some(l) => l.sh(&self.line(args)),
            None => {
                let mut c = Command::new(&self.prog);
                c.args(args);
                c
            }
        };
        c.env("DOCKER_CLI_HINTS", "false").stdin(Stdio::null());
        c
    }

    /// Terminalde çalışacak, tırnaklanmış komut satırı.
    pub fn line(&self, args: &[&str]) -> String {
        let q = |a: &str| {
            if self.far.is_some() { crate::remote::quote(a) } else { crate::run::quote(a) }
        };
        [&self.prog[..]].iter().chain(args).map(|a| q(a)).collect::<Vec<_>>().join(" ")
    }

    /// Komutu çalıştırıp çıktısını ya da hatasını döndürür.
    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        let o = self.cmd(args).output().map_err(|e| crate::document::io_text(&e))?;
        if o.status.success() {
            return Ok(String::from_utf8_lossy(&o.stdout).into_owned());
        }
        let e = String::from_utf8_lossy(&o.stderr);
        Err(reason(&e))
    }

    /// Her şeyi okur. `own` açık klasörün compose dosyasıdır.
    pub fn snapshot(&self, own: Option<&Path>) -> Result<Snapshot, String> {
        // İlk komut Docker'ın çalıştığını da gösterir; ötekiler birlikte beklenir.
        let ps = self.run(&["ps", "-a", "--format", PS])?;
        let get = |a: &'static [&'static str]| move || self.run(a).unwrap_or_default();
        let (images, volumes, free, networks) = std::thread::scope(|s| {
            let a = s.spawn(get(&["images", "--format", IMAGES]));
            let b = s.spawn(get(&["volume", "ls", "--format", "{{.Name}}\t{{.Driver}}"]));
            let c = s.spawn(get(&["volume", "ls", "-q", "-f", "dangling=true"]));
            let d = s.spawn(get(&["network", "ls", "--format", "{{.ID}}\t{{.Name}}\t{{.Driver}}"]));
            let t = |h: std::thread::ScopedJoinHandle<String>| h.join().unwrap_or_default();
            (t(a), t(b), t(c), t(d))
        });
        let (containers, mut projects) = parse_ps(&ps);
        if let Some(p) = own {
            add_own(&mut projects, p, self.far.as_deref());
        }
        Ok(Snapshot {
            containers,
            projects,
            images: parse_images(&images),
            volumes: parse_volumes(&volumes, &free),
            networks: rows::<3>(&networks)
                .map(|[id, name, driver]| Network {
                    id: short(id),
                    name: name.into(),
                    driver: driver.into(),
                })
                .collect(),
        })
    }

    /// Çalışanların işlemci ve bellek kullanımı. Ölçüm yaklaşık iki saniye sürer.
    pub fn stats(&self) -> Stats {
        let f = "{{.ID}}\t{{.CPUPerc}}\t{{.MemUsage}}";
        let t = self.run(&["stats", "--no-stream", "--format", f]).unwrap_or_default();
        rows::<3>(&t)
            .map(|[id, cpu, mem]| {
                let mem = mem.split('/').next().unwrap_or("").trim();
                (short(id), (cpu.into(), mem.replace("iB", "B")))
            })
            .collect()
    }
}

/// `docker ps` satırının alanları. `{{json .}}` her kapsayıcının boyutunu da hesaplattığı için yavaştır.
const PS: &str = "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Status}}\t{{.Ports}}\t\
    {{.Label \"com.docker.compose.project\"}}\t{{.Label \"com.docker.compose.service\"}}\t\
    {{.Label \"com.docker.compose.project.working_dir\"}}\t\
    {{.Label \"com.docker.compose.project.config_files\"}}";

/// `docker images` satırının alanları.
const IMAGES: &str = "{{.ID}}\t{{.Repository}}\t{{.Tag}}\t{{.Size}}\t{{.CreatedSince}}";

/// Sekmeyle ayrılmış satırları `N` alana böler; eksik satırı atlar.
fn rows<const N: usize>(t: &str) -> impl Iterator<Item = [&str; N]> {
    t.lines().filter_map(|l| l.split('\t').collect::<Vec<_>>().try_into().ok())
}

/// Kimliğin ilk 12 harfi; Podman uzununu da yazabilir.
fn short(id: &str) -> String {
    id.trim_start_matches("sha256:").chars().take(12).collect()
}

/// Hata metninin kullanıcıya gösterilecek kısmı.
fn reason(e: &str) -> String {
    let l = e.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let l = l.trim_start_matches("Error response from daemon: ").trim_start_matches("Error: ");
    if l.is_empty() { s!("komut başarısız oldu", "the command failed").into() } else { l.into() }
}

/// Docker'a neden ulaşılamadığına göre ne yapılacağı.
pub fn advice(e: &str) -> Option<&'static str> {
    if e.contains("permission denied") {
        return Some(s!(
            "Bir kez çalıştır, sonra oturumu kapatıp aç:\nsudo usermod -aG docker $USER",
            "Run once, then log out and back in:\nsudo usermod -aG docker $USER"
        ));
    }
    (e.contains("Cannot connect") || e.contains("failed to connect") || e.contains("no such file"))
        .then(|| {
            if cfg!(any(windows, target_os = "macos")) {
                s!("Docker Desktop'ı başlat", "Start Docker Desktop")
            } else {
                s!(
                    "Docker çalışmıyor:\nsudo systemctl start docker",
                    "Docker is not running:\nsudo systemctl start docker"
                )
            }
        })
}

/// Kapı yazımını çözer: `0.0.0.0:8080->80/tcp, [::]:8080->80/tcp, 5432/tcp`. Yayınlanmayan kapı atlanır.
fn parse_ports(t: &str) -> Vec<(u16, u16, bool)> {
    let mut out = Vec::new();
    for p in t.split(',').map(str::trim) {
        let Some((host, inner)) = p.split_once("->") else { continue };
        let (inner, kind) = inner.split_once('/').unwrap_or((inner, "tcp"));
        let host = host.rsplit(':').next().unwrap_or(host);
        // Aralık da yazılabilir: `9000-9002->9000-9002/tcp`.
        let range = |s: &str| {
            let (a, b) = s.split_once('-').unwrap_or((s, s));
            Some((a.parse::<u16>().ok()?, b.parse::<u16>().ok()?))
        };
        let (Some((a, b)), Some((c, _))) = (range(host), range(inner)) else { continue };
        for i in 0..=b.saturating_sub(a).min(50) {
            let x = (a + i, c.saturating_add(i), kind == "tcp");
            if !out.contains(&x) {
                out.push(x);
            }
        }
    }
    out.sort_unstable();
    out
}

/// Kapsayıcıları ve etiketlerinden compose projelerini okur.
fn parse_ps(t: &str) -> (Vec<Container>, Vec<Project>) {
    let (mut v, mut projects): (Vec<Container>, Vec<Project>) = Default::default();
    for [id, name, image, state, status, ports, project, service, dir, files] in rows::<10>(t) {
        // Etiketi olmayan kapsayıcıda Podman `<no value>` yazar.
        let plain = |s: &str| if s == "<no value>" { String::new() } else { s.to_string() };
        let c = Container {
            id: short(id),
            name: name.split(',').next().unwrap_or(name).into(),
            image: image.into(),
            state: state.to_lowercase(),
            status: status.into(),
            ports: parse_ports(ports),
            project: plain(project),
            service: plain(service),
        };
        if !c.project.is_empty() && !projects.iter().any(|p| p.name == c.project) {
            projects.push(Project {
                name: c.project.clone(),
                files: plain(files),
                dir: plain(dir),
            });
        }
        v.push(c);
    }
    v.sort_by_key(|c| (!c.up(), c.name.to_lowercase()));
    projects.sort_by_key(|p| p.name.to_lowercase());
    (v, projects)
}

/// Açık klasörün compose projesini başa alır; daha önce başlatılmamışsa ekler. Yeri sabittir: başlayınca
/// sıra değişseydi farenin altına başka bir projenin düğmesi gelirdi.
fn add_own(v: &mut Vec<Project>, file: &Path, far: Option<&Link>) {
    let path = |p: &Path| far.map_or_else(|| p.to_string_lossy().into_owned(), |l| l.far(p));
    let (files, dir) = (path(file), path(file.parent().unwrap_or(file)));
    let own = |p: &Project| p.dir == dir || p.files.split(',').any(|f| f == files);
    if let Some(i) = v.iter().position(own) {
        v[..=i].rotate_right(1);
        return;
    }
    // Compose'un verdiği ad: klasörün adı, yalnızca küçük harf, rakam, `-` ve `_`.
    let name = image_name(Path::new(&dir));
    v.insert(0, Project { name, files, dir });
}

/// Klasör adından imaj ya da proje adı.
pub fn image_name(dir: &Path) -> String {
    let n = dir.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let n: String =
        n.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    let n = n.trim_start_matches(['-', '_']).to_string();
    if n.is_empty() { "proje".into() } else { n }
}

/// İmaj listesini okur.
fn parse_images(t: &str) -> Vec<Image> {
    rows::<5>(t)
        .map(|[id, repo, tag, size, age]| {
            let dangling = repo == "<none>";
            let name = match (dangling, tag) {
                (true, _) => short(id),
                (_, "<none>") => repo.into(),
                _ => format!("{repo}:{tag}"),
            };
            Image { id: short(id), name, size: size.into(), age: age.into(), dangling }
        })
        .collect()
}

/// Hacimleri okur; `free` kullanılmayanların adlarıdır.
fn parse_volumes(t: &str, free: &str) -> Vec<Volume> {
    let free: Vec<&str> = free.lines().collect();
    rows::<2>(t)
        .map(|[n, d]| Volume { name: n.into(), driver: d.into(), unused: free.contains(&n) })
        .collect()
}

/// Projenin compose argümanları; sonuna iş eklenir.
pub fn compose(p: &Project) -> Vec<String> {
    let mut v: Vec<String> = vec!["compose".into(), "-p".into(), p.name.clone()];
    for f in p.files.split(',').filter(|f| !f.is_empty()) {
        v.extend(["-f".into(), f.into()]);
    }
    if !p.dir.is_empty() {
        v.extend(["--project-directory".into(), p.dir.clone()]);
    }
    v
}

/// Klasördeki compose dosyası.
pub fn compose_file(dir: &Path) -> Option<PathBuf> {
    COMPOSE.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

/// Dosya bir compose dosyası.
pub fn is_compose(p: &Path) -> bool {
    let n = p.file_name().unwrap_or_default().to_string_lossy();
    COMPOSE.contains(&&*n)
        || ((n.starts_with("compose.") || n.starts_with("docker-compose."))
            && (n.ends_with(".yml") || n.ends_with(".yaml")))
}

/// Dosya bir imaj tarifi.
pub fn is_dockerfile(p: &Path) -> bool {
    let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    ["dockerfile", "containerfile"]
        .iter()
        .any(|d| n == *d || n.starts_with(&format!("{d}.")) || n.ends_with(&format!(".{d}")))
}

/// Satırın sonunda duran düğmenin işi.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// Compose'daki bütün hizmetleri başlatır.
    All,
    /// Compose'daki bir hizmeti başlatır.
    Service(String),
    /// İmajı derler.
    Build,
}

/// Dosyada düğme duracak satırlar.
pub fn marks(p: &Path, text: &str) -> Vec<(usize, Mark)> {
    if is_dockerfile(p) {
        // Yorumlar ve `ARG` satırları atlanır; tarif ilk `FROM` ile başlar.
        let from = |l: &str| l.trim_start().to_lowercase().starts_with("from ");
        return text.lines().position(from).map(|i| (i, Mark::Build)).into_iter().collect();
    }
    if !is_compose(p) {
        return Vec::new();
    }
    let (mut out, mut inside, mut depth) = (Vec::new(), false, None);
    for (i, l) in text.lines().enumerate() {
        let t = l.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let pad = l.len() - t.len();
        if pad == 0 {
            inside = t.starts_with("services:");
            if inside {
                out.push((i, Mark::All));
            }
            continue;
        }
        // Hizmetler `services:` altındaki ilk girinti düzeyindedir.
        if !inside || pad != *depth.get_or_insert(pad) {
            continue;
        }
        let Some((name, rest)) = t.split_once(':') else { continue };
        let name = name.trim_matches(['"', '\'']);
        let bare = rest.trim().is_empty() || rest.trim().starts_with(['#', '&', '{']);
        if bare && !name.is_empty() && !name.starts_with("x-") {
            out.push((i, Mark::Service(name.into())));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek `docker ps` ve listelerin çıktısı okunur; compose projeleri etiketlerden çıkar.
    #[test]
    fn parses_docker_output() {
        let t = "aaaaaaaaaaaaaaaa\tweb\tnginx:1.27\trunning\tUp 2 hours (healthy)\t0.0.0.0:8080->80/tcp, [::]:8080->80/tcp, 443/tcp\tsite\tweb\t/p/site\t/p/site/compose.yaml\n\
                 bbbb\tdb\tpostgres\texited\tExited (0) 3 days ago\t\tsite\tdb\t/p/site\t/p/site/compose.yaml\n\
                 cccc\ttek,öbür\talpine\tRunning\tUp 1 second\t127.0.0.1:9000-9002->9000-9002/udp\t<no value>\t<no value>\t<no value>\t<no value>\n\
                 bozuk satır\n";
        let (c, p) = parse_ps(t);
        let names: Vec<&str> = c.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["tek", "web", "db"]);
        assert_eq!((c[1].id.as_str(), &c[1].ports), ("aaaaaaaaaaaa", &vec![(8080, 80, true)]));
        assert_eq!(c[0].ports, [(9000, 9000, false), (9001, 9001, false), (9002, 9002, false)]);
        assert!(c[0].up() && !c[2].up() && c[0].project.is_empty());
        assert_eq!(
            p,
            [Project {
                name: "site".into(),
                files: "/p/site/compose.yaml".into(),
                dir: "/p/site".into()
            }]
        );
        let args = compose(&p[0]).join(" ");
        assert_eq!(args, "compose -p site -f /p/site/compose.yaml --project-directory /p/site");
        // Açık klasörün projesi bir kez görünür; başlatılmamışsa başa eklenir.
        let mut v = p.clone();
        v.insert(0, Project { name: "a".into(), ..Default::default() });
        add_own(&mut v, Path::new("/p/site/compose.yaml"), None);
        assert_eq!((v.len(), v[0].name.as_str()), (2, "site"));
        v.pop();
        add_own(&mut v, Path::new("/p/Yeni Proje!/compose.yml"), None);
        assert_eq!((v.len(), v[0].name.as_str()), (2, "yeniproje"));
        let i = parse_images(
            "sha256:1234567890abcdef\t<none>\t<none>\t7GB\t2 days ago\nab\tnginx\t1.27\t50MB\t3 weeks ago\n",
        );
        assert!(i[0].dangling && i[0].name == "1234567890ab" && i[1].name == "nginx:1.27");
        let v = parse_volumes("a\tlocal\nb\tlocal\n", "b\n");
        assert!(!v[0].unused && v[1].unused);
        assert!(advice("permission denied while trying to connect").unwrap().contains("usermod"));
        assert!(advice("Cannot connect to the Docker daemon").is_some() && advice("x").is_none());
        assert_eq!(
            reason("Error response from daemon: No such container: x\n"),
            "No such container: x"
        );
    }

    /// Compose hizmetleri ve Dockerfile'ın başı bulunur; iç içe anahtarlar hizmet sayılmaz.
    #[test]
    fn finds_lines_with_buttons() {
        let t = "# yorum\nname: a\nservices:\n\n  web:\n    image: nginx\n    ports:\n      - 80:80\n  # db2:\n  \"db\": # veri\n    image: x\n  x-ortak: &o\n    a: 1\nvolumes:\n  veri:\n";
        let s = |n: &str| Mark::Service(n.into());
        let p = Path::new("/a/docker-compose.override.yml");
        assert_eq!(marks(p, t), [(2, Mark::All), (4, s("web")), (9, s("db"))]);
        assert!(marks(Path::new("/a/b.yml"), t).is_empty());
        let d = "# syntax=x\nARG V=1\nFROM debian:$V AS a\nRUN x\nFROM b\n";
        assert_eq!(marks(Path::new("/a/Dockerfile.dev"), d), [(2, Mark::Build)]);
        for (n, ok) in [
            ("Dockerfile", true),
            ("api.Dockerfile", true),
            ("Containerfile", true),
            ("dockerfiles.md", false),
        ] {
            assert_eq!(is_dockerfile(Path::new(n)), ok, "{n}");
        }
        assert_eq!(image_name(Path::new("/x/Işık API-2")), "ikapi-2");
    }
}
