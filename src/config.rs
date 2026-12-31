//! Ayar dosyası, kalıcı durum ve klasör yolları.

use crate::f;
use crate::text::Indent;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(alias = "theme")]
    pub tema: String,
    /// `oto` ya da `lang::ALL` içindeki bir kod.
    #[serde(alias = "language")]
    pub dil: String,
    #[serde(alias = "line_numbers")]
    pub satir_no: bool,
    pub minimap: bool,
    /// Dikey pencerede menü: sol üstten açılan tam ekran panel ya da alttaki Menü düğmesi.
    #[serde(alias = "full_screen_menu")]
    pub tam_ekran_menu: bool,
    #[serde(alias = "auto_pair")]
    pub otomatik_parantez: bool,
    #[serde(alias = "format_on_save")]
    pub kaydederken_duzenle: bool,
    #[serde(alias = "indent_guides")]
    pub girinti_cizgileri: bool,
    /// Backspace tuşu `Ctrl+H` gönderen eski terminaller için.
    #[serde(alias = "legacy_backspace")]
    pub eski_backspace: bool,
    #[serde(alias = "shell")]
    pub kabuk: Option<String>,
    #[serde(alias = "context_limit")]
    pub baglam_siniri: usize,
    #[serde(alias = "languages")]
    pub diller: BTreeMap<String, LangConfig>,
    #[serde(alias = "keys")]
    pub tuslar: BTreeMap<String, String>,
    #[serde(alias = "servers")]
    pub sunucular: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LangConfig {
    #[serde(alias = "indent")]
    pub girinti: Option<usize>,
    #[serde(alias = "tabs")]
    pub sekme: Option<bool>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tema: "koyu".into(),
            dil: "oto".into(),
            minimap: true,
            tam_ekran_menu: false,
            satir_no: true,
            otomatik_parantez: true,
            kaydederken_duzenle: false,
            girinti_cizgileri: true,
            eski_backspace: false,
            kabuk: None,
            baglam_siniri: 4000,
            diller: BTreeMap::new(),
            tuslar: BTreeMap::new(),
            sunucular: BTreeMap::new(),
        }
    }
}

pub const TEMPLATE: &str = r#"# yont ayarları. Bir satırı açmak için başındaki # işaretini kaldır; kaydedince uygulanır.

# tema = "catppuccin-macchiato"  # Bütün temalar: Görünüm > Tema
# dil = "oto"                    # "oto", "tr", "en", "de", "es", "fr", "pt", "ru", "zh", "ja"
# satir_no = true
# minimap = true
# tam_ekran_menu = false         # Dikey pencerede: false alt menü, true tam ekran menü
# girinti_cizgileri = true
# otomatik_parantez = true
# kaydederken_duzenle = false    # Kaydederken yapıyı düzelt
# eski_backspace = false         # Backspace kelime siliyorsa true yap
# kabuk = "/usr/bin/fish"        # Terminal panelindeki kabuk
# baglam_siniri = 4000           # AI bağlamı için yaklaşık token sınırı

# Uzantıya göre varsayılan girinti (dosyada girinti yoksa kullanılır):
# [diller.js]
# girinti = 2
# [diller.go]
# sekme = true

# Tuşlar: "tuş" = "komut". Komut adları F1 yardım ekranında yazar. "yok" tuşu boşa çıkarır.
# [tuslar]
# "ctrl+w" = "sekmeyi-kapat"

# Dil sunucuları: uzantı = ["komut", "argüman"]
# [sunucular]
# zig = ["zls"]
"#;

pub const TEMPLATE_EN: &str = r#"# yont settings. Remove the leading # to enable a line; changes apply when you save.

# theme = "catppuccin-macchiato" # All themes: View > Theme
# language = "oto"               # "oto" (system), "en", "tr", "de", "es", "fr", "pt", "ru", "zh", "ja"
# line_numbers = true
# minimap = true
# full_screen_menu = false       # Tall window: false for the bottom menu, true for full screen
# indent_guides = true
# auto_pair = true
# format_on_save = false         # Fix structure on save
# legacy_backspace = false       # Set to true if Backspace deletes whole words
# shell = "/usr/bin/fish"        # Shell for the terminal panel
# context_limit = 4000           # Approximate token limit for AI context

# Default indentation by extension (used when the file has none):
# [languages.js]
# indent = 2
# [languages.go]
# tabs = true

# Keys: "key" = "command". Command names are listed in the F1 help. "none" frees a key.
# [keys]
# "ctrl+w" = "close-tab"

# Language servers: extension = ["command", "argument"]
# [servers]
# zig = ["zls"]
"#;

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

pub fn home() -> PathBuf {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE")).unwrap_or_else(std::env::temp_dir)
}

/// `YONT_HOME` verilirse her şey onun altındadır (taşınabilir kullanım ve testler).
fn dir(kind: &str, xdg: &str, fallback: &str) -> PathBuf {
    if let Some(p) = std::env::var_os("YONT_HOME")
        .filter(|p| !p.is_empty())
        .and_then(|p| std::path::absolute(p).ok())
    {
        return p.join(kind);
    }
    if cfg!(test) {
        // Birim testleri kullanıcının gerçek ayarına dokunmaz; her test kendi klasörünü kullanır.
        let t = hash(std::thread::current().name().unwrap_or("").as_bytes());
        return std::env::temp_dir()
            .join(format!("yont-test-{}", std::process::id()))
            .join(format!("{t:x}"))
            .join(kind);
    }
    if cfg!(windows)
        && let Some(p) = env_dir(if kind == "config" { "APPDATA" } else { "LOCALAPPDATA" })
    {
        return p.join("yont").join(kind);
    }
    env_dir(xdg).unwrap_or_else(|| home().join(fallback)).join("yont")
}

/// İki yol aynı dosyayı mı gösteriyor; arada bağ (symlink) olabilir.
pub fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().ok();
    a == b || real(a).is_some_and(|a| real(b) == Some(a))
}

/// Açık dosyanın yolu gerçek yoldur; ayar klasörü ise bağ olabilir.
pub fn is_settings(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "toml") && same(p, &config_path())
}

pub fn config_path() -> PathBuf {
    dir("config", "XDG_CONFIG_HOME", ".config").join("config.toml")
}
pub fn state_dir() -> PathBuf {
    dir("state", "XDG_STATE_HOME", ".local/state")
}
pub fn cache_dir() -> PathBuf {
    dir("cache", "XDG_CACHE_HOME", ".cache")
}

impl Config {
    pub fn load() -> (Self, Option<String>) {
        match std::fs::read_to_string(config_path()) {
            Ok(s) => Self::parse(&s),
            Err(_) => (Self::default(), None),
        }
    }

    pub fn parse(s: &str) -> (Self, Option<String>) {
        match toml::from_str(s) {
            Ok(c) => (c, None),
            Err(e) => (
                Self::default(),
                Some(f!(
                    "Ayar dosyası okunamadı, varsayılanlar kullanılıyor: {}",
                    "Could not read the settings file, using defaults: {}",
                    e.message()
                )),
            ),
        }
    }

    pub fn indent_for(&self, ext: &str) -> Option<Indent> {
        let l = self.diller.get(ext)?;
        Some(Indent { tabs: l.sekme.unwrap_or(false), width: l.girinti.unwrap_or(4).clamp(1, 16) })
    }
}

/// Dilin alışılmış girintisi; ayar ve dosya bir şey söylemiyorsa kullanılır.
pub fn usual_indent(ext: &str) -> Indent {
    match ext {
        "go" | "mk" | "make" => Indent { tabs: true, width: 4 },
        "js" | "jsx" | "ts" | "tsx" | "json" | "jsonc" | "html" | "css" | "scss" | "yaml"
        | "yml" | "dart" | "rb" | "lua" | "vue" | "svelte" | "xml" | "nix" | "md" | "markdown" => {
            Indent { tabs: false, width: 2 }
        }
        "gd" => Indent { tabs: true, width: 4 },
        _ => Indent::default(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub panes: Vec<SavedPane>,
    pub pane: usize,
    /// Açık panelin adı; tanınmayan ad yok sayılır.
    pub panel: String,
    pub sidebar: Option<bool>,
    /// 0.2'nin biçimi: tek bölmedeki dosyalar. Yalnızca okunur.
    #[serde(skip_serializing)]
    pub files: Vec<(PathBuf, usize)>,
    #[serde(skip_serializing)]
    pub active: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedPane {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
}

/// Türü yazıyla durur: yeni sürümün eklediği tür eski sürümde dosyanın okunmasını engellemez.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTab {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(skip_serializing_if = "is_zero")]
    pub pos: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub indents: BTreeMap<PathBuf, Indent>,
    pub sessions: BTreeMap<PathBuf, Session>,
    pub trusted: BTreeMap<PathBuf, bool>,
    pub sidebar_width: Option<u16>,
    pub terminal_height: Option<u16>,
    /// Dikey pencerede editörün altındaki panelin boyu.
    pub panel_height: Option<u16>,
    pub full_menu: Option<bool>,
    /// Çalıştır düğmesinin proje başına hatırladığı komut.
    pub runs: BTreeMap<PathBuf, crate::app::run::Saved>,
    /// Araçların elle girilmiş yolları.
    pub programs: BTreeMap<String, PathBuf>,
    /// Masaüstü kurulumunun yapıldığı sürüm; 0 ise hiç yapılmadı.
    pub setup: u32,
    pub theme: Option<String>,
    pub lang: Option<String>,
    pub minimap: Option<bool>,
    /// Son açılan klasörler, en yenisi başta.
    pub recent: Vec<PathBuf>,
}

impl State {
    pub fn load() -> Self {
        std::fs::read(state_dir().join("durum.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Başka bir yont açıkken yazdıkları kaybolmasın diye önce diski okur, değişikliği uygular, yazar.
    pub fn update(&mut self, f: impl FnOnce(&mut State)) {
        *self = Self::load();
        f(self);
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = write_atomic(&state_dir().join("durum.json"), &b);
        }
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_mode(path, |w| w.write_all(bytes), false)
}

/// Yalnızca kullanıcının okuyabileceği dosya: kaydedilmemiş metin gizli bilgi taşıyabilir.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_mode(path, |w| w.write_all(bytes), true)
}

/// Büyük içeriği belleğe toplamadan parça parça yazar.
pub fn write_atomic_with(
    path: &Path,
    f: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> std::io::Result<()> {
    write_mode(path, f, false)
}

fn write_mode(
    path: &Path,
    fill: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
    private: bool,
) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let r = (|| {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = std::io::BufWriter::new(o.open(&tmp)?);
        fill(&mut f)?;
        f.into_inner()?.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Yol ve içerik kimliği (FNV-1a, 64 bit).
pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bozuk_ayar_varsayilana_duser() {
        let (c, w) = Config::parse("tema = ");
        assert_eq!(c.tema, "koyu");
        assert!(w.is_some());
        let (c, w) = Config::parse(
            "tema = \"acik\"\n[diller.js]\ngirinti = 2\n[tuslar]\n\"ctrl+w\" = \"kaydet\"",
        );
        assert!(w.is_none(), "{w:?}");
        assert_eq!(c.indent_for("js"), Some(Indent { tabs: false, width: 2 }));
    }

    #[test]
    fn sablon_gecerli() {
        for t in [TEMPLATE, TEMPLATE_EN] {
            sablon(t);
        }
    }

    fn sablon(template: &str) {
        assert!(Config::parse(template).1.is_none());
        // Açıklama satırları açıldığında da geçerli olmalı.
        let open: String = template
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|r| {
                        r.starts_with('[')
                            || r.starts_with('"')
                            || r.split(" = ")
                                .next()
                                .is_some_and(|k| !k.contains(' ') && r.contains(" = "))
                    })
                    .unwrap_or(l)
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(Config::parse(&open).1, None, "{open}");
    }
}
