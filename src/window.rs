//! Terminalsiz başlatma: dosya yöneticisi yont'u çıplak çalıştırırsa kendini bir terminal penceresinde açar.
//!
//! `Terminal=true` çoğu yerde yeterlidir; KDE ise geçici dosyalarda (Ark'tan açılan gibi) bu ayarı uygulamaz.

use std::io::IsTerminal;
use std::process::{Command, Stdio};

/// Yeniden açılan yont'ta bulunur; pencere yine terminalsizse sonsuz döngü olmaz.
const GUARD: &str = "YONT_WINDOW";

/// Kurulu olabilecek terminaller, bulunma sırasıyla.
const KNOWN: &[&str] = &[
    "xdg-terminal-exec",
    "ghostty",
    "kitty",
    "alacritty",
    "wezterm",
    "foot",
    "konsole",
    "gnome-terminal",
    "ptyxis",
    "kgx",
    "mate-terminal",
    "tilix",
    "xfce4-terminal",
    "xterm",
];

/// Terminal komutunu, sonuna çalıştırılacak program eklenecek biçime getirir.
/// Pencere kapanana kadar bekleyen kip seçilir: geçici dosya, düzenlenirken silinmemeli.
fn prefix(term: &str) -> Vec<String> {
    let mut v: Vec<String> = term.split_whitespace().map(|s| s.replace(['"', '\''], "")).collect();
    let name = v.first().and_then(|p| p.rsplit('/').next()).unwrap_or("").to_string();
    let end: &[&str] = match name.as_str() {
        "ghostty" => {
            v.retain(|a| !a.starts_with("--gtk-single-instance") && !a.starts_with('+'));
            &["--gtk-single-instance=false", "-e"]
        }
        "gnome-terminal" => &["--wait", "--"],
        "ptyxis" => &["--standalone", "--"],
        "mate-terminal" => &["--disable-factory", "-x"],
        "wezterm" => &["start", "--always-new-process", "--"],
        "xfce4-terminal" => &["--disable-server", "-x"],
        "kitty" | "foot" | "xdg-terminal-exec" => &[],
        _ => &["-e"],
    };
    v.extend(end.iter().map(|s| s.to_string()));
    v
}

/// KDE'de seçili terminal (`kdeglobals` içindeki `TerminalApplication`).
fn kde_terminal(config: &str) -> Option<&str> {
    let mut general = false;
    for l in config.lines().map(str::trim) {
        if l.starts_with('[') {
            general = l == "[General]";
        } else if general && let Some(v) = l.strip_prefix("TerminalApplication=") {
            return Some(v).filter(|v| !v.is_empty());
        }
    }
    None
}

/// Dosya yöneticisi gibi bir masaüstü programından, terminalsiz başlatıldı.
pub fn from_desktop() -> bool {
    let var = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
    let shell = std::io::stdin().is_terminal() || std::io::stderr().is_terminal();
    let screen = var("DISPLAY").is_some() || var("WAYLAND_DISPLAY").is_some();
    crate::setup::supported() && !shell && var(GUARD).is_none() && screen
}

/// Uygunsa yont'u terminal penceresinde açar, kapanınca çıkış kodunu verir.
pub fn reopen(args: &[String]) -> Option<i32> {
    let var = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
    if !from_desktop() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let mut terms: Vec<String> = var("TERMINAL").into_iter().collect();
    if var("XDG_CURRENT_DESKTOP").is_some_and(|d| d.contains("KDE")) {
        let dir = var("XDG_CONFIG_HOME")
            .map(Into::into)
            .unwrap_or_else(|| crate::config::home().join(".config"));
        let text = std::fs::read_to_string(dir.join("kdeglobals")).unwrap_or_default();
        terms.extend(kde_terminal(&text).map(String::from));
    }
    terms.extend(KNOWN.iter().map(|s| s.to_string()));
    for t in terms {
        let p = prefix(&t);
        let r = Command::new(&p[0])
            .args(&p[1..])
            .arg(&exe)
            .args(args)
            .env(GUARD, "1")
            .stdin(Stdio::null())
            .status();
        if let Ok(s) = r {
            return Some(s.code().unwrap_or(1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Her terminalin komut çalıştırma seçeneği bilinir.
    #[test]
    fn terminal_commands() {
        let p = |s: &str| prefix(s).join(" ");
        assert_eq!(
            p("/usr/bin/ghostty --gtk-single-instance=true"),
            "/usr/bin/ghostty --gtk-single-instance=false -e"
        );
        assert_eq!(p("ghostty +new-window"), "ghostty --gtk-single-instance=false -e");
        assert_eq!(p("konsole"), "konsole -e");
        assert_eq!(p("kitty"), "kitty");
        assert_eq!(p("gnome-terminal"), "gnome-terminal --wait --");
        let c = "[Icons]\nTerminalApplication=yanlis\n[General]\nBrowser=x\nTerminalApplication=konsole\n";
        assert_eq!(kde_terminal(c), Some("konsole"));
        assert_eq!(kde_terminal("[General]\nTerminalApplication=\n"), None);
    }
}
