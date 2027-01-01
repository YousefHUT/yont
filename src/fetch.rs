//! Hata ayıklayıcıların resmî sayfalarından indirilmesi. Yalnızca kullanıcı onaylayınca çağrılır.
//!
//! Sürüm ve SHA-256 özeti burada sabittir; özeti tutmayan dosya açılmadan silinir.

use crate::run::Env;
use crate::{config, f, s};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// İndirilebilen bir araç.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Package {
    /// Arayüzde görünen ad ve yapımcısı.
    pub title: &'static str,
    /// Önbellekteki klasörünün adı: araç ve sürüm.
    folder: &'static str,
    /// İndirme adresi.
    url: &'static str,
    /// Dosyanın SHA-256 özeti.
    sha256: &'static str,
    /// Dosyanın bayt olarak boyutu.
    pub size: u64,
    /// Açılınca kullanılacak dosya.
    main: &'static str,
    /// İnen dosyanın nasıl kurulduğu.
    how: How,
    /// Aynı klasöre kurulan, onsuz çalışmayan paketler.
    with: &'static [Package],
}

/// İnen dosyanın nasıl kurulduğu.
#[derive(Debug, Clone, Copy, PartialEq)]
enum How {
    /// `tar` ile açılır.
    Tar,
    /// Zip; Linux'un `tar`'ı açamadığı için PHP ile açılır.
    PhpZip,
    /// Olduğu gibi kullanılır.
    File,
    /// Ruby paketi; kurulurken C kodunu derler.
    Gem,
}

/// JavaScript ve TypeScript hata ayıklayıcısı; her sistemde aynı dosyadır.
pub const JS_DEBUG: Package = Package {
    title: "js-debug (Microsoft)",
    folder: "js-debug-1.151.0",
    url: "https://github.com/microsoft/vscode-js-debug/releases/download/v1.151.0/js-debug-dap-v1.151.0.tar.gz",
    sha256: "e106f4b93e28240a6d02587709c9b243b866f0fa4a2db3fc44d6e7f69bef27d4",
    size: 1_265_567,
    main: "js-debug/src/dapDebugServer.js",
    how: How::Tar,
    with: &[],
};

/// Bu sistemin .NET hata ayıklayıcısı; hazır dosyası olmayan sistemde `None`.
pub fn netcoredbg() -> Option<Package> {
    let (url, sha256, size, main) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-amd64.tar.gz",
            "080eb3b2d2152465f599d3b33d1ee6e747794e11cc0a3773ec689f5e5f2c5afa",
            3_510_717,
            "netcoredbg/netcoredbg",
        ),
        ("linux", "aarch64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-arm64.tar.gz",
            "065ff49badec8a695dbea2de6ab6a330c774a191e426a217ab8cc05250627ccb",
            3_424_271,
            "netcoredbg/netcoredbg",
        ),
        ("macos", "aarch64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-osx-arm64.zip",
            "f4fa33b3ff874910cc184b4bb3b9c56d0abdf5c6521cee0b144d7c6e4a6e59ea",
            3_389_504,
            "netcoredbg/netcoredbg",
        ),
        ("windows", "x86_64") => (
            "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-win64.zip",
            "3c410a45fa502415203a94fcb88654af65bf8e3dac158a5527a722e7a6b9274a",
            3_524_161,
            "netcoredbg/netcoredbg.exe",
        ),
        _ => return None,
    };
    let title = "netcoredbg (Samsung)";
    Some(Package {
        title,
        folder: "netcoredbg-3.2.0-1092",
        url,
        sha256,
        size,
        main,
        how: How::Tar,
        with: &[],
    })
}

/// PHP hata ayıklama bağdaştırıcısı; Xdebug ile konuşur.
pub const PHP_DEBUG: Package = Package {
    title: "php-debug (Xdebug)",
    folder: "php-debug-1.40.2",
    url: "https://github.com/xdebug/vscode-php-debug/releases/download/v1.40.2/php-debug-1.40.2.vsix",
    sha256: "17631993fe800083a2fc89a6782c8bf58a79603ad201ddff60d9b59ba2345d5f",
    size: 1_797_181,
    main: "extension/out/phpDebug.js",
    how: How::PhpZip,
    with: &[],
};

/// PHP dil sunucusu.
pub const PHPACTOR: Package = Package {
    title: "Phpactor",
    folder: "phpactor-2026.11.22.0",
    url: "https://github.com/phpactor/phpactor/releases/download/2026.11.22.0/phpactor.phar",
    sha256: "1ae84e18348754a94ad28b14d3ec341aded0d2c082be61e155bc33fc42690659",
    size: 4_816_289,
    main: "phpactor.phar",
    how: How::File,
    with: &[],
};

/// Ruby'nin kendi hata ayıklayıcısı.
pub const RUBY_DEBUG: Package = Package {
    title: "debug (Ruby)",
    folder: "ruby-debug-1.13.3",
    url: "https://rubygems.org/downloads/debug-1.13.3.gem",
    sha256: "21dacdbe35bcfca030f47f3c6c1888f20524e5afbf4195911f295e6e4eb218dd",
    size: 122_880,
    main: "gems/debug-1.13.3/exe/rdbg",
    how: How::Gem,
    with: &[],
};

/// Ruby dil sunucusu ve sistemin Ruby'sinde olmayan üç bağımlılığı.
pub const RUBY_LSP: Package = Package {
    title: "Ruby LSP (Shopify)",
    folder: "ruby-lsp-0.26.11",
    url: "https://rubygems.org/downloads/ruby-lsp-0.26.11.gem",
    sha256: "4cc8f1587237ff8c9031680b5491df901a82559eeaa1ae96863ffe700b32583d",
    size: 151_552,
    main: "gems/ruby-lsp-0.26.11/exe/ruby-lsp",
    how: How::Gem,
    with: &[
        Package {
            title: "prism",
            folder: "",
            url: "https://rubygems.org/downloads/prism-1.9.0.gem",
            sha256: "7b530c6a9f92c24300014919c9dcbc055bf4cdf51ec30aed099b06cd6674ef85",
            size: 650_240,
            main: "gems/prism-1.9.0/lib/prism.rb",
            how: How::Gem,
            with: &[],
        },
        Package {
            title: "rbs",
            folder: "",
            url: "https://rubygems.org/downloads/rbs-4.4.1.gem",
            sha256: "8a2a1d5c601d2e20561d3a9925a9eb8cdca6480fde5b6ed022e4c325cf3c539a",
            size: 1_416_704,
            main: "gems/rbs-4.4.1/lib/rbs.rb",
            how: How::Gem,
            with: &[],
        },
        Package {
            title: "language_server-protocol",
            folder: "",
            url: "https://rubygems.org/downloads/language_server-protocol-3.17.0.6.gem",
            sha256: "5ef2c0c138f8267e1bc631d3328347d354f96724b0af22f2c79516120443b7f0",
            size: 121_856,
            main: "gems/language_server-protocol-3.17.0.6/lib/language_server-protocol.rb",
            how: How::Gem,
            with: &[],
        },
    ],
};

/// Java dil sunucusu ve onun içinde çalışan hata ayıklayıcı.
pub const JDTLS: Package = Package {
    title: "Eclipse JDT LS",
    folder: "jdtls-1.64.0",
    url: "https://download.eclipse.org/jdtls/milestones/1.64.0/jdt-language-server-1.64.0-202612071418.tar.gz",
    sha256: "3621cbc4649c676873676bfde8bcf07bf3ed08da19e04bd98ab8aff5debdf6fd",
    size: 50_600_952,
    main: "plugins/org.eclipse.equinox.launcher_1.8.0.v20260804-1928.jar",
    how: How::Tar,
    with: &[Package {
        title: "java-debug (Microsoft)",
        folder: "",
        url: "https://repo1.maven.org/maven2/com/microsoft/java/com.microsoft.java.debug.plugin/0.53.1/com.microsoft.java.debug.plugin-0.53.1.jar",
        sha256: "4f4778d452a6a0665536f43ce4e32403a24be6593336b80dc85a322912859e24",
        size: 2_960_556,
        main: "java-debug.jar",
        how: How::File,
        with: &[],
    }],
};

/// Bu sistemin Zig dil sunucusu; hazır dosyası olmayan sistemde `None`.
pub fn zls() -> Option<Package> {
    let (url, sha256, size) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => (
            "https://github.com/zigtools/zls/releases/download/0.17.1/zls-x86_64-linux.tar.xz",
            "ea33f60cf1dc01bffd8c3894ebbef1979268b4e3377851fa1beb5366d369c183",
            4_079_264,
        ),
        // Hiçbir kitaplık istemediği için Termux'ta da aynı dosya çalışır.
        ("linux" | "android", "aarch64") => (
            "https://github.com/zigtools/zls/releases/download/0.17.1/zls-aarch64-linux.tar.xz",
            "b3db1b59665c43843dd903c8212c325e140892cb61c474b36745e41129ed5ccc",
            3_825_212,
        ),
        ("macos", "aarch64") => (
            "https://github.com/zigtools/zls/releases/download/0.17.1/zls-aarch64-macos.tar.xz",
            "0ffc17bb6192f510f44d0b3a9422928fce3845cf9160f9a4030bf1ddcc8fb459",
            1_046_620,
        ),
        ("macos", "x86_64") => (
            "https://github.com/zigtools/zls/releases/download/0.17.1/zls-x86_64-macos.tar.xz",
            "66e6112111b96595c99798560afae25850eaaa0a8537535446c568e6303940ff",
            1_217_756,
        ),
        ("windows", "x86_64") => (
            "https://github.com/zigtools/zls/releases/download/0.17.1/zls-x86_64-windows.zip",
            "4944ca5a49d77f9728ed3e30eb052e91e102daab4f70c8a2399e12fabe86533f",
            4_884_740,
        ),
        _ => return None,
    };
    let main = if cfg!(windows) { "zls.exe" } else { "zls" };
    let (title, folder) = ("zls", "zls-0.17.1");
    Some(Package { title, folder, url, sha256, size, main, how: How::Tar, with: &[] })
}

/// Dosyanın SHA-256 özeti, onaltılık.
fn digest(p: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(p)?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

impl Package {
    /// Aracın önbellekteki klasörü.
    pub fn dir(&self) -> PathBuf {
        config::cache_dir().join("tools").join(self.folder)
    }

    /// Açılınca kullanılacak dosyanın klasördeki yeri.
    pub fn main(&self) -> &'static str {
        self.main
    }

    /// İndirildiği yerin kullanıcıya yazılan adı.
    pub fn site(&self) -> &'static str {
        match self.url.split('/').nth(2) {
            Some("rubygems.org") => "rubygems.org",
            Some("download.eclipse.org") => "eclipse.org",
            _ => "GitHub",
        }
    }

    /// Yanındakilerle birlikte indirilecek bayt.
    pub fn total(&self) -> u64 {
        self.size + self.with.iter().map(|p| p.size).sum::<u64>()
    }

    /// Kurulurken paketin C kodunu derler; kullanıcıya önceden yazılır.
    pub fn compiles(&self) -> bool {
        self.how == How::Gem
    }

    /// İndirilmişse kullanılacak dosyası.
    pub fn installed(&self) -> Option<PathBuf> {
        Some(self.dir().join(self.main)).filter(|p| p.is_file())
    }

    /// `dir` klasörüne indirir, özetini denetler ve açar.
    pub fn install(&self, dir: &Path, env: &Env) -> Result<(), String> {
        let io = |e: std::io::Error| crate::document::io_text(&e);
        // Yarım kalan kurulum kullanılmasın diye başka klasörde hazırlanır, bitince yerine taşınır.
        let tmp = dir.with_extension(format!("part{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(io)?;
        let mut all = self.with.iter().chain([self]);
        let r = all.try_for_each(|p| p.unpack(&tmp, env)).and_then(|()| {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::rename(&tmp, dir).map_err(io)
        });
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Dosyayı `to` klasörüne indirip açar.
    fn unpack(&self, to: &Path, env: &Env) -> Result<(), String> {
        let file = to.join("download");
        // Testte önceden indirilmiş dosya kullanılabilir; özeti yine denetlenir.
        let near = std::env::var_os("YONT_TEST_FILES").filter(|_| cfg!(test));
        let near = near.map(|d| Path::new(&d).join(self.url.rsplit('/').next().unwrap_or("")));
        match near.filter(|p| p.is_file()) {
            Some(p) => {
                std::fs::copy(p, &file).map_err(|e| crate::document::io_text(&e))?;
            }
            None => download(self.url, &file, env)?,
        }
        let sum = digest(&file).map_err(|e| crate::document::io_text(&e))?;
        if sum != self.sha256 {
            return Err(s!(
                "indirilen dosya beklenen dosya değil, silindi",
                "the downloaded file is not the expected one and was deleted"
            )
            .into());
        }
        let need = |name: &str| env.which(name).ok_or_else(|| crate::tools::missing(name));
        match self.how {
            // Windows ve macOS'un `tar` programı zip de açar.
            How::Tar => {
                let mut c = Command::new(env.which("tar").unwrap_or_else(|| "tar".into()));
                run(c.arg("-xf").arg(&file).arg("-C").arg(to), "tar")?;
            }
            How::PhpZip => {
                // PHP dosyanın türünü adından anlar.
                let zip = to.join("download.zip");
                std::fs::rename(&file, &zip).map_err(|e| crate::document::io_text(&e))?;
                let code = "(new PharData($argv[1]))->extractTo($argv[2]);";
                run(Command::new(need("php")?).args(["-r", code]).arg(&zip).arg(to), "php")?;
                let _ = std::fs::remove_file(&zip);
            }
            How::File => {
                std::fs::rename(&file, to.join(self.main))
                    .map_err(|e| crate::document::io_text(&e))?;
            }
            How::Gem => {
                let gem = to.join("download.gem");
                std::fs::rename(&file, &gem).map_err(|e| crate::document::io_text(&e))?;
                let mut c = Command::new(need("gem")?);
                // Bağımlılıkları yalnızca kendi konsolu içindir; ağdan başka paket istenmez.
                c.args(["install", "--local", "--ignore-dependencies", "--no-document"]);
                run(c.arg("--install-dir").arg(to).arg(&gem), "gem")?;
                let _ = std::fs::remove_file(&gem);
            }
        }
        let _ = std::fs::remove_file(&file);
        if to.join(self.main).is_file() { Ok(()) } else { Err("tar".into()) }
    }
}

/// Programı çalıştırır; başarısızsa son hata satırını döndürür.
fn run(c: &mut Command, name: &str) -> Result<(), String> {
    let o = c.stdin(Stdio::null()).output().map_err(|e| {
        let e = crate::document::io_text(&e);
        f!("{name}: {e}", "{name}: {e}"; name, e)
    })?;
    if o.status.success() {
        return Ok(());
    }
    let t = String::from_utf8_lossy(&o.stderr);
    // `gem` asıl nedeni ortada bir yere, sona ise günlük dosyasının yolunu yazar.
    if t.contains("install development tools") {
        let text = s!(
            "C derleyicisi bulunamadı; gcc ya da clang ile make kurulmalı",
            "no C compiler was found; install gcc or clang, and make"
        );
        return Err(crate::tools::hint(text, "cc"));
    }
    let l = t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(name);
    Err(l.trim().chars().take(200).collect())
}

/// Adresi dosyaya indirir: `curl`, yoksa `wget`.
fn download(url: &str, to: &Path, env: &Env) -> Result<(), String> {
    if let Some(p) = env.which("curl") {
        let mut c = Command::new(p);
        c.args(["-fsSL", "--proto", "=https", "--retry", "2", "--connect-timeout", "20"]);
        return run(c.arg("-o").arg(to).arg(url), "curl");
    }
    let Some(p) = env.which("wget") else {
        let text = s!("curl ya da wget bulunamadı", "neither curl nor wget was found");
        return Err(crate::tools::hint(text, "curl"));
    };
    run(Command::new(p).args(["-q", "--https-only", "-O"]).arg(to).arg(url), "wget")
}

/// Bu sürümün yayınındaki paketi indirir, özetini yayının listesiyle karşılaştırır ve içindeki programı verir.
pub fn release(name: &str, dir: &Path) -> Result<PathBuf, String> {
    let env = Env::system();
    let base = format!(
        "{}/releases/download/v{}",
        env!("CARGO_PKG_REPOSITORY"),
        env!("CARGO_PKG_VERSION")
    );
    let (tar, sums) = (dir.join(name), dir.join("SHA256SUMS.txt"));
    download(&format!("{base}/SHA256SUMS.txt"), &sums, &env)?;
    download(&format!("{base}/{name}"), &tar, &env)?;
    unpack_release(name, dir)
}

/// İndirilen paketi denetleyip açar.
fn unpack_release(name: &str, dir: &Path) -> Result<PathBuf, String> {
    let io = |e: std::io::Error| crate::document::io_text(&e);
    let tar = dir.join(name);
    let list = std::fs::read_to_string(dir.join("SHA256SUMS.txt")).map_err(io)?;
    let want = list.lines().filter_map(|l| l.split_once("  ")).find(|l| l.1 == name).map(|l| l.0);
    if want != Some(digest(&tar).map_err(io)?.as_str()) {
        return Err(s!(
            "indirilen dosyanın özeti yayındakiyle aynı değil",
            "the downloaded file does not match the release hash"
        )
        .into());
    }
    run(Command::new("tar").arg("-xzf").arg(&tar).arg("-C").arg(dir), "tar")?;
    let p = dir.join("yont");
    p.is_file().then_some(p).ok_or_else(|| s!("pakette yont yok", "the package has no yont").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yayın paketi ancak özeti tutarsa açılır.
    #[cfg(unix)]
    #[test]
    fn release_package() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("yont"), "program").unwrap();
        let tar = t.path().join("a.tar.gz");
        let mut c = Command::new("tar");
        c.arg("-czf").arg(&tar).arg("-C").arg(t.path()).arg("./yont");
        assert!(c.status().unwrap().success());
        std::fs::remove_file(t.path().join("yont")).unwrap();
        let sums = t.path().join("SHA256SUMS.txt");
        std::fs::write(&sums, format!("{}  b.tar.gz\n", digest(&tar).unwrap())).unwrap();
        assert!(unpack_release("a.tar.gz", t.path()).is_err());
        std::fs::write(&sums, format!("{}  a.tar.gz\n", "0".repeat(64))).unwrap();
        assert!(unpack_release("a.tar.gz", t.path()).is_err() && !t.path().join("yont").exists());
        std::fs::write(&sums, format!("{}  a.tar.gz\n", digest(&tar).unwrap())).unwrap();
        let p = unpack_release("a.tar.gz", t.path()).unwrap();
        assert_eq!(std::fs::read_to_string(p).unwrap(), "program");
    }

    /// Özet doğru hesaplanır; adresler ve boyutlar tutarlıdır.
    #[test]
    fn packages() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("a"), "abc").unwrap();
        assert_eq!(
            digest(&t.path().join("a")).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        for p in [
            Some(JS_DEBUG),
            Some(PHP_DEBUG),
            Some(PHPACTOR),
            Some(RUBY_DEBUG),
            Some(RUBY_LSP),
            Some(JDTLS),
            netcoredbg(),
            zls(),
        ]
        .into_iter()
        .flatten()
        {
            assert!(
                ["https://github.com/", "https://rubygems.org/", "https://download.eclipse.org/"]
                    .iter()
                    .any(|s| p.url.starts_with(s))
                    && p.sha256.len() == 64
            );
            assert!(p.installed().is_none_or(|x| x.starts_with(p.dir())));
        }
    }

    /// Beklenmeyen dosya açılmaz ve önbellekte kalmaz.
    #[cfg(unix)]
    #[test]
    fn rejects_wrong_file() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let curl = t.path().join("curl");
        // Son iki argüman: hedef dosya ve adres.
        std::fs::write(
            &curl,
            "#!/bin/sh\nwhile [ $# -gt 2 ]; do shift; done\necho kotu > \"$1\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        let env = Env { path: vec![t.path().into()], ..Default::default() };
        let p = Package { folder: "deneme-kotu", ..JS_DEBUG };
        assert!(p.install(&p.dir(), &env).unwrap_err().contains("beklenen"));
        assert!(!p.dir().exists() && p.installed().is_none());
    }

    /// Derleyici yokken Ruby'nin uzun çıktısından neden seçilir.
    #[cfg(unix)]
    #[test]
    fn explains_missing_compiler() {
        let text = "echo 'You have to install development tools first.' >&2; \
                    echo 'Results logged to /a/gem_make.out' >&2; exit 1";
        let e = run(Command::new("sh").args(["-c", text]), "gem").unwrap_err();
        assert!(e.contains("derleyicisi"), "{e}");
        assert_eq!(
            run(Command::new("sh").args(["-c", "echo son >&2; exit 1"]), "x"),
            Err("son".into())
        );
    }
}
