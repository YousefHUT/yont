//! Eksik araçlar: bu bilgisayarın paket yöneticisine göre kurma komutu. Yont komutu çalıştırmaz, gösterir.

use crate::run::Env;
use crate::{f, s};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Paket yöneticisi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Manager {
    /// Arch ve türevleri.
    Pacman,
    /// Debian, Ubuntu ve türevleri.
    Apt,
    /// Fedora ve türevleri.
    Dnf,
    /// openSUSE.
    Zypper,
    /// Alpine.
    Apk,
    /// macOS; Linux'ta da kurulabilir.
    Brew,
    /// Windows.
    Winget,
    /// Termux.
    Pkg,
}

impl Manager {
    /// Linux'takiler, programın adı ve kurma komutunun başıyla.
    const LINUX: &[(Self, &str, &str)] = &[
        (Self::Pacman, "pacman", "sudo pacman -S"),
        (Self::Apt, "apt", "sudo apt install"),
        (Self::Dnf, "dnf", "sudo dnf install"),
        (Self::Zypper, "zypper", "sudo zypper install"),
        (Self::Apk, "apk", "doas apk add"),
        (Self::Brew, "brew", "brew install"),
    ];

    /// Bu bilgisayarın paket yöneticisi; tanınmıyorsa `None`.
    fn here() -> Option<Self> {
        /// Bir kez aranır.
        static NOW: OnceLock<Option<Manager>> = OnceLock::new();
        *NOW.get_or_init(|| {
            if cfg!(target_os = "android") {
                return Some(Self::Pkg);
            }
            if cfg!(windows) {
                return Some(Self::Winget);
            }
            if cfg!(target_os = "macos") {
                return Some(Self::Brew);
            }
            let env = Env::system();
            Self::LINUX.iter().find(|m| env.which(m.1).is_some()).map(|m| m.0)
        })
    }

    /// Paketi kuran komut.
    fn command(self, package: &str) -> String {
        let start = match self {
            Self::Winget => "winget install -e --id",
            Self::Pkg => "pkg install",
            _ => Self::LINUX.iter().find(|m| m.0 == self).map_or("", |m| m.2),
        };
        format!("{start} {package}")
    }
}

/// Bir aracın paket adları. Alanların anlamı `tools.toml` başında yazar.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Tool {
    /// Linux, Homebrew ve Termux'taki ortak ad.
    all: String,
    /// Arch'taki adı.
    pacman: Option<String>,
    /// Debian'daki adı.
    apt: Option<String>,
    /// Fedora'daki adı.
    dnf: Option<String>,
    /// openSUSE'deki adı.
    zypper: Option<String>,
    /// Alpine'daki adı.
    apk: Option<String>,
    /// Homebrew'daki adı.
    brew: Option<String>,
    /// winget'teki kimliği.
    winget: String,
    /// Termux'taki adı.
    pkg: Option<String>,
    /// Her sistemde aynı olan kurma komutu.
    command: String,
}

impl Tool {
    /// Yöneticideki paket adı; paket yoksa boş.
    fn package(&self, m: Manager) -> &str {
        let own = match m {
            Manager::Pacman => &self.pacman,
            Manager::Apt => &self.apt,
            Manager::Dnf => &self.dnf,
            Manager::Zypper => &self.zypper,
            Manager::Apk => &self.apk,
            Manager::Brew => &self.brew,
            Manager::Pkg => &self.pkg,
            Manager::Winget => return &self.winget,
        };
        own.as_deref().unwrap_or(&self.all)
    }
}

/// Bütün araçlar.
fn table() -> &'static BTreeMap<String, Tool> {
    /// Çözülmüş tablo.
    static T: OnceLock<BTreeMap<String, Tool>> = OnceLock::new();
    T.get_or_init(|| toml::from_str(include_str!("tools.toml")).expect("tools.toml"))
}

/// Aynı aracın başka adları.
fn known(name: &str) -> &str {
    match name {
        "python" | "py" => "python3",
        "javac" => "java",
        "clang++" => "clang",
        "g++" => "c++",
        "bundle" => "bundler",
        "rdbg" => "ruby",
        "pio" => "platformio",
        "npx" => "npm",
        _ => name,
    }
}

/// Aracı `m` ile kuran komut.
fn command(m: Option<Manager>, name: &str) -> Option<String> {
    let name = known(name);
    if let Some(arch) = name.strip_prefix("qemu-").filter(|a| !a.starts_with("system-")) {
        return emulator(m?, arch);
    }
    let t = table().get(name)?;
    let package = m.map_or("", |m| t.package(m));
    if let Some(m) = m.filter(|_| !package.is_empty()) {
        return Some(m.command(package));
    }
    Some(t.command.clone()).filter(|c| !c.is_empty())
}

/// Başka işlemcinin Linux programlarını çalıştıran öykünücüyü kuran komut.
fn emulator(m: Manager, arch: &str) -> Option<String> {
    /// Termux'un paketlediği işlemciler ve oradaki adları.
    const TERMUX: &[(&str, &str)] = &[
        ("x86_64", "x86-64"),
        ("i386", "i386"),
        ("arm", "arm"),
        ("aarch64", "aarch64"),
        ("riscv32", "riscv32"),
        ("riscv64", "riscv64"),
        ("ppc", "ppc"),
    ];
    let arch = match m {
        Manager::Pkg => TERMUX.iter().find(|a| a.0 == arch)?.1,
        _ => arch,
    };
    let package = table().get("qemu-user")?.package(m).replace("{arch}", arch);
    (!package.is_empty()).then(|| m.command(&package))
}

/// Aracı bu bilgisayarda kuran komut; bilinmiyorsa `None`.
pub fn install(name: &str) -> Option<String> {
    command(Manager::here(), name)
}

/// İletinin sonuna kurma komutunu ekler.
pub fn hint(text: impl Into<String>, name: &str) -> String {
    add(text.into(), install(name))
}

/// Komut biliniyorsa iletiye ekler.
fn add(text: String, cmd: Option<String>) -> String {
    match cmd {
        Some(cmd) => format!("{text} · {}", f!("Kurmak için: {cmd}", "To install it: {cmd}"; cmd)),
        None => text,
    }
}

/// Eksik aracın iletisi. `label` görünen addır, `name` tablodaki ad.
pub fn missing_as(label: &str, name: &str) -> String {
    hint(f!("{label} kurulu değil", "{label} is not installed"; label), name)
}

/// Eksik aracın iletisi.
pub fn missing(name: &str) -> String {
    missing_as(name, name)
}

/// Belirli bir Java sürümünü kuran komut; yöneticide o sürüm yoksa `None`.
fn jdk_with(m: Manager, version: u32) -> Option<String> {
    let (all, package): (&[u32], String) = match m {
        Manager::Pacman => (&[8, 11, 17, 21, 25], format!("jdk{version}-openjdk")),
        Manager::Apt => (&[21, 25], format!("openjdk-{version}-jdk")),
        Manager::Dnf => (&[25], format!("java-{version}-openjdk-devel")),
        Manager::Zypper => (&[11, 17, 21, 25], format!("java-{version}-openjdk-devel")),
        Manager::Apk => (&[8, 11, 17, 21, 25], format!("openjdk{version}")),
        Manager::Brew => (&[17, 21, 25], format!("openjdk@{version}")),
        Manager::Winget => (&[17, 21, 25], format!("EclipseAdoptium.Temurin.{version}.JDK")),
        Manager::Pkg => (&[17, 21, 25], format!("openjdk-{version}")),
    };
    all.contains(&version).then(|| m.command(&package))
}

/// İletinin sonuna o Java sürümünü kuran komutu ekler.
pub fn hint_jdk(text: impl Into<String>, version: u32) -> String {
    add(text.into(), Manager::here().and_then(|m| jdk_with(m, version)))
}

/// Kurduktan sonra gerekebilecek adım: Windows yeni PATH'i açık programlara bildirmez.
pub fn after() -> &'static str {
    if cfg!(windows) {
        s!("Kurduktan sonra yont'u yeniden başlat.", "Restart Yont after installing it.")
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Her sistem.
    const EVERY: [Manager; 8] = [
        Manager::Pacman,
        Manager::Apt,
        Manager::Dnf,
        Manager::Zypper,
        Manager::Apk,
        Manager::Brew,
        Manager::Winget,
        Manager::Pkg,
    ];

    /// Komut sisteme göre değişir; paketi olmayan yerde genel komut gösterilir.
    #[test]
    fn commands() {
        let at = |m, n: &str| command(Some(m), n).unwrap_or_default();
        assert_eq!(at(Manager::Pacman, "nasm"), "sudo pacman -S nasm");
        assert_eq!(at(Manager::Apt, "c++"), "sudo apt install g++");
        assert_eq!(at(Manager::Winget, "node"), "winget install -e --id OpenJS.NodeJS");
        assert_eq!(at(Manager::Pkg, "cc"), "pkg install clang");
        assert_eq!(at(Manager::Brew, "ld.lld"), "brew install lld");
        assert_eq!(at(Manager::Apt, "pnpm"), "npm install -g pnpm");
        assert_eq!(at(Manager::Apt, "python"), at(Manager::Apt, "python3"));
        assert_eq!(at(Manager::Pkg, "qemu-x86_64"), "pkg install qemu-user-x86-64");
        assert_eq!(at(Manager::Apk, "qemu-arm"), "doas apk add qemu-arm");
        assert_eq!(at(Manager::Pacman, "qemu-mips"), "sudo pacman -S qemu-user");
        // Olmayan paket uydurulmaz.
        assert_eq!(command(Some(Manager::Pkg), "qemu-mips"), None);
        assert_eq!(command(Some(Manager::Pkg), "fasm"), None);
        assert_eq!(command(Some(Manager::Brew), "qemu-x86_64"), None);
        assert_eq!(command(Some(Manager::Apt), "yokboyle"), None);
        assert_eq!(command(None, "nasm"), None);
        assert_eq!(command(None, "csharp-ls").as_deref(), Some("dotnet tool install -g csharp-ls"));
        assert_eq!(jdk_with(Manager::Pkg, 21).as_deref(), Some("pkg install openjdk-21"));
        assert_eq!(jdk_with(Manager::Apt, 17), None);
    }

    /// Adlar kabukta olduğu gibi yazılabilir.
    #[test]
    fn plain_names() {
        for (n, t) in table() {
            for m in EVERY {
                let ok = |c: char| c.is_ascii_alphanumeric() || "+-._@{}".contains(c);
                assert!(t.package(m).chars().all(ok), "{n}: {}", t.package(m));
            }
        }
    }
}
