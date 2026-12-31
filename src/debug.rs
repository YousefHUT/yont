//! Hangi komutun hangi hata ayıklayıcıyla, nasıl başlatılacağı. Arayüzü bilmez.

use crate::dap::Adapter;
use crate::godot::free_port;
use crate::python;
use crate::run::{Env, quote};
use crate::{config, f, fetch, s};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Hata ayıklanabilecek bir çalıştırma seçeneği.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Programın çalışacağı klasör.
    pub dir: PathBuf,
    /// Dile göre başlatma tarifi.
    pub kind: Kind,
}

/// Dile göre başlatma tarifi.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Python dosyası ya da modülü.
    Python {
        /// Yorumlayıcı.
        exe: PathBuf,
        /// `-m` ile çalışan modül.
        module: Option<String>,
        /// Çalıştırılacak dosya.
        file: Option<PathBuf>,
        /// Programın argümanları.
        args: Vec<String>,
    },
    /// Derlenmiş program.
    Native {
        /// Önce terminalde çalışacak derleme komutu.
        build: String,
        /// Derlenen programın yeri.
        find: Find,
        /// Programın argümanları.
        args: Vec<String>,
    },
    /// Assembly dosyası.
    Asm {
        /// İşlemcinin kısa adı.
        arch: String,
        /// Önce terminalde çalışacak derleme komutu.
        build: String,
    },
    /// Ruby programı.
    Ruby {
        /// `ruby` programı.
        exe: PathBuf,
        /// Dosya ve argümanları.
        args: Vec<String>,
    },
    /// PHP programı ya da geliştirme sunucusu.
    Php {
        /// `php` programı.
        exe: PathBuf,
        /// Dosya ya da `-S adres`, sonra argümanlar.
        args: Vec<String>,
    },
    /// Node.js programı ya da `package.json` betiği.
    Js {
        /// `node` ya da paket yöneticisi.
        exe: PathBuf,
        /// Dosyadan önceki argümanlar; betikte `run ad`.
        before: Vec<String>,
        /// Çalıştırılacak dosya.
        file: Option<PathBuf>,
        /// Programın argümanları.
        args: Vec<String>,
    },
    /// .NET projesi ya da tek C# dosyası.
    Dotnet {
        /// `dotnet` programı.
        exe: PathBuf,
        /// Derlenecek proje ya da dosya; boşsa klasördeki proje.
        target: String,
        /// Programın argümanları.
        args: Vec<String>,
    },
    /// Java dosyası ya da Gradle görevi.
    Java {
        /// `java` ya da Gradle programı.
        exe: PathBuf,
        /// Argümanları; hata ayıklama bayrağı sonradan eklenir.
        args: Vec<String>,
        /// Gradle başlatıyor.
        gradle: bool,
    },
    /// Godot projesi.
    Godot {
        /// Godot programı.
        exe: PathBuf,
    },
}

/// Derlenen programın nasıl bulunacağı.
#[derive(Debug, Clone, PartialEq)]
pub enum Find {
    /// Yeri bellidir.
    Path(PathBuf),
    /// Klasörün içinde adı aranır.
    Name(PathBuf, String),
    /// Klasördeki en yeni program; orada yalnızca derleyicinin çıkardıkları durur.
    Newest(PathBuf),
    /// Klasördeki Makefile'ın çıkardığı program: adı orada geçer ya da verilen andan sonra derlenmiştir.
    Made(PathBuf, std::time::SystemTime),
    /// `cargo build` çıktısından okunur: cargo'nun yolu ve derleme argümanları.
    Cargo(PathBuf, Vec<String>),
}

/// Komutu sözcüklere ayırır; tırnak içindeki boşluk bölmez.
fn words(cmd: &str) -> Vec<String> {
    let (mut v, mut cur, mut quote, mut any) = (Vec::new(), String::new(), None, false);
    for c in cmd.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => (quote, any) = (Some(c), true),
            None if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    v.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            None => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        v.push(cur);
    }
    v
}

/// Derlemelerin gideceği, projeye ait önbellek klasörü.
fn build_dir(dir: &Path) -> PathBuf {
    let key = config::hash(dir.as_os_str().as_encoded_bytes());
    config::cache_dir().join("debug").join(format!("{key:016x}"))
}

/// Komut hata ayıklanabiliyorsa tarifi. `cmd` yer tutucularıyla gelir.
pub fn plan(
    cmd: &str,
    tool: &str,
    program: Option<&Path>,
    dir: &Path,
    file: Option<&Path>,
) -> Option<Plan> {
    let w = words(cmd);
    let fill = |s: &String| -> Option<String> {
        let path = |p: &Path| p.to_string_lossy().into_owned();
        Some(match s.as_str() {
            "{file}" | "{dosya}" => path(file?),
            "{project}" | "{proje}" => path(dir),
            _ => s.clone(),
        })
    };
    if w.first()? != "{program}" {
        return None;
    }
    if let Some(a) = crate::asm::of_command(cmd) {
        // Son adım programı çalıştırır; öncekiler derler.
        let build = cmd.rsplit_once(" && ")?.0;
        let build = crate::run::expand(build, program, tool, file, dir)?;
        return Some(Plan { dir: dir.into(), kind: Kind::Asm { arch: a.id.clone(), build } });
    }
    let exe = program?.to_path_buf();
    let rest: Vec<String> = w[1..].iter().map(fill).collect::<Option<_>>()?;
    let own = |kind| Some(Plan { dir: dir.into(), kind });
    let args = |v: &[String]| v.to_vec();
    match tool {
        "python" => {
            let i = rest.iter().position(|a| !a.starts_with('-') || a == "-m")?;
            if rest[i] == "-m" {
                let module = Some(rest.get(i + 1)?.clone());
                return own(Kind::Python { exe, module, file: None, args: args(&rest[i + 2..]) });
            }
            let mut a = args(&rest[i + 1..]);
            // Django kendini ikinci süreçte yeniden başlatır; breakpoint'ler orada çalışmaz.
            if rest[i].ends_with("manage.py") && a.first().is_some_and(|x| x == "runserver") {
                a.push("--noreload".into());
            }
            own(Kind::Python { exe, module: None, file: Some(dir.join(&rest[i])), args: a })
        }
        "cargo" if rest.first().is_some_and(|a| a == "run") => {
            let cut = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
            let what = args(&rest[1..cut]);
            let list = what.iter().map(|a| format!(" {}", quote(a))).collect::<String>();
            own(Kind::Native {
                build: format!("{} build{list}", quote(&exe.to_string_lossy())),
                find: Find::Cargo(exe, what),
                args: args(rest.get(cut + 1..).unwrap_or(&[])),
            })
        }
        "cc" | "c++" | "rustc" if cmd.contains(" -o ") => {
            let name = if cfg!(windows) { "run-debug.exe" } else { "run-debug" };
            let out = config::cache_dir().join(name);
            let level = if tool == "rustc" { "-g" } else { "-g -O0" };
            let (e, src) = (exe.to_string_lossy(), file?.to_string_lossy());
            let build = format!(
                "{} {level} {} -o {}",
                quote(&e),
                quote(&src),
                quote(&out.to_string_lossy())
            );
            own(Kind::Native { build, find: Find::Path(out), args: Vec::new() })
        }
        "java" if !rest.is_empty() => own(Kind::Java { exe, args: rest, gradle: false }),
        "gradle" if rest.last().is_some_and(|t| java_task(t)) => {
            own(Kind::Java { exe, args: rest, gradle: true })
        }
        "ruby" if !rest.is_empty() => own(Kind::Ruby { exe, args: rest }),
        "php" if !rest.is_empty() => own(Kind::Php { exe, args: rest }),
        "zig" if rest.len() == 2 && rest[0] == "run" => {
            let name = if cfg!(windows) { "run-zig.exe" } else { "run-zig" };
            let out = config::cache_dir().join(name);
            let (e, f, o) = (exe.to_string_lossy(), quote(&rest[1]), out.to_string_lossy());
            let build =
                format!("{} build-exe {f} {}", quote(&e), quote(&format!("-femit-bin={o}")));
            own(Kind::Native { build, find: Find::Path(out), args: Vec::new() })
        }
        "zig" if rest == ["build", "run"] => own(Kind::Native {
            build: format!("{} build", quote(&exe.to_string_lossy())),
            find: Find::Newest(dir.join("zig-out/bin")),
            args: Vec::new(),
        }),
        "go" if rest.len() == 2 && rest[0] == "run" => {
            let name = if cfg!(windows) { "run-go.exe" } else { "run-go" };
            let out = config::cache_dir().join(name);
            // İki derleyici de değişkenlerin okunması için iyileştirmeyi ayrı bayrakla kapatır.
            let flags = if gccgo(&exe) { "-gccgoflags=-g -O0" } else { "-gcflags=all=-N -l" };
            let build = format!(
                "{} build {} -o {} {}",
                quote(&exe.to_string_lossy()),
                quote(flags),
                quote(&out.to_string_lossy()),
                quote(&rest[1])
            );
            own(Kind::Native { build, find: Find::Path(out), args: Vec::new() })
        }
        // Makefile ne derlediğini söylemez; çıkan program klasörde aranır.
        "make" if rest.is_empty() && file.is_some_and(compiled) => own(Kind::Native {
            build: quote(&exe.to_string_lossy()),
            find: Find::Made(dir.into(), std::time::SystemTime::now()),
            args: Vec::new(),
        }),
        "cmake" => {
            // `… && ./build/ad`: çalıştırılacak program son sözcüktür.
            let last = cmd.rsplit("&&").next().filter(|_| cmd.matches("&&").count() == 2)?;
            let name = Path::new(last.trim()).file_name()?.to_string_lossy().into_owned();
            let to = build_dir(dir);
            let (e, b) = (quote(&exe.to_string_lossy()), quote(&to.to_string_lossy()));
            let build = format!(
                "{e} -S . -B {b} -DCMAKE_BUILD_TYPE=Debug && {e} --build {b} --config Debug"
            );
            own(Kind::Native { build, find: Find::Name(to, name), args: Vec::new() })
        }
        "node" => {
            // Değerini ayrı argümanda alan seçenekler dosya adı sanılmasın.
            let pair = ["--import", "--require", "-r", "--loader", "--env-file"];
            let mut i = 0;
            while rest.get(i)?.starts_with('-') {
                i += if pair.contains(&rest[i].as_str()) { 2 } else { 1 };
            }
            let file = Some(dir.join(rest.get(i)?));
            own(Kind::Js { exe, before: args(&rest[..i]), file, args: args(&rest[i + 1..]) })
        }
        "npm" | "pnpm" | "yarn" if rest.len() == 2 && rest[0] == "run" => {
            own(Kind::Js { exe, before: rest, file: None, args: Vec::new() })
        }
        "dotnet" if rest.first().is_some_and(|a| a == "run") => {
            let cut = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
            let target = match &rest[1..cut] {
                [] => String::new(),
                [f] if !f.starts_with('-') => f.clone(),
                [p, f] if p == "--project" => f.clone(),
                _ => return None,
            };
            own(Kind::Dotnet { exe, target, args: args(rest.get(cut + 1..).unwrap_or(&[])) })
        }
        "godot" if !rest.iter().any(|a| a == "-e") => own(Kind::Godot { exe }),
        _ => None,
    }
}

/// Komutun çıktısı; başarısızsa `None`.
fn output(cmd: &mut Command) -> Option<String> {
    let o = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// `go` komutu GCC'nin derleyicisini mi kullanıyor. Yanıt programın yoluna göre saklanır.
fn gccgo(exe: &Path) -> bool {
    /// Bilinen `go` programları.
    static SEEN: std::sync::Mutex<Vec<(PathBuf, bool)>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap();
    if let Some(x) = seen.iter().find(|x| x.0 == exe) {
        return x.1;
    }
    let yes = output(Command::new(exe).arg("version")).is_some_and(|t| t.contains("gccgo"));
    seen.push((exe.into(), yes));
    yes
}

/// Derlenen dillerin kaynak dosyası.
fn compiled(p: &Path) -> bool {
    let e = crate::document::ext_of(p);
    crate::asm::is_asm(&e) || ["c", "h", "cc", "cpp", "cxx", "hpp", "hh", "hxx"].contains(&&*e)
}

/// Dosya çalıştırılabilir bir program: nesne dosyası ve kitaplık değil.
fn runs(p: &Path) -> bool {
    use std::io::Read;
    let mut b = [0u8; 18];
    let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return false };
    if name.ends_with(".o")
        || name.contains(".so")
        || p.components().any(|c| c.as_os_str() == ".git")
    {
        return false;
    }
    let read = std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b));
    if read.is_err() {
        return false;
    }
    // ELF'te tür: 2 sabit adresli, 3 konumdan bağımsız program.
    let kind = if b[5] == 2 { b[17] } else { b[16] };
    &b[..4] == b"\x7fELF" && (kind == 2 || kind == 3)
        || cfg!(windows) && name.ends_with(".exe")
        || cfg!(target_os = "macos") && b[..4] == [0xcf, 0xfa, 0xed, 0xfe] && b[12] == 2
}

/// Derlenmiş programı bulur.
pub fn locate(find: &Find, dir: &Path) -> Option<PathBuf> {
    match find {
        Find::Path(p) => p.is_file().then(|| p.clone()),
        Find::Name(root, name) => {
            // Visual Studio programı `Debug` alt klasörüne koyar.
            let walk = ignore::WalkBuilder::new(root)
                .standard_filters(false)
                .max_depth(Some(4))
                .build()
                .flatten();
            walk.map(|e| e.into_path())
                .find(|p| p.is_file() && p.file_name().is_some_and(|n| n == name.as_str()))
        }
        Find::Newest(root) => {
            let all = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path());
            let all = all.filter(|p| runs(p));
            all.max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
        }
        Find::Made(root, since) => {
            let read = |n: &str| std::fs::read_to_string(root.join(n)).unwrap_or_default();
            let make = read("Makefile") + &read("makefile");
            // Klasörde duran ilgisiz bir program yanlışlıkla başlatılmasın.
            let made = |p: &PathBuf| {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                let word = |c: char| c.is_whitespace() || "/:=$(){}\"';,".contains(c);
                name.is_some_and(|n| make.split(word).any(|w| w == n))
                    || p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= *since)
            };
            let walk =
                ignore::WalkBuilder::new(root).standard_filters(false).max_depth(Some(5)).build();
            let all = walk.flatten().map(|e| e.into_path()).filter(|p| runs(p) && made(p));
            all.max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
        }
        Find::Cargo(cargo, args) => {
            let mut c = Command::new(cargo);
            c.arg("build").args(args).args(["--message-format", "json"]).current_dir(dir);
            let t = output(&mut c)?;
            // Son `executable` istenen programdır; öncekiler derleme betikleri olabilir.
            t.lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter_map(|v| v["executable"].as_str().map(PathBuf::from))
                .next_back()
        }
    }
}

/// yont'un kendi `debugpy` kopyasının klasörü; derlenmiş parçaları Python sürümüne bağlıdır.
fn debugpy_dir(version: &str) -> PathBuf {
    config::cache_dir().join("debugpy").join(python::minor(version).join("."))
}

/// `debugpy` bağdaştırıcısı: yont'un kopyası ya da ortamda kurulu olan.
pub fn debugpy(exe: &Path) -> Option<PathBuf> {
    let version = python::inspect(exe)?.version;
    let own = debugpy_dir(&version).join("debugpy/adapter");
    if own.is_dir() {
        return Some(own);
    }
    if let Some(env) = python::env_of(exe) {
        let lib = format!("lib/python{}/site-packages", python::minor(&version).join("."));
        let p = [lib.as_str(), "Lib/site-packages"].map(|l| env.join(l).join("debugpy/adapter"));
        return p.into_iter().find(|p| p.is_dir());
    }
    let code = "import debugpy, os; print(os.path.dirname(debugpy.__file__))";
    let at = output(Command::new(exe).args(["-c", code]))?;
    Some(Path::new(at.trim()).join("adapter")).filter(|p| p.is_dir())
}

/// `debugpy`'yi yont'un önbelleğine kurar. Projenin ortamı ve sistem Python'u değişmez.
pub fn install_debugpy(exe: &Path, env: &Env) -> Result<(), String> {
    let version = python::inspect(exe).map(|p| p.version).unwrap_or_default();
    let (to, minor) = (debugpy_dir(&version), python::minor(&version).join("."));
    // Yarım inen kopya kullanılmasın diye başka adla kurulur, bitince yerine taşınır.
    let tmp = to.with_extension(format!("part{}", std::process::id()));
    // Sürüm ve bütün tekerleklerin SHA-256 özetleri sabittir; tutmayanı pip de uv de kurmaz.
    let list = to.with_extension(format!("txt{}", std::process::id()));
    let io = |e: std::io::Error| crate::document::io_text(&e);
    std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(io)?;
    std::fs::write(&list, include_str!("debugpy.txt")).map_err(io)?;
    let mut tries: Vec<Command> = Vec::new();
    if let Some(uv) = env.which("uv") {
        let mut c = Command::new(uv);
        c.args(["pip", "install", "--python"])
            .arg(exe)
            .arg("--target")
            .arg(&tmp)
            .args(["--only-binary", ":all:", "--require-hashes", "-r"])
            .arg(&list);
        tries.push(c);
    }
    // Ortamda pip olmayabilir; o zaman sistemdeki pip aynı sürüm için indirir.
    for py in [Some(exe.to_path_buf()), env.which("python3"), env.which("python")] {
        let Some(py) = py else { continue };
        let mut c = Command::new(py);
        c.args(["-m", "pip", "install", "--no-input", "--only-binary=:all:", "--python-version"]);
        c.arg(&minor).arg("--target").arg(&tmp).args(["--require-hashes", "-r"]).arg(&list);
        tries.push(c);
    }
    let mut last = s!("pip ya da uv bulunamadı", "neither pip nor uv was found").to_string();
    for mut c in tries {
        let _ = std::fs::remove_dir_all(&tmp);
        match c.stdin(Stdio::null()).output() {
            Ok(o) if o.status.success() && tmp.join("debugpy/adapter").is_dir() => {
                let _ = std::fs::remove_dir_all(&to);
                let _ = std::fs::remove_file(&list);
                return std::fs::rename(&tmp, &to).map_err(io);
            }
            Ok(o) => {
                let t = String::from_utf8_lossy(&o.stderr);
                let line = t.lines().rev().find(|l| !l.trim().is_empty());
                last = line.unwrap_or(&last).trim().to_string();
            }
            Err(e) => last = crate::document::io_text(&e),
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&list);
    Err(last)
}

/// Başlatılacak bağdaştırıcı ve `launch` isteğinin argümanları.
pub struct Launch {
    /// Bağlantı.
    pub adapter: Adapter,
    /// `initialize` için bağdaştırıcının adı.
    pub name: &'static str,
    /// `launch` ya da `attach` argümanları.
    pub args: Value,
    /// Çalışan bir öykünücüye bağlanılır.
    pub attach: bool,
}

/// Python programını başlatır; program yont'un terminalinde çalışır.
pub fn python(p: &Plan, adapter: &Path) -> Option<Launch> {
    let Kind::Python { exe, module, file, args } = &p.kind else { return None };
    let mut v = json!({
        "type": "python", "request": "launch", "cwd": p.dir, "args": args, "python": [exe],
        "console": "integratedTerminal", "justMyCode": true, "subProcess": false,
        // Çift alt çizgili adlar ve fonksiyonlar listeyi kalabalıklaştırır.
        "variablePresentation": {"special": "hide", "function": "hide"}
    });
    match (module, file) {
        (Some(m), _) => v["module"] = m.as_str().into(),
        (_, f) => v["program"] = json!(f),
    }
    let cmd = vec![exe.into(), adapter.into()];
    Some(Launch {
        adapter: Adapter { cmd, dir: p.dir.clone(), ..Default::default() },
        name: "debugpy",
        args: v,
        attach: false,
    })
}

/// `gdb --version` satırındaki ana sürüm.
fn gdb_version(text: &str) -> Option<u32> {
    let l = text.lines().next()?;
    l.split_whitespace().rev().find_map(|w| w.split_once('.')?.0.parse().ok())
}

/// Derlenmiş programı başlatır. `tty` programın yazacağı terminaldir.
pub fn native(p: &Plan, program: &Path, tty: Option<&Path>, env: &Env) -> Result<Launch, String> {
    let none = (Find::Path(PathBuf::new()), Vec::new());
    let (find, args) = match &p.kind {
        Kind::Native { find, args, .. } => (find, args),
        _ => (&none.0, &none.1),
    };
    let launch = json!({"program": program, "args": args, "cwd": p.dir});
    let gdb = env.which("gdb").filter(|g| {
        // Protokol desteği gdb 14 ile geldi.
        let v = output(Command::new(g).arg("--version"));
        v.and_then(|v| gdb_version(&v)).is_some_and(|v| v >= 14)
    });
    if let Some(gdb) = gdb {
        let mut cmd: Vec<OsString> = vec![gdb.into()];
        cmd.extend(["-q", "-nx", "--interpreter=dap"].map(OsString::from));
        let mut set = |s: String| cmd.extend(["-iex".into(), s.into()]);
        set("set debuginfod enabled off".into());
        if let Some(t) = tty {
            set(format!("set inferior-tty {}", t.display()));
        }
        let mut vars = Vec::new();
        // Rust'ın `Vec` ve `String` gibi türlerini okunur gösteren betikler araç zinciriyle gelir.
        if let Find::Cargo(cargo, _) = find
            && let Some(root) =
                output(Command::new(cargo.with_file_name("rustc")).args(["--print", "sysroot"]))
        {
            let etc = Path::new(root.trim()).join("lib/rustlib/etc");
            if etc.is_dir() {
                set(format!("add-auto-load-safe-path {}", etc.display()));
                cmd.push(format!("--directory={}", etc.display()).into());
                vars.push(("PYTHONPATH".to_string(), etc.into_os_string()));
            }
        }
        if matches!(&p.kind, Kind::Native { build, .. } if build.contains("-gccgoflags") || build.contains("zig"))
        {
            let script = config::cache_dir().join("gdb-types.py");
            let _ = std::fs::create_dir_all(config::cache_dir());
            if std::fs::write(&script, include_str!("gdb_types.py")).is_ok() {
                cmd.extend(["-iex".into(), format!("source {}", script.display()).into()]);
            }
        }
        let adapter = Adapter { cmd, dir: p.dir.clone(), env: vars, ..Default::default() };
        return Ok(Launch { adapter, name: "gdb", args: launch, attach: false });
    }
    let lldb = env.which("lldb-dap").or_else(|| {
        let at = output(Command::new("xcrun").args(["-f", "lldb-dap"]))
            .filter(|_| cfg!(target_os = "macos"))?;
        Some(PathBuf::from(at.trim())).filter(|p| p.is_file())
    });
    let Some(lldb) = lldb else {
        return Err(s!(
            "Hata ayıklamak için gdb 14 ya da lldb-dap kurulu olmalı",
            "Debugging needs gdb 14 or lldb-dap installed"
        )
        .into());
    };
    let mut args = launch;
    args["runInTerminal"] = (!cfg!(windows)).into();
    let adapter = Adapter { cmd: vec![lldb.into()], dir: p.dir.clone(), ..Default::default() };
    Ok(Launch { adapter, name: "lldb-dap", args, attach: false })
}

/// Aracın yolu; yoksa adını söyleyen hata.
fn found(p: Option<PathBuf>, name: &str) -> Result<PathBuf, String> {
    p.ok_or_else(|| f!("{name} bulunamadı", "{name} was not found"; name))
}

/// Öykünücünün gdb'yi beklediği yerel soket. Yalnızca bu kullanıcı bağlanabilir.
pub fn gdb_socket() -> PathBuf {
    /// Açılan oturumların sayısı; aynı anda açık iki çalışma alanı aynı soketi kullanmasın.
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir());
    dir.unwrap_or_else(std::env::temp_dir).join(format!("yont-gdb-{}-{n}", std::process::id()))
}

/// Assembly programını başlatır: kendi işlemcimizse doğrudan, değilse öykünücüdeki programa bağlanarak.
/// `hold` ise ilk komutta durur.
pub fn asm(
    p: &Plan,
    program: &Path,
    tty: Option<&Path>,
    socket: Option<&Path>,
    hold: bool,
    env: &Env,
) -> Result<Launch, String> {
    let mut l = native(p, program, tty, env)?;
    let Some(s) = socket else {
        l.args["stopOnEntry"] = hold.into();
        return Ok(l);
    };
    if l.name != "gdb" {
        return Err(s!(
            "Öykünücüde hata ayıklamak için gdb 14 gerekir",
            "Debugging in the emulator needs gdb 14"
        )
        .into());
    }
    // Öykünücü açılıp soketi kurana kadar beklenir.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while !s.exists() {
        if std::time::Instant::now() > end {
            return Err(s!("öykünücü başlamadı", "the emulator did not start").into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    l.args = json!({"program": program, "target": s});
    l.attach = true;
    Ok(l)
}

/// Tarifin gerektirdiği, bu bilgisayarda bulunmayan indirilebilir araç.
pub fn missing(p: &Plan, env: &Env) -> Option<fetch::Package> {
    match p.kind {
        Kind::Js { .. } => Some(fetch::JS_DEBUG).filter(|p| p.installed().is_none()),
        Kind::Java { .. } => Some(fetch::JDTLS).filter(|p| p.installed().is_none()),
        Kind::Php { .. } => Some(fetch::PHP_DEBUG).filter(|p| p.installed().is_none()),
        // Derlenen parçası Ruby'nin sürümüne bağlıdır; sürüm değişince yeniden kurulur.
        Kind::Ruby { ref exe, .. } => ruby_debug(exe).is_none().then_some(fetch::RUBY_DEBUG),
        Kind::Dotnet { .. } if env.which("netcoredbg").is_none() => {
            fetch::netcoredbg().filter(|p| p.installed().is_none())
        }
        _ => None,
    }
}

/// yont'un kurduğu Ruby hata ayıklayıcısı: programı ve bu Ruby için kitaplık yolları.
fn ruby_debug(exe: &Path) -> Option<(PathBuf, OsString)> {
    let main = fetch::RUBY_DEBUG.installed()?;
    let paths = crate::ruby::paths(exe, &fetch::RUBY_DEBUG.dir(), &["debug-1.13.3"])?;
    Some((main, paths))
}

/// Terminalde başlatılacak program: yolu, argümanları ve ortam değişkenleri.
pub type Start = (String, Vec<String>, Vec<(String, OsString)>);

/// Ruby programının terminal komutu ve ona yerel soketten bağlanma tarifi.
pub fn ruby(p: &Plan) -> Result<(Start, Launch), String> {
    let Kind::Ruby { exe, args } = &p.kind else { return Err(String::new()) };
    let (rdbg, paths) = ruby_debug(exe).ok_or("rdbg")?;
    let socket = gdb_socket();
    let path = |p: &Path| p.to_string_lossy().into_owned();
    let mut list = vec![path(&rdbg), "--open".into(), "--no-color".into(), "-c".into()];
    list.insert(2, format!("--sock-path={}", socket.display()));
    list.extend(["--".into(), path(exe)]);
    list.extend(args.iter().cloned());
    let env = vec![
        ("RUBYLIB".to_string(), paths),
        // Bağlanma iletileri programın çıktısına karışmasın.
        ("RUBY_DEBUG_LOG_LEVEL".to_string(), "FATAL".into()),
    ];
    let adapter = Adapter { dir: p.dir.clone(), socket: Some(socket), ..Default::default() };
    let args = json!({"localfs": true, "nonstop": true});
    Ok(((path(exe), list, env), Launch { adapter, name: "rdbg", args, attach: true }))
}

/// Gradle görevi bir Java programı başlatıyor: `run`, `runClient`, `:fabric:runServer`, `test`.
pub fn java_task(task: &str) -> bool {
    let name = task.rsplit(':').next().unwrap_or(task);
    name.starts_with("run") || matches!(name, "bootRun" | "test")
}

/// Hata ayıklayıcıyı bekleyerek açılan Java programı. Kapısını kendisi yazar.
pub fn java(p: &Plan, swap: Option<&crate::hotswap::Swap>) -> Result<Start, String> {
    let Kind::Java { exe, args, gradle } = &p.kind else { return Err(String::new()) };
    let mut list = args.clone();
    let mut env = Vec::new();
    if *gradle {
        list.push("--debug-jvm".into());
        if let Some(j) = crate::java::for_gradle(&p.dir)? {
            env.push(("JAVA_HOME".to_string(), j.home.into()));
        }
        if let Some((more, var)) = swap.map(crate::hotswap::Swap::gradle) {
            list.extend(more);
            env.push(var);
        }
    } else {
        // Kapı bellidir: sınıf değişince yont aynı kapıdan yeniden bağlanır.
        let port = free_port().ok_or("127.0.0.1")?;
        let agent = "-agentlib:jdwp=transport=dt_socket,server=y,suspend=y,address=127.0.0.1:";
        list.insert(0, format!("{agent}{port}"));
        let file = args.first().map(|a| p.dir.join(a)).filter(|f| f.is_file());
        if let Some(a) = swap.zip(file).and_then(|(s, f)| s.single(&f)) {
            list.insert(0, a);
        }
    }
    Ok((exe.to_string_lossy().into_owned(), list, env))
}

/// Terminalde yazan hata ayıklama kapısı. Dar pencerede satır bölünmüş olabilir.
pub fn java_port(screen: &str) -> Option<u16> {
    let one: String = screen.split_whitespace().collect();
    let at = one.rsplit_once("Listeningfortransportdt_socketataddress:")?.1;
    let at = at.rsplit_once("127.0.0.1:").map_or(at, |x| x.1);
    let digits: String = at.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Çalışan Java programına bağlanma tarifi. `adapter` sunucudaki hata ayıklayıcının kapısıdır.
pub fn java_attach(p: &Plan, adapter: u16, port: u16) -> Launch {
    let adapter = Adapter { dir: p.dir.clone(), port: Some(adapter), ..Default::default() };
    let args = json!({"type": "java", "hostName": "127.0.0.1", "port": port, "timeout": 10_000});
    Launch { adapter, name: "java-debug", args, attach: true }
}

/// PHP'nin Xdebug'ı yükleyen bayrakları; eklenti kurulu değilse açıklaması.
fn xdebug(exe: &Path) -> Result<Vec<String>, String> {
    let on = |flags: &[&str]| {
        let mut c = Command::new(exe);
        c.args(flags).args(["-r", "exit(extension_loaded('xdebug') ? 0 : 1);"]);
        c.stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::null());
        c.status().is_ok_and(|s| s.success())
    };
    // Ayar dosyasında zaten açıksa ikinci kez yüklenmez.
    if on(&[]) {
        return Ok(Vec::new());
    }
    let load = "-dzend_extension=xdebug";
    if on(&[load]) {
        return Ok(vec![load.into()]);
    }
    Err(s!(
        "PHP'nin Xdebug eklentisi kurulu değil; sistemin paketlerinden kurulur (ör. xdebug, php-xdebug)",
        "PHP's Xdebug extension is not installed; get it from your system's packages (e.g. xdebug, php-xdebug)"
    )
    .into())
}

/// PHP programının komutu ve bağdaştırıcısı. Bağdaştırıcı dinlemeye başlayınca program açılır.
pub fn php(p: &Plan, adapter: Option<PathBuf>, env: &Env) -> Result<(Start, Launch), String> {
    let Kind::Php { exe, args } = &p.kind else { return Err(String::new()) };
    let mut list = xdebug(exe)?;
    let node = found(env.which("node"), "node")?;
    let port = free_port().ok_or("127.0.0.1")?;
    list.extend(["-dxdebug.mode=debug", "-dxdebug.start_with_request=yes"].map(String::from));
    list.push(format!("-dxdebug.client_port={port}"));
    list.push("-dxdebug.client_host=127.0.0.1".into());
    list.extend(args.iter().cloned());
    let cmd = vec![node.into(), adapter.ok_or("php-debug")?.into()];
    let adapter = Adapter { cmd, dir: p.dir.clone(), ..Default::default() };
    let launch = json!({"type": "php", "request": "launch", "port": port, "hostname": "127.0.0.1"});
    let start = (exe.to_string_lossy().into_owned(), list, Vec::new());
    Ok((start, Launch { adapter, name: "php-debug", args: launch, attach: false }))
}

/// Node.js programını başlatır; program yont'un terminalinde çalışır.
pub fn js(p: &Plan, env: &Env) -> Result<Launch, String> {
    let Kind::Js { exe, before, file, args } = &p.kind else { return Err(String::new()) };
    let server = fetch::JS_DEBUG.installed().ok_or("js-debug")?;
    let node = found(env.which("node"), "node")?;
    let port = free_port().ok_or("127.0.0.1")?;
    // Derlenmiş TypeScript'in kaynak haritaları yalnızca projenin kendi dosyalarında aranır.
    let own = json!([format!("{}/**", p.dir.display()), "!**/node_modules/**"]);
    let mut v = json!({
        "type": "pwa-node", "request": "launch", "name": "yont", "cwd": p.dir, "args": args,
        "console": "integratedTerminal", "skipFiles": ["<node_internals>/**"],
        "runtimeExecutable": exe, "runtimeArgs": before, "sourceMaps": true,
        "outFiles": [format!("{}/**/*.(m|c|)js", p.dir.display()), "!**/node_modules/**"],
        "resolveSourceMapLocations": own, "rootPath": p.dir, "__workspaceFolder": p.dir
    });
    if let Some(f) = file {
        v["program"] = json!(f);
    }
    let cmd = vec![node.into(), server.into(), port.to_string().into(), "127.0.0.1".into()];
    let adapter = Adapter { cmd, dir: p.dir.clone(), port: Some(port), ..Default::default() };
    Ok(Launch { adapter, name: "js-debug", args: v, attach: false })
}

/// .NET projesini derleyen komut.
pub fn dotnet_build(exe: &Path, target: &str) -> String {
    let t = if target.is_empty() { String::new() } else { format!(" {}", quote(target)) };
    format!("{} build{t}", quote(&exe.to_string_lossy()))
}

/// Derlenen .NET programının dosyası ve çalışacağı klasör; projenin kendisinden okunur.
fn dotnet_program(p: &Plan, exe: &Path, target: &str) -> Result<(PathBuf, PathBuf), String> {
    let ask = |framework: Option<&str>| -> Option<Value> {
        let mut c = Command::new(exe);
        c.arg("build").args((!target.is_empty()).then_some(target)).current_dir(&p.dir);
        c.args(framework.map(|f| format!("-p:TargetFramework={f}")));
        for k in ["TargetPath", "OutputType", "RunWorkingDirectory", "TargetFrameworks"] {
            c.arg(format!("-getProperty:{k}"));
        }
        serde_json::from_str::<Value>(&output(&mut c)?).ok().map(|v| v["Properties"].clone())
    };
    let none = || s!("derlenen program bulunamadı", "the built program was not found").to_string();
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let mut v = ask(None).ok_or_else(none)?;
    // Birden çok sürüm için derlenen projede ilk uygun sürüm seçilir.
    if text(&v, "TargetPath").is_empty() {
        let all = text(&v, "TargetFrameworks");
        let first = all.split(';').find(|f| cfg!(windows) || !f.contains("-windows"));
        v = ask(first.filter(|f| !f.is_empty())).ok_or_else(none)?;
    }
    if text(&v, "OutputType").eq_ignore_ascii_case("library") {
        return Err(s!(
            "bu proje bir kitaplık, çalıştırılamaz",
            "this project is a library and cannot run"
        )
        .into());
    }
    let dll = PathBuf::from(text(&v, "TargetPath"));
    let dir = PathBuf::from(text(&v, "RunWorkingDirectory"));
    let dir = if dir.is_dir() { dir } else { p.dir.clone() };
    if dll.is_file() { Ok((dll, dir)) } else { Err(none()) }
}

/// `dotnet run` gibi, projenin ilk başlatma profilindeki ortam değişkenleri ve adresler.
fn dotnet_profile(project: &Path) -> serde_json::Map<String, Value> {
    let file = project.join("Properties/launchSettings.json");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let all = v["profiles"].as_object().into_iter().flatten().map(|(_, v)| v);
    let Some(p) = all.into_iter().find(|v| v["commandName"] == json!("Project")) else {
        return Default::default();
    };
    let mut env = p["environmentVariables"].as_object().cloned().unwrap_or_default();
    if let Some(u) = p["applicationUrl"].as_str() {
        env.entry("ASPNETCORE_URLS").or_insert_with(|| u.into());
    }
    env
}

/// Dağıtımın .NET paketi `libunwind`'a bağlanmadan derlenmişse hata ayıklayıcıya verilecek kütüphane.
///
/// Arch'ın `dotnet-runtime` paketi böyledir: `libmscordaccore.so` yüklenemez ve her hata ayıklayıcı
/// `0x80131c3c` ile durur.
fn unwind_fix(dotnet: &Path) -> Option<PathBuf> {
    use object::{Object, ObjectSymbol};
    if !cfg!(target_os = "linux") {
        return None;
    }
    let root = std::fs::canonicalize(dotnet).ok()?;
    let all = std::fs::read_dir(root.parent()?.join("shared/Microsoft.NETCore.App")).ok()?;
    let bad = all.flatten().any(|d| {
        let Ok(b) = std::fs::read(d.path().join("libmscordaccore.so")) else { return false };
        let Ok(o) = object::File::parse(&*b) else { return false };
        let linked = b.windows(10).any(|w| w == b"libunwind." || w == b"libunwind-");
        !linked
            && o.dynamic_symbols().any(|s| {
                s.is_undefined()
                    && s.name().is_ok_and(|n| {
                        n.starts_with("_U") && (n.contains("x86_64_") || n.contains("aarch64_"))
                    })
            })
    });
    let name = format!("libunwind-{}.so.8", std::env::consts::ARCH);
    ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu"]
        .iter()
        .map(|d| Path::new(d).join(&name))
        .find(|p| bad && p.is_file())
}

/// .NET hata ayıklayıcısı: sistemde kurulu olan ya da yont'un indirdiği.
pub fn netcoredbg(env: &Env) -> Option<PathBuf> {
    env.which("netcoredbg").or_else(|| fetch::netcoredbg()?.installed())
}

/// Derlenmiş .NET programını başlatır. `tty` programın okuyup yazacağı terminaldir.
pub fn dotnet(p: &Plan, tool: Option<PathBuf>, tty: Option<&Path>) -> Result<Launch, String> {
    let Kind::Dotnet { exe, target, args } = &p.kind else { return Err(String::new()) };
    let tool = found(tool, "netcoredbg")?;
    let (dll, dir) = dotnet_program(p, exe, target)?;
    let project = p.dir.join(target);
    let project =
        if project.is_file() { project.parent().unwrap_or(&p.dir).into() } else { project };
    let mut vars = dotnet_profile(&project);
    let mut list = vec![json!(exe), json!(dll)];
    list.extend(args.iter().map(|a| json!(a)));
    let mut program = json!(exe);
    match tty {
        // Kabuk girdi ve çıktıyı terminale bağlar, `exec` ile yerini programa bırakır.
        Some(t) => {
            program = json!("/bin/sh");
            let head = [json!("-c"), json!("exec \"$@\" <>\"$0\" >&0 2>&0"), json!(t)];
            list.splice(0..0, head);
        }
        None => {
            list.remove(0);
        }
    }
    let mut adapter = Adapter {
        cmd: vec![tool.into(), "--interpreter=vscode".into()],
        dir: dir.clone(),
        ..Default::default()
    };
    if let Some(l) = unwind_fix(exe) {
        adapter.env.push(("LD_PRELOAD".into(), l.into()));
        vars.insert("LD_PRELOAD".into(), "".into());
    }
    let launch = json!({
        "type": "coreclr", "program": program, "args": list, "cwd": dir, "env": vars,
        "justMyCode": true, "stopAtEntry": false
    });
    Ok(Launch { adapter, name: "netcoredbg", args: launch, attach: false })
}

/// Godot projesini başlatır. `open` açık düzenleyicinin kapısıdır; yoksa penceresiz bir düzenleyici
/// açılır.
pub fn godot(p: &Plan, open: Option<u16>) -> Option<Launch> {
    let Kind::Godot { exe } = &p.kind else { return None };
    let mut adapter = Adapter { dir: p.dir.clone(), port: open, ..Default::default() };
    if open.is_none() {
        let link = crate::godot::Link::own()?;
        adapter.port = Some(link.dap);
        (adapter.cmd, adapter.env) = crate::godot::editor(exe, &p.dir, link);
    }
    let mut args = json!({"project": p.dir, "scene": "main"});
    if cfg!(test) {
        // Testte oyunun penceresi açılmaz.
        args["playArgs"] = json!(["--headless"]);
    }
    Some(Launch { adapter, name: "godot", args, attach: false })
}

/// `initialize` isteğinin argümanları.
pub fn hello(name: &str) -> Value {
    json!({
        "clientID": "yont", "clientName": "yont", "adapterID": name, "pathFormat": "path",
        "linesStartAt1": true, "columnsStartAt1": true, "supportsVariableType": true,
        "supportsRunInTerminalRequest": true, "supportsStartDebuggingRequest": name == "js-debug"
    })
}

/// Uzantısı bu olan dosyalara breakpoint konabilir.
pub fn supports(ext: &str) -> bool {
    matches!(
        ext,
        "py" | "pyw"
            | "rs"
            | "gd"
            | "c"
            | "h"
            | "cc"
            | "cpp"
            | "cxx"
            | "hpp"
            | "hh"
            | "hxx"
            | "ino"
            | "go"
            | "rb"
            | "php"
            | "zig"
            | "asm"
            | "nasm"
            | "fasm"
            | "s"
            | "js"
            | "mjs"
            | "cjs"
            | "jsx"
            | "ts"
            | "mts"
            | "cts"
            | "tsx"
            | "cs"
            | "fs"
            | "java"
    )
}

/// Arayüzde hata açıklaması olarak gösterilecek, dilin adını taşıyan metin.
pub fn failed(name: &str, why: &str) -> String {
    if why.is_empty() {
        f!("{name} başlatılamadı", "Could not start {name}"; name)
    } else {
        f!("{name}: {why}", "{name}: {why}"; name, why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Komutlar dile göre doğru tarife çevrilir, uygun olmayanlar atlanır.
    #[test]
    fn plans() {
        let (d, exe) = (Path::new("/p"), Path::new("/b/x"));
        let file = Path::new("/p/iki söz/a.py");
        let at = |c: &str, t: &str| plan(c, t, Some(exe), d, Some(file)).map(|p| p.kind);
        let py = |module: Option<&str>, file: Option<&str>, args: &[&str]| {
            Some(Kind::Python {
                exe: exe.into(),
                module: module.map(Into::into),
                file: file.map(Into::into),
                args: args.iter().map(|s| s.to_string()).collect(),
            })
        };
        assert_eq!(at("{program} {file}", "python"), py(None, Some("/p/iki söz/a.py"), &[]));
        assert_eq!(
            at("{program} -u main.py 'a b' c", "python"),
            py(None, Some("/p/main.py"), &["a b", "c"])
        );
        assert_eq!(at("{program} -m paket -v", "python"), py(Some("paket"), None, &["-v"]));
        let django = py(None, Some("/p/manage.py"), &["runserver", "--noreload"]);
        assert_eq!(at("{program} manage.py runserver", "python"), django);
        let Some(Kind::Native { build, find, args }) = at("{program} run --bin a -- x", "cargo")
        else {
            panic!()
        };
        assert_eq!((build.as_str(), args), ("/b/x build --bin a", vec!["x".to_string()]));
        assert_eq!(find, Find::Cargo(exe.into(), vec!["--bin".into(), "a".into()]));
        let cm = "{program} -B build && {program} --build build && ./build/ana";
        let Some(Kind::Native { find: Find::Name(to, n), build, .. }) = at(cm, "cmake") else {
            panic!()
        };
        assert!(n == "ana" && !to.starts_with(d) && build.contains("-DCMAKE_BUILD_TYPE=Debug"));
        assert_eq!(
            at("{program} --path {project}", "godot"),
            Some(Kind::Godot { exe: exe.into() })
        );
        let js = |before: &[&str], file: Option<&str>| {
            let before = before.iter().map(|s| s.to_string()).collect();
            let file = file.map(Into::into);
            Some(Kind::Js { exe: exe.into(), before, file, args: Vec::new() })
        };
        let tsx = "{program} --import tsx {file}";
        assert_eq!(at(tsx, "node"), js(&["--import", "tsx"], Some("/p/iki söz/a.py")));
        assert_eq!(at("{program} run dev", "pnpm"), js(&["run", "dev"], None));
        let net = |target: &str, args: &[&str]| {
            let args = args.iter().map(|s| s.to_string()).collect();
            Some(Kind::Dotnet { exe: exe.into(), target: target.into(), args })
        };
        assert_eq!(at("{program} run --project A.csproj -- x", "dotnet"), net("A.csproj", &["x"]));
        assert_eq!(at("{program} run {file}", "dotnet"), net("/p/iki söz/a.py", &[]));
        let target = "iki söz/A.csproj";
        assert_eq!(dotnet_build(exe, target), format!("/b/x build {}", quote(target)));
        let make = |f: &str| plan("{program}", "make", Some(exe), d, Some(Path::new(f)));
        assert!(make("/p/a.c").is_some() && make("/p/a.s").is_some() && make("/p/a.py").is_none());
        for (c, t) in [
            ("{program} test", "dotnet"),
            ("{program} run dev", "bun"),
            ("{program}", "node"),
            ("{program} -e --path {project}", "godot"),
            ("{program} test", "cargo"),
            ("make run", ""),
        ] {
            assert_eq!(at(c, t), None, "{c}");
        }
        assert_eq!(plan("{program} {file}", "python", Some(exe), d, None), None);
    }

    /// Başlatma profilinin ortamı `dotnet run` ile aynı okunur.
    #[test]
    fn launch_profile() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir(t.path().join("Properties")).unwrap();
        let text = "\u{feff}{\"profiles\": {\"IIS\": {\"commandName\": \"IISExpress\"}, \"http\": {\"commandName\": \"Project\", \"applicationUrl\": \"http://localhost:5001\", \"environmentVariables\": {\"ASPNETCORE_ENVIRONMENT\": \"Development\"}}}}";
        std::fs::write(t.path().join("Properties/launchSettings.json"), text).unwrap();
        let v = dotnet_profile(t.path());
        assert_eq!(v["ASPNETCORE_ENVIRONMENT"], "Development");
        assert_eq!(v["ASPNETCORE_URLS"], "http://localhost:5001");
        assert!(dotnet_profile(Path::new("/yok")).is_empty());
    }

    /// gdb sürümü değişik dağıtımların yazdığı satırdan okunur.
    #[test]
    fn gdb_versions() {
        for (t, v) in [
            ("GNU gdb (GDB) 18.1\nCopyright", Some(18)),
            ("GNU gdb (Ubuntu 15.0.50.20240403-0ubuntu1) 15.0.50.20240403-git", Some(15)),
            ("GNU gdb (GDB) Fedora Linux 13.2-3.fc38", Some(13)),
            ("", None),
        ] {
            assert_eq!(gdb_version(t), v, "{t}");
        }
    }
}
