//! Ayar dosyası, kalıcı durum ve klasör yolları.

use crate::f;
use crate::text::Indent;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Kullanıcının ayar dosyası. Takma adlar 0.5 ve öncesinin Türkçe anahtarlarıdır.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Temanın kimliği; `dark` ve `light` da olur.
    #[serde(alias = "tema")]
    pub theme: String,
    /// `auto` ya da `lang::ALL` içindeki bir kod.
    #[serde(alias = "dil")]
    pub language: String,
    /// Satır numaraları görünür.
    #[serde(alias = "satir_no")]
    pub line_numbers: bool,
    /// Sağdaki küçük harita görünür.
    pub minimap: bool,
    /// Dikey pencerede menü: sol üstten açılan tam ekran panel ya da alttaki Menü düğmesi.
    #[serde(alias = "tam_ekran_menu")]
    pub full_screen_menu: bool,
    /// Açılan parantez ve tırnak kendiliğinden kapanır.
    #[serde(alias = "otomatik_parantez")]
    pub auto_pair: bool,
    /// Vim kipleri açıktır.
    pub vim: bool,
    /// Kaydederken yapı düzeltilir.
    #[serde(alias = "kaydederken_duzenle")]
    pub format_on_save: bool,
    /// Girinti çizgileri görünür.
    #[serde(alias = "girinti_cizgileri")]
    pub indent_guides: bool,
    /// Backspace tuşu `Ctrl+H` gönderen eski terminaller için.
    #[serde(alias = "eski_backspace")]
    pub legacy_backspace: bool,
    /// Terminalde açılacak kabuk; yoksa sistemin kabuğu.
    #[serde(alias = "kabuk")]
    pub shell: Option<String>,
    /// AI bağlamının yaklaşık token sınırı.
    #[serde(alias = "baglam_siniri")]
    pub context_limit: usize,
    /// yont'a dokunulmadan geçen kaç dakika sonra tamamlama sunucuları kapanır; 0 kapatmaz.
    pub server_sleep: u64,
    /// Uzantıya göre girinti ayarları.
    #[serde(alias = "diller")]
    pub languages: BTreeMap<String, LangConfig>,
    /// Kullanıcının tuş atamaları: tuş → komut adı.
    #[serde(alias = "tuslar")]
    pub keys: BTreeMap<String, String>,
    /// Uzantıya göre dil sunucusu komutları.
    #[serde(alias = "sunucular")]
    pub servers: BTreeMap<String, Vec<String>>,
}

/// Bir uzantının girinti ayarı.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LangConfig {
    /// Girinti genişliği.
    #[serde(alias = "girinti")]
    pub indent: Option<usize>,
    /// Boşluk yerine sekme karakteri kullanılır.
    #[serde(alias = "sekme")]
    pub tabs: Option<bool>,
}

impl Default for Config {
    /// Ayar dosyası yokken geçerli değerler.
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            language: "auto".into(),
            minimap: true,
            full_screen_menu: false,
            line_numbers: true,
            auto_pair: true,
            vim: false,
            format_on_save: false,
            indent_guides: true,
            legacy_backspace: false,
            shell: None,
            context_limit: 4000,
            server_sleep: 10,
            languages: BTreeMap::new(),
            keys: BTreeMap::new(),
            servers: BTreeMap::new(),
        }
    }
}

/// Türkçe açıklamalı örnek ayar dosyası.
pub const TEMPLATE: &str = r#"# yont ayarları. Bir satırı açmak için başındaki # işaretini kaldır; kaydedince uygulanır.

# theme = "catppuccin-macchiato" # Bütün temalar: Görünüm > Tema
# language = "auto"              # "auto" (sistem), "tr", "en", "de", "es", "fr", "pt", "ru", "zh", "ja"
# line_numbers = true            # Satır numaraları
# minimap = true
# full_screen_menu = false       # Dikey pencerede: false alt menü, true tam ekran menü
# indent_guides = true           # Girinti çizgileri
# auto_pair = true               # Parantez ve tırnağı kendisi kapatır
# format_on_save = false         # Kaydederken yapıyı düzelt
# vim = false                    # Vim tuşları: Normal, Insert ve Visual kipleri
# legacy_backspace = false       # Backspace kelime siliyorsa true yap
# shell = "/usr/bin/fish"        # Terminal panelindeki kabuk
# context_limit = 4000           # AI bağlamı için yaklaşık token sınırı
# server_sleep = 10              # Bu kadar dakika dokunmazsan tamamlama sunucuları kapanır; 0 kapatmaz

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

/// İngilizce açıklamalı örnek ayar dosyası.
pub const TEMPLATE_EN: &str = r#"# yont settings. Remove the leading # to enable a line; changes apply when you save.

# theme = "catppuccin-macchiato" # All themes: View > Theme
# language = "auto"              # "auto" (system), "en", "tr", "de", "es", "fr", "pt", "ru", "zh", "ja"
# line_numbers = true
# minimap = true
# full_screen_menu = false       # Tall window: false for the bottom menu, true for full screen
# indent_guides = true
# auto_pair = true
# format_on_save = false         # Fix structure on save
# vim = false                    # Vim keys: Normal, Insert and Visual modes
# legacy_backspace = false       # Set to true if Backspace deletes whole words
# shell = "/usr/bin/fish"        # Shell for the terminal panel
# context_limit = 4000           # Approximate token limit for AI context
# server_sleep = 10              # Completion servers stop after this many idle minutes; 0 keeps them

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

/// Ortam değişkenindeki klasör; tam yol değilse yok sayılır.
fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Kullanıcının ev klasörü.
pub fn home() -> PathBuf {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE")).unwrap_or_else(std::env::temp_dir)
}

/// Bu test sürecinin klasörü. Bitmiş süreçlerinki ilk kullanımda silinir: bazıları yüzlerce MB'tır ve
/// geçici klasör çoğu Linux'ta bellekte durur.
pub(crate) fn test_root() -> PathBuf {
    /// Temizlik bir kez yapılır.
    static ONCE: std::sync::Once = std::sync::Once::new();
    let tmp = std::env::temp_dir();
    ONCE.call_once(|| {
        let own = |e: std::fs::DirEntry| {
            let name = e.file_name().into_string().ok()?;
            let pid: u32 = name.strip_prefix("yont-test-")?.parse().ok()?;
            let gone = cfg!(target_os = "linux") && !Path::new(&format!("/proc/{pid}")).exists();
            // İçinde bağlı uzak klasör kalmışsa silinmez: silme bağın içine girerdi.
            let all = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
            let gone = gone && !all.contains(&*e.path().to_string_lossy());
            gone.then(|| e.path())
        };
        for p in std::fs::read_dir(&tmp).into_iter().flatten().flatten().filter_map(own) {
            let _ = std::fs::remove_dir_all(p);
        }
    });
    tmp.join(format!("yont-test-{}", std::process::id()))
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
        return test_root().join(format!("{t:x}")).join(kind);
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

/// Ayar dosyasının yolu.
pub fn config_path() -> PathBuf {
    dir("config", "XDG_CONFIG_HOME", ".config").join("config.toml")
}
/// Oturum ve kurtarma gibi kalıcı durumun klasörü.
pub fn state_dir() -> PathBuf {
    dir("state", "XDG_STATE_HOME", ".local/state")
}
/// Silinse de yeniden üretilebilen dosyaların klasörü.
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

/// Satırın başındaki anahtar; `#` ile kapatılmış satırda da bulunur: (anahtar, kapalı mı).
fn key_of(line: &str) -> Option<(&str, bool)> {
    let t = line.trim_start();
    let off = t.starts_with('#');
    let t = t.trim_start_matches(['#', ' ']);
    let (k, _) = t.split_once('=')?;
    let k = k.trim().trim_matches('"');
    (!k.is_empty() && !k.contains([' ', '.'])).then_some((k, off))
}

/// Satırın sonundaki açıklama; tırnak içindeki `#` açıklama değildir.
fn note_of(line: &str) -> &str {
    let from = line.find('=').unwrap_or(0);
    let mut quote = None;
    for (i, c) in line.char_indices().skip_while(|x| x.0 <= from) {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (None, '#') => return &line[i..],
            _ => {}
        }
    }
    ""
}

/// Ayar metninde en üstteki anahtarı değiştirir; yorumlar ve öbür satırlar aynı kalır. `names` anahtarın
/// adı ve eski adlarıdır. `value` yoksa satır kapatılır, varsayılan değer geçerli olur.
pub fn set_key(text: &str, names: &[&str], value: Option<&str>) -> String {
    let mut v: Vec<String> = text.lines().map(String::from).collect();
    // `[tablo]` başlayınca üst düzey biter; kapatılmış örnek tablolar da sayılır.
    let table = |l: &String| l.trim_start_matches(['#', ' ']).starts_with('[');
    let end = v.iter().position(table).unwrap_or(v.len());
    let is = |l: &String, off: bool| key_of(l).is_some_and(|k| names.contains(&k.0) && k.1 == off);
    let open = v[..end].iter().position(|l| is(l, false));
    let at = open.or_else(|| v[..end].iter().position(|l| is(l, true)));
    let Some(x) = value else {
        if let Some(i) = open {
            v[i] = format!("# {}", v[i].trim_start());
        }
        return v.join("\n") + "\n";
    };
    let mut line = format!("{} = {x}", names[0]);
    match at {
        Some(i) => {
            let note = note_of(&v[i]);
            if !note.is_empty() {
                line = format!("{line:<32} {note}");
            }
            v[i] = line;
        }
        None => {
            // Tabloların üstündeki açıklama ve boş satırlar onlarla kalır.
            let back = v[..end].iter().rposition(|l| key_of(l).is_some()).map_or(0, |i| i + 1);
            v.insert(back, line);
        }
    }
    v.join("\n") + "\n"
}

/// `[keys]` tablosunda tuşların komutlarını değiştirir; `None` satırı siler.
pub fn set_binds(text: &str, binds: &[(String, Option<String>)]) -> String {
    let mut v: Vec<String> = text.lines().map(String::from).collect();
    let head = |l: &String| matches!(l.trim(), "[keys]" | "[tuslar]");
    let at = match v.iter().position(head) {
        Some(i) => i + 1,
        None => {
            v.extend([String::new(), "[keys]".into()]);
            v.len()
        }
    };
    for (key, cmd) in binds {
        let end = v[at..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(v.len(), |i| at + i);
        let same = |l: &String| key_of(l).is_some_and(|k| !k.1 && k.0.to_lowercase() == *key);
        let old = v[at..end].iter().position(same).map(|i| at + i);
        let line = cmd
            .as_ref()
            .map(|c| format!("\"{}\" = \"{c}\"", key.replace('\\', "\\\\").replace('"', "\\\"")));
        match (old, line) {
            (Some(i), Some(l)) => v[i] = l,
            (Some(i), None) => {
                v.remove(i);
            }
            (None, Some(l)) => v.insert(at, l),
            (None, None) => {}
        }
    }
    v.join("\n") + "\n"
}

/// Ayar dosyasını değiştirir. Dosya ya da sonucu okunamıyorsa dokunmaz, nedenini döndürür.
pub fn edit(f: impl FnOnce(&str) -> String) -> Result<(), String> {
    let p = config_path();
    let old = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if crate::lang::en() { TEMPLATE_EN } else { TEMPLATE }.to_string()
        }
        Err(e) => return Err(crate::document::io_text(&e)),
    };
    let new = f(&old);
    match [&old, &new].into_iter().find_map(|s| Config::parse(s).1) {
        Some(w) => Err(w),
        None => write_atomic(&p, new.as_bytes()).map_err(|e| crate::document::io_text(&e)),
    }
}

impl Config {
    /// Ayar dosyasını okur. Dosya yoksa varsayılanlar, hatalıysa bir uyarı da döner.
    pub fn load() -> (Self, Option<String>) {
        match std::fs::read_to_string(config_path()) {
            Ok(s) => Self::parse(&s),
            Err(_) => (Self::default(), None),
        }
    }

    /// Ayar metnini çözer; hatada varsayılanlarla uyarıyı döndürür.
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

    /// Kullanıcının bu uzantı için seçtiği girinti.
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

/// Bir çalışma alanının kaydedilmiş düzeni.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Bölmeler ve sekmeleri.
    pub panes: Vec<SavedPane>,
    /// Etkin bölmenin sırası.
    pub pane: usize,
    /// Açık panelin adı; tanınmayan ad yok sayılır.
    pub panel: String,
    /// Kenar paneli açıktı.
    pub sidebar: Option<bool>,
    /// 0.2'nin biçimi: tek bölmedeki dosyalar. Yalnızca okunur.
    #[serde(skip_serializing)]
    pub files: Vec<(PathBuf, usize)>,
    /// 0.2 biçiminde etkin dosyanın sırası.
    #[serde(skip_serializing)]
    pub active: usize,
}

/// Kaydedilmiş bölme.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedPane {
    /// Bölmedeki sekmeler, soldan sağa.
    pub tabs: Vec<SavedTab>,
    /// Etkin sekmenin sırası.
    pub active: usize,
}

/// Türü yazıyla durur: yeni sürümün eklediği tür eski sürümde dosyanın okunmasını engellemez.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTab {
    /// Sekmenin türü: `file`, `image`, `hex`, `graph`, `docker`; eski dosyalarda `preview`.
    pub kind: String,
    /// Sekmedeki dosya.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// İmlecin dosyadaki yeri.
    #[serde(skip_serializing_if = "is_zero")]
    pub pos: usize,
    /// Sekmenin içindeki önizleme: `half`, `full`; yoksa boş.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub preview: String,
}

/// Sıfır olan konum dosyaya yazılmaz.
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Pencereler arasında paylaşılan kalıcı durum: `state.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Dosya başına elle seçilmiş girinti.
    pub indents: BTreeMap<PathBuf, Indent>,
    /// Klasör başına son düzen.
    pub sessions: BTreeMap<PathBuf, Session>,
    /// Dil sunucusuna izin verilen ya da verilmeyen klasörler.
    pub trusted: BTreeMap<PathBuf, bool>,
    /// Kenar panelinin genişliği.
    pub sidebar_width: Option<u16>,
    /// Terminal panelinin yüksekliği.
    pub terminal_height: Option<u16>,
    /// Dikey pencerede editörün altındaki panelin boyu.
    pub panel_height: Option<u16>,
    /// Dikey pencerede tam ekran menü seçimi.
    pub full_menu: Option<bool>,
    /// Çalıştır düğmesinin proje başına hatırladığı komut.
    pub runs: BTreeMap<PathBuf, crate::app::run::Saved>,
    /// Hata ayıklamanın proje başına hatırladığı komut.
    pub debugs: BTreeMap<PathBuf, crate::app::run::Saved>,
    /// JSON ve YAML şemaları internetten alınabilir.
    pub schemas: bool,
    /// Seri monitörün son kapısı ve hızı.
    pub serial: Option<(String, u32)>,
    /// Assembly dosyaları için seçilmiş işlemciler.
    pub asm: BTreeMap<PathBuf, String>,
    /// Dosyalardaki breakpoint satırları.
    pub breakpoints: crate::app::debug::Breakpoints,
    /// Çalışma alanı başına seçilmiş Python.
    pub pythons: BTreeMap<PathBuf, PathBuf>,
    /// Terminalde kullanılması istenmeyen, kendiliğinden bulunmuş ortamlar.
    pub pythons_declined: std::collections::BTreeSet<PathBuf>,
    /// Araçların elle girilmiş yolları.
    pub programs: BTreeMap<String, PathBuf>,
    /// Masaüstü kurulumunun yapıldığı sürüm; 0 ise hiç yapılmadı.
    pub setup: u32,
    /// Proje ağacında gizli dosyalar görünür.
    pub show_hidden: bool,
    /// Menüden seçilen Vim durumu; ayar dosyasından önce gelir.
    pub vim: Option<bool>,
    /// Menüden seçilen tema; ayar dosyasından önce gelir.
    pub theme: Option<String>,
    /// Menüden seçilen dil; ayar dosyasından önce gelir.
    pub lang: Option<String>,
    /// Menüden seçilen minimap durumu.
    pub minimap: Option<bool>,
    /// Son açılan klasörler, en yenisi başta.
    pub recent: Vec<PathBuf>,
    /// SSH sunucusuna nasıl bağlanıldığı.
    pub ssh: BTreeMap<String, crate::remote::Mode>,
}

/// Anonim kullanımın bellekteki hâli.
struct Memory {
    /// Anonim kullanım açık.
    on: bool,
    /// Diske yazılmayan durum; `state.json` ile aynı biçimde.
    state: Option<Vec<u8>>,
}

/// Anonim kullanımın belleğine erişir; bütün çalışma alanları aynı belleği görür.
fn memory<R>(f: impl FnOnce(&mut Memory) -> R) -> R {
    // Testler aynı süreçte yan yana koşar; her biri kendi belleğini kullanır.
    #[cfg(test)]
    {
        thread_local! {
            /// Bu testin belleği.
            static M: std::cell::RefCell<Memory> =
                const { std::cell::RefCell::new(Memory { on: false, state: None }) };
        }
        M.with_borrow_mut(f)
    }
    #[cfg(not(test))]
    {
        /// Sürecin belleği.
        static M: std::sync::Mutex<Memory> =
            std::sync::Mutex::new(Memory { on: false, state: None });
        f(&mut M.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Anonim kullanım açık: geçmiş, düzen ve kurtarma kopyaları diske yazılmaz.
pub fn private() -> bool {
    memory(|m| m.on)
}

/// Anonim kullanımı açar ya da kapatır; kapanınca bellekteki durum unutulur.
pub fn set_private(on: bool) {
    memory(|m| *m = Memory { on, state: None });
}

impl State {
    /// Durumu okur: anonim kullanımda bellekten, yoksa diskten. Okunamazsa boş başlar.
    pub fn load() -> Self {
        let own = memory(|m| m.state.clone());
        own.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(Self::disk)
    }

    /// Diskteki durum.
    fn disk() -> Self {
        std::fs::read(state_dir().join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Kayıt siler: anonim kullanımda da diske yazar.
    pub fn forget(f: impl Fn(&mut State)) {
        let mut d = Self::disk();
        f(&mut d);
        if let Ok(b) = serde_json::to_vec_pretty(&d) {
            let _ = write_atomic(&state_dir().join("state.json"), &b);
        }
        if memory(|m| m.state.is_some()) {
            Self::load().update(f);
        }
    }

    /// Başka bir yont açıkken yazdıkları kaybolmasın diye önce diski okur, değişikliği uygular, yazar.
    pub fn update(&mut self, f: impl FnOnce(&mut State)) {
        *self = Self::load();
        f(self);
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            if private() {
                return memory(|m| m.state = Some(b));
            }
            let _ = write_atomic(&state_dir().join("state.json"), &b);
        }
    }
}

/// Dosyayı yarım kalmayacak biçimde yazar: önce geçici dosya, sonra ad değişimi.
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

/// Atomik yazmanın ortak gövdesi. `private` dosyayı yalnızca kullanıcıya açar.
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

    /// Ayar yazılırken yorumlar, eski adlar ve tablolar yerinde kalır.
    #[test]
    fn edits_settings_text() {
        let names = &["line_numbers", "satir_no"][..];
        for t in [TEMPLATE, TEMPLATE_EN] {
            // Kapalı örnek satır açılır, açıklaması durur; varsayılana dönünce yeniden kapanır.
            let on = set_key(t, names, Some("false"));
            let (c, w) = Config::parse(&on);
            assert!(w.is_none() && !c.line_numbers, "{on}");
            assert_eq!(on.lines().count(), t.lines().count());
            let off = set_key(&on, names, None);
            assert!(Config::parse(&off).0.line_numbers);
            assert_eq!(set_key(&off, names, None), off);
            let b = set_binds(t, &[("ctrl+b".into(), Some("save".into()))]);
            assert_eq!(Config::parse(&b).0.keys["ctrl+b"], "save");
        }
        assert!(set_key(TEMPLATE, names, Some("false")).contains("line_numbers = false"));
        // Eski Türkçe ad yenisiyle değişir, iki kez yazılmaz; tablodaki aynı ad ayrıdır.
        let t = "satir_no = true # not \"x\"\nkabuk = \"a # b\" # k\n\n# açıklama\n[diller.js]\ngirinti = 2\n";
        let s = set_key(t, names, Some("false"));
        assert!(
            s.starts_with("line_numbers = false")
                && s.contains("# not \"x\"")
                && !s.contains("satir_no")
        );
        let s = set_key(&s, &["shell", "kabuk"], Some("\"fish\""));
        assert!(s.contains("shell = \"fish\"") && s.contains(" # k") && !s.contains("# b"), "{s}");
        let s = set_key(&s, &["vim"], Some("true"));
        assert!(s.find("vim = true").unwrap() < s.find("# açıklama").unwrap(), "{s}");
        let (c, w) = Config::parse(&s);
        assert!(w.is_none() && c.vim && !c.line_numbers && c.languages["js"].indent == Some(2));
        // Tuşlar kendi tablosunda değişir, silinir ve eklenir.
        let t = "vim = true\n[keys]\n\"Ctrl+W\" = \"close-tab\"\n[servers]\nzig = [\"zls\"]\n";
        let s = set_binds(t, &[("ctrl+w".into(), None), ("alt+\"".into(), Some("save".into()))]);
        let (c, w) = Config::parse(&s);
        assert!(w.is_none() && c.keys.len() == 1 && c.keys["alt+\""] == "save", "{s}");
        assert_eq!(c.servers["zig"], ["zls"]);
        // Okunamayan dosyaya dokunulmaz.
        write_atomic(&config_path(), b"vim = ").unwrap();
        assert!(edit(|t| set_key(t, &["vim"], Some("true"))).is_err());
        assert_eq!(std::fs::read_to_string(config_path()).unwrap(), "vim = ");
    }

    /// Hatalı ayar dosyası uyarı verir ve varsayılanlar kullanılır.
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

    /// Türkçe adlı eski dosyalar taşınır, yenilerin üstüne yazılmaz.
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

    /// Yeni İngilizce anahtarlar ve eski Türkçe anahtarlar aynı sonucu verir.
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

    /// Örnek ayar dosyaları geçerlidir.
    #[test]
    fn templates_are_valid() {
        for t in [TEMPLATE, TEMPLATE_EN] {
            check_template(t);
        }
    }

    /// Şablonu olduğu gibi ve bütün satırları açılmış hâliyle sınar.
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
