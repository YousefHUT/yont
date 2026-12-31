//! Çalışan Java programına kaydedilen sınıfı aktarma.
//!
//! Sınıf, programı derleyen `javac` ve ayarlarla derlenir: başka bir derleyici lambda'lara başka ad verir,
//! JVM de adı değişen sınıfı kabul etmez. Derlenen sınıfı programın içindeki yardımcı değiştirir.

use crate::{config, f, s};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Programın içinde bekleyen yardımcının kaynağı.
const AGENT: &str = include_str!("hotswap/YontAgent.java");
/// Gradle'a verilen geçici betik.
const INIT: &str = include_str!("hotswap/init.gradle");

/// Bir kaynak kümesinin derleme ayarları.
#[derive(Debug, Clone, Default, PartialEq)]
struct Compile {
    /// Derlenen sınıfların klasörü.
    dest: PathBuf,
    /// Kaynak klasörleri.
    src: Vec<PathBuf>,
    /// Sınıf yolu.
    cp: Vec<PathBuf>,
    /// Derleyicinin kiti; boşsa programı çalıştıran kit.
    home: Option<PathBuf>,
    /// `javac` seçenekleri.
    args: Vec<String>,
}

/// Aktarmanın sonucu.
#[derive(Debug, PartialEq)]
pub enum Done {
    /// Program yeni hâliyle sürüyor.
    Applied,
    /// Sınıf daha kullanılmamış; kullanılınca yenisi yüklenecek.
    Later,
}

/// Bir çalıştırmanın klasörü; bırakılınca silinir.
#[derive(Debug)]
pub struct Swap {
    /// İsteklerin yazıldığı klasör.
    pub dir: PathBuf,
}

impl Drop for Swap {
    /// Klasörü siler; yardımcı da böylece durur.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Kitin programı.
fn tool(home: &Path, name: &str) -> PathBuf {
    home.join("bin").join(if cfg!(windows) { format!("{name}.exe") } else { name.into() })
}

/// Komutu çalıştırır; başarısızsa çıktısını verir.
fn run(c: &mut Command) -> Result<(), String> {
    let o = c.stdin(Stdio::null()).output().map_err(|e| crate::document::io_text(&e))?;
    let text = || {
        let all = [o.stderr.as_slice(), o.stdout.as_slice()].concat();
        String::from_utf8_lossy(&all).trim().to_string()
    };
    if o.status.success() { Ok(()) } else { Err(text()) }
}

/// Yardımcıyı kitin derleyicisiyle bir kez derler.
fn agent(home: &Path) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(AGENT.as_bytes());
    let id: String = sum.iter().take(6).map(|b| format!("{b:02x}")).collect();
    let jar = config::cache_dir().join("java").join(format!("agent-{id}.jar"));
    if jar.is_file() {
        return Ok(jar);
    }
    let io = |e: std::io::Error| crate::document::io_text(&e);
    let tmp = jar.with_extension(format!("part{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(io)?;
    let build = || {
        std::fs::write(tmp.join("YontAgent.java"), AGENT).map_err(io)?;
        let manifest = "Premain-Class: YontAgent\nCan-Redefine-Classes: true\n";
        std::fs::write(tmp.join("manifest"), manifest).map_err(io)?;
        // Eski Minecraft'ın Java'sında da çalışsın; yeni kitler eski sürümlere derleyemez.
        let mut last = Ok(());
        for release in ["8", "11", "17", "21"] {
            let mut c = Command::new(tool(home, "javac"));
            c.args(["--release", release, "-encoding", "UTF-8", "-nowarn", "YontAgent.java"]);
            last = run(c.current_dir(&tmp));
            if last.is_ok() {
                break;
            }
        }
        last?;
        let mut c = Command::new(tool(home, "jar"));
        run(c.args(["cfm", "agent.jar", "manifest", "YontAgent.class"]).current_dir(&tmp))?;
        std::fs::rename(tmp.join("agent.jar"), &jar).map_err(io)
    };
    let r = build();
    let _ = std::fs::remove_dir_all(&tmp);
    r.map(|()| jar)
}

/// Çalıştırma için klasörü hazırlar. `home` elde olan bir JDK'dır.
pub fn prepare(home: &Path) -> Result<Swap, String> {
    use std::sync::atomic::{AtomicU32, Ordering};
    /// Aynı pencerenin çalıştırmalarını ayırır.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let io = |e: std::io::Error| crate::document::io_text(&e);
    let jar = agent(home)?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = config::cache_dir().join("java/run").join(format!("{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(io)?;
    #[cfg(unix)]
    {
        // Buraya yazabilen, programın sınıflarını değiştirebilir.
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        std::fs::set_permissions(&dir, mode).map_err(io)?;
    }
    let swap = Swap { dir };
    std::fs::copy(jar, swap.dir.join("agent.jar")).map_err(io)?;
    std::fs::write(swap.dir.join("init.gradle"), INIT).map_err(io)?;
    Ok(swap)
}

impl Swap {
    /// Gradle komutuna eklenecek argümanlar ve ortam değişkeni.
    pub fn gradle(&self) -> (Vec<String>, (String, OsString)) {
        let init = self.dir.join("init.gradle").to_string_lossy().into_owned();
        // Geçici betik, saklanmış yapılandırmayla birlikte çalışmaz.
        let args = vec!["-I".into(), init, "--no-configuration-cache".into()];
        (args, ("YONT_HOTSWAP".into(), self.dir.clone().into()))
    }

    /// Tek dosyayı çalıştıran `java` komutunun argümanı; derleme ayarını da yazar.
    pub fn single(&self, file: &Path) -> Option<String> {
        let text = format!("task\tsingle\nsrc\t{}\n", file.parent()?.display());
        std::fs::write(self.dir.join("compile"), text).ok()?;
        Some(format!("-javaagent:{}={}", self.dir.join("agent.jar").display(), self.dir.display()))
    }
}

/// Betiğin yazdığı derleme ayarları.
fn compiles(text: &str) -> Vec<Compile> {
    let mut out: Vec<Compile> = Vec::new();
    for (k, v) in text.lines().filter_map(|l| l.split_once('\t')) {
        if k == "task" {
            out.push(Compile::default());
        }
        let Some(c) = out.last_mut() else { continue };
        match k {
            "dest" => c.dest = v.into(),
            "src" => c.src.push(v.into()),
            "cp" => c.cp.push(v.into()),
            "home" => c.home = Some(v.into()),
            "arg" => c.args.push(v.into()),
            _ => {}
        }
    }
    out
}

/// Klasördeki `.class` dosyaları: sınıfın adı ve dosyası.
fn classes(dir: &Path) -> Vec<(String, PathBuf)> {
    let (mut out, mut dirs) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        for p in std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|e| e == "class")
                && let Ok(rel) = p.strip_prefix(dir)
            {
                let parts = rel.with_extension("");
                let name: Vec<_> = parts.iter().map(|x| x.to_string_lossy()).collect();
                out.push((name.join("."), p));
            }
        }
    }
    out.sort();
    out
}

/// JVM'in reddetme nedeninin anlaşılır hâli.
fn reason(e: &str) -> String {
    if ["add", "delete", "change", "hierarchy"].iter().any(|w| e.contains(w)) {
        return s!(
            "Yöntem ya da alan eklendi, silindi ya da imzası değişti; programı yeniden başlat",
            "A method or field was added, removed or changed shape; restart the program"
        )
        .into();
    }
    e.chars().take(200).collect()
}

/// Kaydedilen dosyayı derleyip programa aktarır. Program daha hazır değilse ya da dosya ondan
/// değilse `None`.
pub fn apply(dir: &Path, file: &Path) -> Option<Result<Done, String>> {
    let home = PathBuf::from(std::fs::read_to_string(dir.join("ready")).ok()?);
    let all = compiles(&std::fs::read_to_string(dir.join("compile")).ok()?);
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
    let file = real(file);
    let c = all.into_iter().find(|c| c.src.iter().any(|s| file.starts_with(real(s))))?;
    Some(send(dir, &file, &c, &home))
}

/// Derler, yardımcıya bildirir ve yanıtını bekler.
fn send(dir: &Path, file: &Path, c: &Compile, home: &Path) -> Result<Done, String> {
    let io = |e: std::io::Error| crate::document::io_text(&e);
    let text = std::fs::read_to_string(file).map_err(io)?;
    if text.lines().any(|l| l.trim_start().starts_with("@Mixin(")) {
        return Err(s!(
            "Mixin değişikliği için programı yeniden başlat",
            "Restart the program to apply a mixin change"
        )
        .into());
    }
    let out = dir.join("classes");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(io)?;
    // Sınıf yolu komut satırına sığmayabilir; seçenekler dosyadan okunur.
    let mut args = vec!["-g".to_string(), "-nowarn".into(), "-proc:none".into(), "-d".into()];
    args.push(out.to_string_lossy().into_owned());
    let cp =
        std::env::join_paths(c.cp.iter().chain([&c.dest]).filter(|p| !p.as_os_str().is_empty()));
    let cp = cp.map_err(|e| e.to_string())?;
    if !cp.is_empty() {
        args.extend(["-cp".into(), cp.to_string_lossy().into_owned()]);
    }
    args.extend(c.args.iter().filter(|a| !a.starts_with("-Werror")).cloned());
    args.push(file.to_string_lossy().into_owned());
    let quoted =
        args.iter().map(|a| format!("\"{}\"\n", a.replace('\\', r"\\").replace('"', "\\\"")));
    std::fs::write(dir.join("args"), quoted.collect::<String>()).map_err(io)?;
    // Yalnızca çalıştırma ortamı olan kurulumda derleyici yoktur.
    let kits = [c.home.clone(), Some(home.to_path_buf()), home.parent().map(Path::to_path_buf)];
    let javac = kits.into_iter().flatten().map(|h| tool(&h, "javac")).find(|p| p.is_file());
    let javac = javac.ok_or(s!("javac bulunamadı", "javac was not found"))?;
    let mut at = OsString::from("@");
    at.push(dir.join("args"));
    run(Command::new(javac).arg(at)).map_err(|e| {
        let line = e.lines().find(|l| l.contains("error")).unwrap_or(&e);
        let line = line.rsplit_once(".java:").map_or(line, |x| x.1);
        let line: String = line.chars().take(160).collect();
        f!("Derlenmedi, program eski hâliyle sürüyor: {line}", "Did not compile, the program keeps the old code: {line}"; line)
    })?;
    let list = classes(&out);
    // Daha yüklenmemiş sınıf, yüklenince yeni hâliyle gelsin.
    if !c.dest.as_os_str().is_empty() {
        for (_, p) in &list {
            let to = p.strip_prefix(&out).map(|r| c.dest.join(r));
            if let Ok(to) = to
                && to.is_file()
            {
                std::fs::copy(p, to).map_err(io)?;
            }
        }
    }
    let id = format!("{:x}", std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos()));
    let body = list.iter().map(|(n, p)| format!("{n}\t{}\n", p.display())).collect::<String>();
    std::fs::write(dir.join("go.tmp"), format!("{id}\n{body}")).map_err(io)?;
    std::fs::rename(dir.join("go.tmp"), dir.join("go")).map_err(io)?;
    let answer = dir.join(format!("out-{id}"));
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        if let Ok(t) = std::fs::read_to_string(&answer) {
            let _ = std::fs::remove_file(&answer);
            return match t.split_once(' ') {
                Some(("ok", "0")) => Ok(Done::Later),
                Some(("ok", _)) => Ok(Done::Applied),
                Some((_, e)) => Err(reason(e)),
                None => Err(t),
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_file(dir.join("go"));
    Err(s!(
        "Program yanıt vermedi; duraklatılmış olabilir",
        "The program did not answer; it may be paused"
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Betiğin yazdığı ayarlar okunur; her görev ayrıdır.
    #[test]
    fn reads_settings() {
        let t = "task\t:compileJava\ndest\t/p/build\nsrc\t/p/src a\ncp\t/l/a.jar\ncp\t/l/b.jar\nhome\t/j\narg\t--release\narg\t21\ntask\t:compileTestJava\ndest\t/p/t\n";
        let v = compiles(t);
        assert_eq!((v.len(), v[0].cp.len(), v[1].dest.clone()), (2, 2, "/p/t".into()));
        assert_eq!(
            (v[0].args.join(" "), v[0].src[0].clone()),
            ("--release 21".into(), "/p/src a".into())
        );
    }

    /// Gerçek JVM: lambda içeren sınıf değişir, yöntem eklenince neden yazılır.
    #[cfg(target_os = "linux")]
    #[test]
    fn swaps_lambdas() {
        let Some(jdk) = crate::java::jdks().first() else { return };
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("Ana.java");
        let src = "public class Ana {\n  static final java.util.function.Supplier<String> AD = () -> \"tas\";\n  static String f() { java.util.function.IntSupplier s = () -> 6; return AD.get() + s.getAsInt(); }\n  public static void main(String[] a) throws Exception { while (true) { System.out.println(f()); Thread.sleep(50); } }\n}\n";
        std::fs::write(&file, src).unwrap();
        let swap = prepare(&jdk.home).unwrap();
        assert!(apply(&swap.dir, &file).is_none());
        let agent = swap.single(&file).unwrap();
        let mut c = Command::new(jdk.java());
        let mut p = c.arg(agent).arg(&file).stdout(Stdio::piped()).spawn().unwrap();
        let mut out = std::io::BufRead::lines(std::io::BufReader::new(p.stdout.take().unwrap()));
        assert_eq!(out.next().unwrap().unwrap(), "tas6");
        std::fs::write(&file, src.replace("-> 6", "-> 77")).unwrap();
        assert_eq!(apply(&swap.dir, &file), Some(Ok(Done::Applied)));
        assert!(out.by_ref().take(200).any(|l| l.unwrap() == "tas77"));
        std::fs::write(&file, src.replace("static String f", "static void g() {} static String f"))
            .unwrap();
        assert!(apply(&swap.dir, &file).unwrap().is_err());
        std::fs::write(&file, src.replace("-> 6", "-> yok")).unwrap();
        assert!(apply(&swap.dir, &file).unwrap().unwrap_err().contains("Derlenmedi"));
        p.kill().unwrap();
        p.wait().unwrap();
    }
}
