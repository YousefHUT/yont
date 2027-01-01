//! Java: kurulu JDK'lar, Gradle'ın çalışabileceği sürüm ve dil sunucusunun ayarları.

use crate::fetch;
use crate::{config, f, s};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Kurulu bir geliştirme kiti.
#[derive(Debug, Clone, PartialEq)]
pub struct Jdk {
    /// Kurulduğu klasör; `JAVA_HOME` olarak verilir.
    pub home: PathBuf,
    /// Ana sürümü: 21, 27.
    pub version: u32,
}

impl Jdk {
    /// Klasördeki kit; derleyicisi yoksa ya da sürümü okunamıyorsa `None`.
    fn at(dir: &Path) -> Option<Self> {
        let inner = dir.join("Contents/Home");
        let home = if inner.is_dir() { inner } else { dir.canonicalize().ok()? };
        let name = if cfg!(windows) { "bin/javac.exe" } else { "bin/javac" };
        if !home.join(name).is_file() {
            return None;
        }
        // JAVA_VERSION="21.0.5"; eskiler "1.8.0_402" yazar.
        let t = std::fs::read_to_string(home.join("release")).ok()?;
        let v = t.lines().find_map(|l| l.strip_prefix("JAVA_VERSION="))?.trim_matches('"');
        let v = v.strip_prefix("1.").unwrap_or(v);
        let digits: String = v.chars().take_while(char::is_ascii_digit).collect();
        Some(Self { home, version: digits.parse().ok()? })
    }

    /// Kitin `java` programı.
    pub fn java(&self) -> PathBuf {
        self.home.join(if cfg!(windows) { "bin/java.exe" } else { "bin/java" })
    }
}

/// Bilinen yerlerdeki kitler, yeniden eskiye. İlki `java` komutunun kendisi olmayabilir.
pub fn jdks() -> &'static [Jdk] {
    /// Kurulu kitler bir kez aranır.
    static ALL: OnceLock<Vec<Jdk>> = OnceLock::new();
    ALL.get_or_init(|| {
        let home = config::home();
        let mut dirs: Vec<PathBuf> =
            std::env::var_os("JAVA_HOME").map(PathBuf::from).into_iter().collect();
        dirs.extend(default_home());
        let mut roots: Vec<PathBuf> =
            ["/usr/lib/jvm", "/usr/java", "/opt/java", "/Library/Java/JavaVirtualMachines"]
                .map(PathBuf::from)
                .into();
        let own = [
            ".jdks",
            ".gradle/jdks",
            ".sdkman/candidates/java",
            "Library/Java/JavaVirtualMachines",
        ];
        roots.extend(own.iter().map(|d| home.join(d)));
        if cfg!(windows) {
            let base = Path::new("C:/Program Files");
            let names =
                ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "Amazon Corretto", "BellSoft"];
            roots.extend(names.iter().map(|n| base.join(n)));
        }
        if let Some(p) = std::env::var_os("PREFIX").filter(|_| cfg!(target_os = "android")) {
            roots.push(Path::new(&p).join("lib/jvm"));
        }
        for r in roots {
            dirs.extend(std::fs::read_dir(r).into_iter().flatten().flatten().map(|e| e.path()));
        }
        let mut all: Vec<Jdk> = Vec::new();
        for j in dirs.iter().filter_map(|d| Jdk::at(d)) {
            if !all.contains(&j) {
                all.push(j);
            }
        }
        all.sort_by_key(|j| std::cmp::Reverse(j.version));
        all
    })
}

/// `java` komutunun kiti.
fn default_home() -> Option<PathBuf> {
    let exe = crate::run::Env::system().which("java")?.canonicalize().ok()?;
    Some(exe.parent()?.parent()?.to_path_buf())
}

/// Hiçbir şey seçilmezse Gradle'ın kullanacağı kit.
fn default_jdk() -> Option<Jdk> {
    let env = std::env::var_os("JAVA_HOME").map(PathBuf::from);
    Jdk::at(&env.or_else(default_home)?)
}

/// Projenin sarmalayıcısındaki Gradle sürümü.
fn gradle_version(dir: &Path) -> Option<(u32, u32)> {
    let near =
        |d: &Path| std::fs::read_to_string(d.join("gradle/wrapper/gradle-wrapper.properties"));
    let t = dir.ancestors().take(4).find_map(|d| near(d).ok())?;
    let v = t.lines().find(|l| l.trim_start().starts_with("distributionUrl"))?;
    let v = v.rsplit_once("gradle-")?.1;
    let mut n = v.split(['.', '-']).map(|n| n.parse().unwrap_or(0));
    Some((n.next()?, n.next().unwrap_or(0)))
}

/// Gradle sürümünün üzerinde çalışabildiği en eski ve en yeni Java.
/// Kaynak: docs.gradle.org/current/userguide/compatibility.html
fn gradle_range(v: (u32, u32)) -> (u32, u32) {
    /// Java sürümü ve onu çalıştıran ilk Gradle.
    const FIRST: &[(u32, (u32, u32))] = &[
        (27, (9, 8)),
        (26, (9, 4)),
        (25, (9, 1)),
        (24, (8, 14)),
        (23, (8, 10)),
        (22, (8, 8)),
        (21, (8, 5)),
        (20, (8, 3)),
        (19, (7, 6)),
        (18, (7, 5)),
        (17, (7, 3)),
        (16, (7, 0)),
        (15, (6, 7)),
        (14, (6, 3)),
        (13, (6, 0)),
        (12, (5, 4)),
        (11, (5, 0)),
    ];
    let max = FIRST.iter().find(|f| v >= f.1).map_or(8, |f| f.0);
    // Tablodan yeni Gradle daha yeni Java'yı da çalıştırabilir; engel olunmaz.
    let max = if v > (9, 8) { u32::MAX } else { max };
    (if v.0 >= 9 { 17 } else { 8 }, max)
}

/// Projenin istediği Java ve bunu Gradle'ın araç zincirinden mi istediği.
fn project_java(dir: &Path) -> Option<(u32, bool)> {
    let mut t = String::new();
    for n in ["build.gradle", "build.gradle.kts"] {
        t += &std::fs::read_to_string(dir.join(n)).unwrap_or_default();
    }
    let find = |rule: &str| {
        let r = regex::Regex::new(rule).ok()?;
        r.captures_iter(&t).filter_map(|c| c[1].parse::<u32>().ok()).max()
    };
    let chain = find(r"(?:JavaLanguageVersion\.of|jvmToolchain)\s*\(\s*(\d+)");
    let plain = || {
        find(
            r"(?:VERSION_(?:1_)?|(?:release|sourceCompatibility|targetCompatibility)\s*(?:=|\.set\()\s*['\x22]?(?:1\.)?)(\d+)",
        )
    };
    chain.map(|v| (v, true)).or_else(|| plain().map(|v| (v, false)))
}

/// Dosyanın projesinin Java sürümü; yazmıyorsa kurulu olanınki.
pub fn language(file: &Path) -> Option<String> {
    let own = file.ancestors().skip(1).take(12).find_map(project_java).map(|v| v.0);
    own.or_else(|| default_jdk().map(|j| j.version)).map(|v| v.to_string())
}

/// Projenin araçlarını çalıştırmaya uygun bir kit: Gradle'ınki, yoksa en yenisi.
pub fn tools(dir: &Path) -> Option<PathBuf> {
    let own = for_gradle(dir).ok().flatten().or_else(default_jdk);
    own.or_else(|| jdks().first().cloned()).map(|j| j.home)
}

/// Gradle'ı çalıştıracak kit. Varsayılan uygunsa `Ok(None)`; hiçbiri uymuyorsa nedeni.
pub fn for_gradle(dir: &Path) -> Result<Option<Jdk>, String> {
    // Projenin ya da kullanıcının yazdığı kit değiştirilmez.
    let home =
        std::env::var_os("GRADLE_USER_HOME").map_or(config::home().join(".gradle"), Into::into);
    let set = |d: &Path| {
        let t = std::fs::read_to_string(d.join("gradle.properties")).unwrap_or_default();
        t.lines().any(|l| l.trim_start().starts_with("org.gradle.java.home"))
    };
    if set(dir) || set(&home) {
        return Ok(None);
    }
    pick(gradle_version(dir), project_java(dir), default_jdk(), jdks())
}

/// Seçim kuralı: Gradle'ın aralığında, projenin istediğine en yakın kit.
fn pick(
    gradle: Option<(u32, u32)>,
    project: Option<(u32, bool)>,
    default: Option<Jdk>,
    all: &[Jdk],
) -> Result<Option<Jdk>, String> {
    let (min, max) = gradle.map_or((8, u32::MAX), gradle_range);
    // Araç zinciri kendi kitini bulur; o zaman yalnızca Gradle'ın çalışması gerekir.
    let need = project.filter(|p| !p.1).map_or(min, |p| p.0.max(min));
    let fits = |j: &Jdk| (need..=max).contains(&j.version);
    if default.as_ref().is_none_or(fits) {
        return Ok(None);
    }
    let want = project.map_or(max, |p| p.0);
    let best = all.iter().filter(|j| fits(j)).min_by_key(|j| j.version.abs_diff(want));
    if let Some(j) = best {
        return Ok(Some(j.clone()));
    }
    let want = if (need..=max).contains(&want) { want } else { need };
    let have = default.map_or(0, |j| j.version);
    let text = f!(
        "Bu projenin Gradle'ı Java {have} ile çalışmaz; Java {want} kurulmalı",
        "This project's Gradle does not run on Java {have}; install Java {want}";
        have, want
    );
    Err(crate::tools::hint_jdk(text, want))
}

// ---- dil sunucusu ----

/// Sunucunun çalışacağı kit: en az Java 21.
pub fn server_jdk() -> Option<&'static Jdk> {
    jdks().iter().find(|j| j.version >= 21)
}

/// Sunucunun projeye ayırdığı çalışma klasörü ve kilidi. Aynı proje iki pencerede açıksa ikincisi
/// kendi klasörünü kullanır: sunucu klasörü paylaşamaz.
pub fn workspace(root: &Path) -> (PathBuf, Option<File>) {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(root.to_string_lossy().as_bytes());
    let id: String = sum.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let base = config::cache_dir().join("java");
    let _ = std::fs::create_dir_all(&base);
    for n in 1..9 {
        let dir = base.join(format!("{id}-{n}"));
        let Ok(lock) = File::create(dir.with_extension("lock")) else { return (dir, None) };
        if lock.try_lock().is_ok() {
            return (dir, Some(lock));
        }
    }
    (base.join(format!("{id}-{}", std::process::id())), None)
}

/// Sunucuyu başlatan komut.
pub fn server_command(jar: &Path, data: &Path) -> Option<Vec<OsString>> {
    let os = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "config_mac_arm",
        ("macos", _) => "config_mac",
        ("windows", _) => "config_win",
        (_, "aarch64") => "config_linux_arm",
        _ => "config_linux",
    };
    let shared = jar.parent()?.parent()?.join(os);
    let mut area = OsString::from("-Dosgi.sharedConfiguration.area=");
    area.push(shared);
    let mut c: Vec<OsString> = vec![server_jdk()?.java().into()];
    c.extend(
        [
            "-Declipse.application=org.eclipse.jdt.ls.core.id1",
            "-Dosgi.bundles.defaultStartLevel=4",
            "-Declipse.product=org.eclipse.jdt.ls.core.product",
            "-Dosgi.checkConfiguration=true",
            "-Dosgi.sharedConfiguration.area.readOnly=true",
            "-Dosgi.configuration.cascaded=true",
            // Projeye `.project`, `.classpath` ve `.settings` yazılmaz.
            "-Djava.import.generatesMetadataFilesAtProjectRoot=false",
            // Bazı seçenekler yeni JDK'larda vardır; eskisi tanımadığını atlar.
            "-XX:+IgnoreUnrecognizedVMOptions",
            "-Xms64m",
            // Minecraft'ın sınıfları 1 GB'a sığmaz.
            "-Xmx2G",
            // Boşta toplama yapılınca kullanılmayan bellek sisteme döner.
            "-XX:+UseG1GC",
            "-XX:G1HeapRegionSize=1m",
            "-XX:ParallelGCThreads=4",
            "-XX:ConcGCThreads=1",
            "-XX:MinHeapFreeRatio=10",
            "-XX:MaxHeapFreeRatio=20",
            "-XX:TrimNativeHeapInterval=60000",
            "-XX:+UseStringDeduplication",
            "--add-modules=ALL-SYSTEM",
            "--add-opens",
            "java.base/java.util=ALL-UNNAMED",
            "--add-opens",
            "java.base/java.lang=ALL-UNNAMED",
        ]
        .map(OsString::from),
    );
    c.extend([area, "-jar".into(), jar.into(), "-configuration".into()]);
    c.extend([data.join("configuration").into(), "-data".into(), data.join("data").into()]);
    Some(c)
}

/// Sunucuya verilen başlangıç bilgisi ve sordukça verilen ayarlar.
pub fn server_settings(root: &Path) -> (Value, Value) {
    let default = default_jdk();
    let runtimes: Vec<Value> = jdks()
        .iter()
        .map(|j| {
            let name =
                if j.version == 8 { "JavaSE-1.8".into() } else { format!("JavaSE-{}", j.version) };
            json!({"name": name, "path": j.home, "default": Some(j) == default.as_ref()})
        })
        .collect();
    let mut java = json!({
        "autobuild": {"enabled": true},
        "configuration": {"runtimes": runtimes, "updateBuildConfiguration": "automatic"},
        // Değişikliği yont aktarır: sunucunun derleyicisi lambda'lara başka ad verir.
        "debug": {"settings": {"hotCodeReplace": "never"}},
        "import": {"gradle": {
            "enabled": true,
            "wrapper": {"enabled": true},
            // Gradle içe aktarmadan sonra 3 saat beklerdi.
            "arguments": "-Dorg.gradle.daemon.idletimeout=60000",
        }},
    });
    if let Ok(Some(j)) = for_gradle(root) {
        java["import"]["gradle"]["java"] = json!({"home": j.home});
    }
    let settings = json!({"java": java});
    let options = json!({
        "bundles": [fetch::JDTLS.dir().join("java-debug.jar")],
        "settings": settings,
        "extendedClientCapabilities": {"classFileContentsSupport": true},
    });
    (options, settings)
}

/// Sunucudan kullanmadığı belleği sisteme vermesini ister. Kitin kendi aracıyla, bir kezlik.
pub fn trim(pid: u32) {
    let Some(j) = server_jdk() else { return };
    let exe = j.home.join(if cfg!(windows) { "bin/jcmd.exe" } else { "bin/jcmd" });
    let mut c = std::process::Command::new(exe);
    c.args([pid.to_string().as_str(), "GC.run"]);
    let null = std::process::Stdio::null;
    let _ = c.stdin(null()).stdout(null()).stderr(null()).status();
}

/// Kütüphane kaynaklarının okunmak için yazıldığı klasör. Açılan dosyaların yolu çözümlendiği için
/// burası da çözümlenir; önbellek bağlantılı bir klasörde olabilir.
pub fn library_dir() -> PathBuf {
    real_dir(config::cache_dir().join("java/library"))
}

/// Klasörü yoksa açar, bağlantıları çözülmüş yolunu verir.
fn real_dir(dir: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&dir);
    dir.canonicalize().map(crate::app::strip_unc).unwrap_or(dir)
}

/// Kütüphane sınıfının kaynağının yazılacağı dosya; `uri` `jdt://` adresidir.
pub fn library_path(uri: &str) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    // jdt://contents/java.base/java.util/List.java?=proje/…
    let name = uri.split('?').next()?.rsplit('/').next()?.trim_end_matches(".class");
    let name = name.trim_end_matches(".java");
    let safe = |c: char| if c.is_alphanumeric() || "_$-".contains(c) { c } else { '_' };
    let name: String = name.chars().map(safe).collect();
    let sum = Sha256::digest(uri.as_bytes());
    let id: String = sum.iter().take(8).map(|b| format!("{b:02x}")).collect();
    Some(library_dir().join(id).join(format!("{name}.java")))
}

/// Sunucunun verdiği kaynağı dosyaya, adresini de yanına yazar.
pub fn library_file(uri: &str, text: &str) -> Option<PathBuf> {
    let p = library_path(uri)?;
    std::fs::create_dir_all(p.parent()?).ok()?;
    std::fs::write(p.with_file_name("uri"), uri).ok()?;
    std::fs::write(&p, text).ok()?;
    Some(p)
}

/// Kütüphane kaynağının sunucudaki adresi; başka dosyalarda `None`.
pub fn library_uri(path: &Path) -> Option<String> {
    let near = path.starts_with(library_dir()).then(|| path.with_file_name("uri"))?;
    std::fs::read_to_string(near).ok()
}

/// Sunucunun bu bilgisayarda neden kurulamayacağı.
pub fn unfit() -> Option<String> {
    let text = s!("en az Java 21 JDK kurulmalı", "a JDK with Java 21 or newer is needed");
    server_jdk().is_none().then(|| crate::tools::hint(text, "java"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verilen sürümlerden kit listesi.
    fn kits(v: &[u32]) -> Vec<Jdk> {
        v.iter().map(|n| Jdk { home: format!("/j{n}").into(), version: *n }).collect()
    }

    /// Gradle'ın aralığı ve projenin isteği birlikte uygulanır.
    #[test]
    fn picks_jdk() {
        let all = kits(&[27, 25, 21, 17]);
        let go = |g, p, have: &[u32]| {
            let list: Vec<Jdk> =
                all.iter().filter(|j| have.contains(&j.version)).cloned().collect();
            pick(g, p, list.first().cloned(), &list).map(|j| j.map(|j| j.version))
        };
        // Gradle 8.14, Java 21 zinciri: 27 çalışmaz, 21 seçilir.
        assert_eq!(go(Some((8, 14)), Some((21, true)), &[27, 21, 17]), Ok(Some(21)));
        // Zincir kendi kitini bulur; Gradle 17 ile de çalışır.
        assert_eq!(go(Some((9, 2)), Some((21, true)), &[27, 17]), Ok(Some(17)));
        // Zincir yoksa projenin sürümü de gerekir.
        assert!(go(Some((8, 14)), Some((21, false)), &[27, 17]).unwrap_err().contains("Java 21"));
        // Varsayılan uygunsa dokunulmaz.
        assert_eq!(go(Some((9, 9)), Some((25, true)), &[27, 17]), Ok(None));
        assert_eq!(go(Some((8, 14)), Some((17, false)), &[21, 17]), Ok(None));
        assert_eq!(go(None, None, &[27]), Ok(None));
        assert_eq!(gradle_range((8, 4)), (8, 20));
        assert_eq!(gradle_range((9, 0)), (17, 24));
    }

    /// Derleme dosyalarındaki sürüm yazımları okunur.
    #[test]
    fn reads_versions() {
        let t = tempfile::tempdir().unwrap();
        let read = |s: &str| {
            std::fs::write(t.path().join("build.gradle"), s).unwrap();
            project_java(t.path())
        };
        assert_eq!(
            read("java.toolchain.languageVersion = JavaLanguageVersion.of(21)"),
            Some((21, true))
        );
        assert_eq!(read("it.options.release = 21"), Some((21, false)));
        assert_eq!(read("sourceCompatibility = JavaVersion.VERSION_17"), Some((17, false)));
        assert_eq!(read("sourceCompatibility = '1.8'"), Some((8, false)));
        assert_eq!(read("version = 5"), None);
        let w = t.path().join("gradle/wrapper");
        std::fs::create_dir_all(&w).unwrap();
        let url =
            "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.14.2-bin.zip\n";
        std::fs::write(w.join("gradle-wrapper.properties"), url).unwrap();
        assert_eq!(gradle_version(t.path()), Some((8, 14)));
        std::fs::create_dir_all(t.path().join("alt")).unwrap();
        assert_eq!(gradle_version(&t.path().join("alt")), Some((8, 14)));
    }

    /// Aynı proje ikinci kez açılınca başka klasör verilir, bırakılınca ilki yeniden kullanılır.
    #[test]
    fn workspaces() {
        let (a, lock) = workspace(Path::new("/p"));
        let (b, _l) = workspace(Path::new("/p"));
        assert!(lock.is_some() && a != b);
        drop(lock);
        assert_eq!(workspace(Path::new("/p")).0, a);
        assert_ne!(workspace(Path::new("/q")).0.file_name(), a.file_name());
    }

    /// Bağlantılı klasör, açılan dosyaların yoluyla aynı biçimde verilir.
    #[cfg(unix)]
    #[test]
    fn linked_library() {
        let t = tempfile::tempdir().unwrap();
        let own = t.path().canonicalize().unwrap().join("own");
        std::fs::create_dir(&own).unwrap();
        let link = t.path().join("link");
        std::os::unix::fs::symlink(&own, &link).unwrap();
        assert_eq!(real_dir(link.join("library")), own.join("library"));
    }

    /// Kütüphane kaynağının dosya adı sınıfın adıdır.
    #[test]
    fn library_names() {
        let p = library_file("jdt://contents/java.base/java.util/List.java?=p/x", "a").unwrap();
        assert!(p.ends_with("List.java") && p.starts_with(library_dir()));
        assert_eq!(
            library_uri(&p).as_deref(),
            Some("jdt://contents/java.base/java.util/List.java?=p/x")
        );
        assert_eq!(library_uri(Path::new("/a/List.java")), None);
        let p = library_file("jdt://contents/a.jar/n.m/Tas$Alt.class?=p", "a").unwrap();
        assert!(p.ends_with("Tas$Alt.java"));
    }
}
