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
    #[serde(alias = "tema")]
    pub theme: String,
    /// `auto` ya da `lang::ALL` içindeki bir kod.
    #[serde(alias = "dil")]
    pub language: String,
    #[serde(alias = "satir_no")]
    pub line_numbers: bool,
    pub minimap: bool,
    /// Dikey pencerede menü: sol üstten açılan tam ekran panel ya da alttaki Menü düğmesi.
    #[serde(alias = "tam_ekran_menu")]
    pub full_screen_menu: bool,
    #[serde(alias = "otomatik_parantez")]
    pub auto_pair: bool,
    #[serde(alias = "kaydederken_duzenle")]
    pub format_on_save: bool,
    #[serde(alias = "girinti_cizgileri")]
    pub indent_guides: bool,
    /// Backspace tuşu `Ctrl+H` gönderen eski terminaller için.
    #[serde(alias = "eski_backspace")]
    pub legacy_backspace: bool,
    #[serde(alias = "kabuk")]
    pub shell: Option<String>,
    #[serde(alias = "baglam_siniri")]
    pub context_limit: usize,
    #[serde(alias = "diller")]
    pub languages: BTreeMap<String, LangConfig>,
    #[serde(alias = "tuslar")]
    pub keys: BTreeMap<String, String>,
    #[serde(alias = "sunucular")]
    pub servers: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LangConfig {
    #[serde(alias = "girinti")]
    pub indent: Option<usize>,
    #[serde(alias = "sekme")]
    pub tabs: Option<bool>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            language: "auto".into(),
            minimap: true,
            full_screen_menu: false,
            line_numbers: true,
            auto_pair: true,
            format_on_save: false,
            indent_guides: true,
            legacy_backspace: false,
            shell: None,
            context_limit: 4000,
            languages: BTreeMap::new(),
            keys: BTreeMap::new(),
            servers: BTreeMap::new(),
        }
    }
}

pub const TEMPLATE: &str = r#"# yont ayarları. Bir satırı açmak için başındaki # işaretini kaldır; kaydedince uygulanır.

# theme = "catppuccin-macchiato" # Bütün temalar: Görünüm > Tema
# language = "auto"              # "auto" (sistem), "tr", "en", "de", "es", "fr", "pt", "ru", "zh", "ja"
# line_numbers = true            # Satır numaraları
# minimap = true
# full_screen_menu = false       # Dikey pencerede: false alt menü, true tam ekran menü
# indent_guides = true           # Girinti çizgileri
# auto_pair = true               # Parantez ve tırnağı kendisi kapatır
# format_on_save = false         # Kaydederken yapıyı düzelt
# legacy_backspace = false       # Backspace kelime siliyorsa true yap
# shell = "/usr/bin/fish"        # Terminal panelindeki kabuk
# context_limit = 4000           # AI bağlamı için yaklaşık token sınırı

# Uzantıya göre varsayılan girinti (dosyada girinti yoksa kullanılır):
# [languages.js]
# indent = 2
# [languages.go]
# tabs = true

# Tuşlar: "tuş" = "komut". Komut adları F1 yardım ekranında yazar. "none" tuşu boşa çıkarır.
# [keys]
# "ctrl+w" = "close-tab"

# Dil sunucuları: uzantı = ["komut", "argüman"]
# [servers]
# zig = ["zls"]
"#;

pub const TEMPLATE_EN: &str = r#"# yont settings. Remove the leading # to enable a line; changes apply when you save.

# theme = "catppuccin-macchiato" # All themes: View > Theme
# language = "auto"              # "auto" (system), "en", "tr", "de", "es", "fr", "pt", "ru", "zh", "ja"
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

/// 0.5 ve öncesinin Türkçe adlı dosyalarını yeni adlarına taşır. Yeni adla dosya varsa eskisine dokunmaz.
pub fn migrate() {
    let (state, cache) = (state_dir(), cache_dir());
    let files = |old: PathBuf, new: PathBuf| {
        std::fs::read_dir(old)
            .into_iter()
            .flatten()
            .flatten()
            .map(move |e| (e.path(), new.join(e.file_name())))
    };
    [("durum.json", "state.json"), ("oturumlar.json", "sessions.json")]
        .map(|(a, b)| (state.join(a), state.join(b)))
        .into_iter()
        .chain(files(state.join("kurtarma"), state.join("recovery")))
        .chain(files(cache.join("graf"), cache.join("graph")))
        .filter(|(a, b)| a.is_file() && !b.exists())
        .for_each(|(a, b)| {
            let _ = std::fs::create_dir_all(b.parent().unwrap_or(&state));
            let _ = std::fs::rename(a, b);
        });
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
        let l = self.languages.get(ext)?;
        Some(Indent { tabs: l.tabs.unwrap_or(false), width: l.indent.unwrap_or(4).clamp(1, 16) })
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
        std::fs::read(state_dir().join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Başka bir yont açıkken yazdıkları kaybolmasın diye önce diski okur, değişikliği uygular, yazar.
    pub fn update(&mut self, f: impl FnOnce(&mut State)) {
        *self = Self::load();
        f(self);
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = write_atomic(&state_dir().join("state.json"), &b);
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
    fn broken_settings_use_defaults() {
        let (c, w) = Config::parse("tema = ");
        assert_eq!(c.theme, "dark");
        assert!(w.is_some());
        let (c, w) = Config::parse(
            "tema = \"acik\"\n[diller.js]\ngirinti = 2\n[tuslar]\n\"ctrl+w\" = \"kaydet\"",
        );
        assert!(w.is_none(), "{w:?}");
        assert_eq!(c.indent_for("js"), Some(Indent { tabs: false, width: 2 }));
    }

    #[test]
    fn moves_old_files() {
        let (s, c) = (state_dir(), cache_dir());
        let w = |p: PathBuf, t: &str| write_atomic(&p, t.as_bytes()).unwrap();
        w(s.join("durum.json"), "{\"lang\":\"tr\"}");
        w(s.join("oturumlar.json"), "eski");
        w(s.join("sessions.json"), "yeni");
        w(s.join("kurtarma/a.json"), "metin");
        w(c.join("graf/b.json"), "graf");
        migrate();
        assert_eq!(State::load().lang.as_deref(), Some("tr"));
        // Yeni dosyanın üstüne yazılmaz, eskisi de silinmez.
        let r = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        assert_eq!(r(s.join("sessions.json")), "yeni");
        assert_eq!(r(s.join("oturumlar.json")), "eski");
        assert_eq!(r(s.join("recovery/a.json")), "metin");
        assert_eq!(r(c.join("graph/b.json")), "graf");
        migrate();
    }

    #[test]
    fn english_and_old_names() {
        let new =
            "theme = \"light\"\nshell = \"x\"\n[languages.js]\nindent = 2\n[servers]\na = [\"b\"]";
        let old =
            "tema = \"light\"\nkabuk = \"x\"\n[diller.js]\ngirinti = 2\n[sunucular]\na = [\"b\"]";
        for t in [new, old] {
            let (c, w) = Config::parse(t);
            assert_eq!((w, c.theme.as_str(), c.shell.as_deref()), (None, "light", Some("x")));
            assert_eq!(c.indent_for("js"), Some(Indent { tabs: false, width: 2 }));
            assert_eq!(c.servers["a"], ["b"]);
        }
    }

    #[test]
    fn templates_are_valid() {
        for t in [TEMPLATE, TEMPLATE_EN] {
            check_template(t);
        }
    }

    fn check_template(template: &str) {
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
