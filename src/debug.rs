//! Hangi komutun hangi hata ayıklayıcıyla, nasıl başlatılacağı. Arayüzü bilmez.

use crate::dap::Adapter;
use crate::python;
use crate::run::{Env, quote};
use crate::{config, f, s};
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
        "godot" if !rest.iter().any(|a| a == "-e") => own(Kind::Godot { exe }),
        _ => None,
    }
}

/// Komutun çıktısı; başarısızsa `None`.
fn output(cmd: &mut Command) -> Option<String> {
    let o = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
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
    let mut tries: Vec<Command> = Vec::new();
    if let Some(uv) = env.which("uv") {
        let mut c = Command::new(uv);
        c.args(["pip", "install", "--python"])
            .arg(exe)
            .arg("--target")
            .arg(&tmp)
            .arg("debugpy>=1.8,<2");
        tries.push(c);
    }
    // Ortamda pip olmayabilir; o zaman sistemdeki pip aynı sürüm için indirir.
    for py in [Some(exe.to_path_buf()), env.which("python3"), env.which("python")] {
        let Some(py) = py else { continue };
        let mut c = Command::new(py);
        c.args(["-m", "pip", "install", "--no-input", "--only-binary=:all:", "--python-version"]);
        c.arg(&minor).arg("--target").arg(&tmp).arg("debugpy>=1.8,<2");
        tries.push(c);
    }
    let mut last = s!("pip ya da uv bulunamadı", "neither pip nor uv was found").to_string();
    for mut c in tries {
        let _ = std::fs::remove_dir_all(&tmp);
        match c.stdin(Stdio::null()).output() {
            Ok(o) if o.status.success() && tmp.join("debugpy/adapter").is_dir() => {
                let _ = std::fs::remove_dir_all(&to);
                return std::fs::rename(&tmp, &to).map_err(|e| crate::document::io_text(&e));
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
    Err(last)
}

/// Başlatılacak bağdaştırıcı ve `launch` isteğinin argümanları.
pub struct Launch {
    /// Bağlantı.
    pub adapter: Adapter,
    /// `initialize` için bağdaştırıcının adı.
    pub name: &'static str,
    /// `launch` argümanları.
    pub args: Value,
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
    })
}

/// `gdb --version` satırındaki ana sürüm.
fn gdb_version(text: &str) -> Option<u32> {
    let l = text.lines().next()?;
    l.split_whitespace().rev().find_map(|w| w.split_once('.')?.0.parse().ok())
}

/// Derlenmiş programı başlatır. `tty` programın yazacağı terminaldir.
pub fn native(p: &Plan, program: &Path, tty: Option<&Path>, env: &Env) -> Result<Launch, String> {
    let Kind::Native { find, args, .. } = &p.kind else { return Err(String::new()) };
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
        let adapter = Adapter { cmd, dir: p.dir.clone(), env: vars, port: None };
        return Ok(Launch { adapter, name: "gdb", args: launch });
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
    Ok(Launch { adapter, name: "lldb-dap", args })
}

/// Godot düzenleyicisinin varsayılan hata ayıklama kapısı.
pub const GODOT_PORT: u16 = 6006;

/// Godot projesini başlatır. `own` ise penceresiz bir düzenleyici açar, değilse açık olana bağlanır.
pub fn godot(p: &Plan, own: bool) -> Option<Launch> {
    let Kind::Godot { exe } = &p.kind else { return None };
    let mut adapter = Adapter { dir: p.dir.clone(), port: Some(GODOT_PORT), ..Default::default() };
    if own {
        let free = || {
            let l = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
            l.local_addr().ok().map(|a| a.port())
        };
        let (dap, lsp) = (free()?, free()?);
        adapter.port = Some(dap);
        adapter.cmd = vec![
            exe.into(),
            "--headless".into(),
            "-e".into(),
            "--path".into(),
            p.dir.clone().into(),
        ];
        for (k, v) in [("--dap-port", dap), ("--lsp-port", lsp)] {
            adapter.cmd.extend([k.into(), v.to_string().into()]);
        }
    }
    let mut args = json!({"project": p.dir, "scene": "main"});
    if cfg!(test) {
        // Testte pencere açılmaz ve kullanıcının Godot ayarlarına dokunulmaz.
        args["playArgs"] = json!(["--headless"]);
        let own = config::cache_dir().join("godot");
        for k in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
            adapter.env.push((k.into(), own.join(k).into()));
        }
    }
    Some(Launch { adapter, name: "godot", args })
}

/// `initialize` isteğinin argümanları.
pub fn hello(name: &str) -> Value {
    json!({
        "clientID": "yont", "clientName": "yont", "adapterID": name, "pathFormat": "path",
        "linesStartAt1": true, "columnsStartAt1": true, "supportsVariableType": true,
        "supportsRunInTerminalRequest": true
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
        for (c, t) in [
            ("{program} -e --path {project}", "godot"),
            ("{program} test", "cargo"),
            ("make run", ""),
        ] {
            assert_eq!(at(c, t), None, "{c}");
        }
        assert_eq!(plan("{program} {file}", "python", Some(exe), d, None), None);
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
