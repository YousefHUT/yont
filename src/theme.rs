//! Hazır temalar, kullanıcının `themes/*.toml` temaları ve 256 renge düşürme.

use crate::f;
use ratatui::style::Color;
use serde::Deserialize;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

use two_face::theme::EmbeddedThemeName as Syn;

/// Arayüz ve kod renkleri.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// Ayarda yazılan kimlik.
    pub id: &'static str,
    /// Listede görünen ad.
    pub name: &'static str,
    /// Kod renklerinin alındığı hazır tema; yoksa kod bu temanın kendi renkleriyle yazılır.
    pub syntax: Option<Syn>,
    /// Koyu tema.
    pub dark: bool,
    /// Editörün zemini.
    pub bg: Color,
    /// Kenar panelinin zemini.
    pub panel: Color,
    /// Çubukların zemini.
    pub deep: Color,
    /// Düğmelerin ve seçili satırın zemini.
    pub raised: Color,
    /// Seçili metnin zemini.
    pub select: Color,
    /// En soluk yazı.
    pub faint: Color,
    /// Soluk yazı.
    pub dim: Color,
    /// İkincil yazı.
    pub sub: Color,
    /// Ana yazı.
    pub fg: Color,
    /// Vurgu.
    pub accent: Color,
    /// Mavi.
    pub blue: Color,
    /// Camgöbeği.
    pub teal: Color,
    /// Yeşil.
    pub green: Color,
    /// Sarı.
    pub yellow: Color,
    /// Turuncu.
    pub orange: Color,
    /// Kırmızı.
    pub red: Color,
    /// Mor.
    pub mauve: Color,
}

/// `0xRRGGBB` sayısını renge çevirir.
const fn c(v: u32) -> Color {
    Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// `a` renginden `b` rengine yüzde `k` kadar yaklaşır.
const fn toward(a: u32, b: u32, k: u32) -> Color {
    /// İki rengin bir kanalını `k` yüzdesiyle karıştırır.
    const fn m(a: u32, b: u32, k: u32, s: u32) -> u8 {
        (((a >> s & 255) * (100 - k) + (b >> s & 255) * k) / 100) as u8
    }
    Color::Rgb(m(a, b, k, 16), m(a, b, k, 8), m(a, b, k, 0))
}

/// Panel ve seçim tonları zemin ile yazı renginden türetilir.
/// `v`: mavi, turkuaz, yeşil, sarı, turuncu, kırmızı, mor.
const fn make(
    id: &'static str,
    name: &'static str,
    syntax: Syn,
    dark: bool,
    bg: u32,
    fg: u32,
    v: [u32; 7],
) -> Theme {
    let (panel, deep) = if dark {
        (toward(bg, 0, 16), toward(bg, 0, 30))
    } else {
        (toward(bg, fg, 4), toward(bg, fg, 9))
    };
    Theme {
        id,
        name,
        syntax: Some(syntax),
        dark,
        bg: c(bg),
        panel,
        deep,
        raised: toward(bg, fg, 13),
        select: toward(bg, fg, 23),
        faint: toward(bg, fg, 36),
        dim: toward(bg, fg, 60),
        sub: toward(bg, fg, 80),
        fg: c(fg),
        accent: toward(v[0], fg, 30),
        blue: c(v[0]),
        teal: c(v[1]),
        green: c(v[2]),
        yellow: c(v[3]),
        orange: c(v[4]),
        red: c(v[5]),
        mauve: c(v[6]),
    }
}

/// Kod renkleri de kendi paletinden gelen tema. Vurgu, seçimi ve anahtar sözcükleri boyar.
const fn paint(
    id: &'static str,
    name: &'static str,
    dark: bool,
    bg: u32,
    fg: u32,
    accent: u32,
    v: [u32; 7],
) -> Theme {
    Theme {
        syntax: None,
        accent: c(accent),
        select: toward(bg, accent, 26),
        ..make(id, name, Syn::Base16, dark, bg, fg, v)
    }
}

/// Varsayılan koyu tema.
pub const DARK: Theme = make(
    "catppuccin-macchiato",
    "Catppuccin Macchiato",
    Syn::CatppuccinMacchiato,
    true,
    0x24273a,
    0xcad3f5,
    [0x8aadf4, 0x8bd5ca, 0xa6da95, 0xeed49f, 0xf5a97f, 0xed8796, 0xc6a0f6],
);
/// Varsayılan açık tema.
pub const LIGHT: Theme = make(
    "catppuccin-latte",
    "Catppuccin Latte",
    Syn::CatppuccinLatte,
    false,
    0xeff1f5,
    0x4c4f69,
    [0x1e66f5, 0x179299, 0x40a02b, 0xdf8e1d, 0xfe640b, 0xd20f39, 0x8839ef],
);

/// Koyu kızıl tema: Macchiato'nun kod renkleri, daha koyu zemin. Kızıl yalnızca vurgu ve seçimdedir.
const CRIMSON_DARK: Theme = Theme {
    accent: c(0xe0626c),
    select: c(0x4a2c3a),
    raised: c(0x2c2835),
    ..make(
        "crimson-dark",
        "Crimson Dark",
        Syn::CatppuccinMacchiato,
        true,
        0x1c1b26,
        0xc8cbdc,
        [0x8fa9e3, 0x8bc9c9, 0xa3c491, 0xe6c990, 0xeba884, 0xf28b94, 0xc3a0e4],
    )
};

/// Açık kızıl tema: Latte'nin kod renkleri, kırık beyaz zemin.
const CRIMSON_LITE: Theme = Theme {
    accent: c(0xb3323f),
    select: c(0xeccdd2),
    raised: c(0xe6dcdf),
    ..make(
        "crimson-lite",
        "Crimson Lite",
        Syn::CatppuccinLatte,
        false,
        0xf6f1f1,
        0x4b4556,
        [0x3f66c4, 0x22808a, 0x43883a, 0xa9740f, 0xc9601f, 0xc4233f, 0x7f49c0],
    )
};

/// yont ile gelen temalar.
pub const ALL: &[Theme] = &[
    DARK,
    CRIMSON_DARK,
    make(
        "catppuccin-mocha",
        "Catppuccin Mocha",
        Syn::CatppuccinMocha,
        true,
        0x1e1e2e,
        0xcdd6f4,
        [0x89b4fa, 0x94e2d5, 0xa6e3a1, 0xf9e2af, 0xfab387, 0xf38ba8, 0xcba6f7],
    ),
    make(
        "catppuccin-frappe",
        "Catppuccin Frappé",
        Syn::CatppuccinFrappe,
        true,
        0x303446,
        0xc6d0f5,
        [0x8caaee, 0x81c8be, 0xa6d189, 0xe5c890, 0xef9f76, 0xe78284, 0xca9ee6],
    ),
    make(
        "dracula",
        "Dracula",
        Syn::Dracula,
        true,
        0x282a36,
        0xf8f8f2,
        [0x8be9fd, 0x8be9fd, 0x50fa7b, 0xf1fa8c, 0xffb86c, 0xff5555, 0xbd93f9],
    ),
    make(
        "nord",
        "Nord",
        Syn::Nord,
        true,
        0x2e3440,
        0xd8dee9,
        [0x81a1c1, 0x8fbcbb, 0xa3be8c, 0xebcb8b, 0xd08770, 0xbf616a, 0xb48ead],
    ),
    make(
        "gruvbox-dark",
        "Gruvbox Dark",
        Syn::GruvboxDark,
        true,
        0x282828,
        0xebdbb2,
        [0x83a598, 0x8ec07c, 0xb8bb26, 0xfabd2f, 0xfe8019, 0xfb4934, 0xd3869b],
    ),
    make(
        "one-dark",
        "One Dark",
        Syn::TwoDark,
        true,
        0x282c34,
        0xabb2bf,
        [0x61afef, 0x56b6c2, 0x98c379, 0xe5c07b, 0xd19a66, 0xe06c75, 0xc678dd],
    ),
    make(
        "monokai",
        "Monokai",
        Syn::MonokaiExtended,
        true,
        0x272822,
        0xf8f8f2,
        [0x66d9ef, 0xa1efe4, 0xa6e22e, 0xe6db74, 0xfd971f, 0xf92672, 0xae81ff],
    ),
    make(
        "solarized-dark",
        "Solarized Dark",
        Syn::SolarizedDark,
        true,
        0x002b36,
        0x93a1a1,
        [0x268bd2, 0x2aa198, 0x859900, 0xb58900, 0xcb4b16, 0xdc322f, 0x6c71c4],
    ),
    paint(
        "ember-forest",
        "Ember Forest",
        true,
        0x17301f,
        0xe3e6d0,
        0xf28c38,
        [0x7fb8a8, 0x6fc2a0, 0xa3c76d, 0xe8c468, 0xf28c38, 0xe5695a, 0xd3a0b4],
    ),
    paint(
        "coral-navy",
        "Coral Navy",
        true,
        0x10203f,
        0xd6e0f0,
        0xff7f6e,
        [0x7fb0ff, 0x6fd3d6, 0x9fd694, 0xf3cf7c, 0xffa66b, 0xff7f6e, 0xc8a5f5],
    ),
    paint(
        "royal-gold",
        "Royal Gold",
        true,
        0x2a1a45,
        0xe6def2,
        0xf2c14e,
        [0x9fb4ff, 0x86d6d0, 0xa9d68c, 0xf2c14e, 0xf5a65b, 0xf27a93, 0xcfa2ff],
    ),
    paint(
        "mint-mocha",
        "Mint Mocha",
        true,
        0x33231b,
        0xeadfd3,
        0x7fd8b0,
        [0x8fbfd6, 0x7fd8b0, 0xb3d078, 0xe9c77b, 0xe99a5f, 0xe5786a, 0xd7a3c4],
    ),
    paint(
        "rose-wine",
        "Rose Wine",
        true,
        0x3a1426,
        0xf0dde2,
        0xff9db5,
        [0x9db8f0, 0x8fd0cb, 0xb0d08e, 0xf0cb85, 0xf5a582, 0xff6f86, 0xe0a3ee],
    ),
    paint(
        "petrol-sun",
        "Petrol Sun",
        true,
        0x0a3238,
        0xd5e8e6,
        0xffd166,
        [0x6fc3e8, 0x5fd6c0, 0x9bd882, 0xffd166, 0xf7a35c, 0xf27d72, 0xc3aef2],
    ),
    paint(
        "graphite-lime",
        "Graphite Lime",
        true,
        0x1b1d1c,
        0xdfe3dc,
        0xb8e04a,
        [0x82b8d9, 0x74cfb5, 0xb8e04a, 0xe6d25e, 0xee9f55, 0xe86d6d, 0xbfa3e0],
    ),
    paint(
        "midnight-cyan",
        "Midnight Cyan",
        true,
        0x0a0c10,
        0xd0d9e2,
        0x35d6e8,
        [0x6aaeff, 0x35d6e8, 0x7fd88f, 0xe8cc6a, 0xf09a5a, 0xf0717f, 0xb898f5],
    ),
    LIGHT,
    CRIMSON_LITE,
    make(
        "gruvbox-light",
        "Gruvbox Light",
        Syn::GruvboxLight,
        false,
        0xfbf1c7,
        0x3c3836,
        [0x076678, 0x427b58, 0x79740e, 0xb57614, 0xaf3a03, 0x9d0006, 0x8f3f71],
    ),
    make(
        "one-light",
        "One Light",
        Syn::OneHalfLight,
        false,
        0xfafafa,
        0x383a42,
        [0x0184bc, 0x0997b3, 0x50a14f, 0xc18401, 0xd75f00, 0xe45649, 0xa626a4],
    ),
    make(
        "solarized-light",
        "Solarized Light",
        Syn::SolarizedLight,
        false,
        0xfdf6e3,
        0x586e75,
        [0x268bd2, 0x2aa198, 0x859900, 0xb58900, 0xcb4b16, 0xdc322f, 0x6c71c4],
    ),
    make(
        "github-light",
        "GitHub Light",
        Syn::InspiredGithub,
        false,
        0xffffff,
        0x24292e,
        [0x0366d6, 0x1b7c83, 0x22863a, 0xb08800, 0xe36209, 0xd73a49, 0x6f42c1],
    ),
    paint(
        "sage-terracotta",
        "Sage Terracotta",
        false,
        0xdfebd0,
        0x2f3b2c,
        0xb3501e,
        [0x2f6690, 0x20766a, 0x45782a, 0x8f6a08, 0xb3501e, 0xb0322f, 0x7d4a86],
    ),
    paint(
        "peach-navy",
        "Peach Navy",
        false,
        0xfde4d0,
        0x33364d,
        0x2b4a94,
        [0x2b4a94, 0x1f7478, 0x4a7a2c, 0x9a6a0a, 0xbb5416, 0xb52f45, 0x77429c],
    ),
    paint(
        "sky-coral",
        "Sky Coral",
        false,
        0xdcecfa,
        0x24384d,
        0xc2433a,
        [0x1f62a8, 0x14757c, 0x397a35, 0x8c6a0c, 0xb85a14, 0xc2433a, 0x7447a8],
    ),
    paint(
        "lavender-plum",
        "Lavender Plum",
        false,
        0xeee3fa,
        0x3a2d50,
        0x7a2f8f,
        [0x3f55b5, 0x1f7481, 0x3f7a3a, 0x916812, 0xb25622, 0xb83055, 0x7a2f8f],
    ),
];

/// Kimliği verilen tema; bilinmiyorsa varsayılan koyu tema.
pub fn by_name(n: &str) -> Theme {
    match n {
        "acik" | "açık" | "light" => LIGHT,
        n => find(n).unwrap_or(DARK),
    }
}

/// Kimliği verilen hazır ya da kullanıcı teması.
pub fn find(id: &str) -> Option<Theme> {
    all().into_iter().find(|t| t.id == id)
}

/// Hazır temalar ve ardından kullanıcınınkiler.
pub fn all() -> Vec<Theme> {
    USER.with_borrow(|u| ALL.iter().chain(u).copied().collect())
}

thread_local! {
    /// Kullanıcının temaları; yalnızca arayüz iş parçacığı kullanır.
    static USER: RefCell<Vec<Theme>> = const { RefCell::new(Vec::new()) };
}

/// Tema dosyası. Yazılmayan her renk zeminden ya da `base` temasından gelir.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct File {
    /// Listede görünen ad.
    name: String,
    /// Kod renklerinin ve yazılmayan renklerin alındığı tema.
    base: Option<String>,
    /// Editörün zemini.
    bg: Option<String>,
    /// Ana yazı.
    fg: Option<String>,
    /// Kenar panelinin zemini.
    panel: Option<String>,
    /// Çubukların zemini.
    deep: Option<String>,
    /// Düğmelerin ve seçili satırın zemini.
    raised: Option<String>,
    /// Seçili metnin zemini.
    select: Option<String>,
    /// En soluk yazı.
    faint: Option<String>,
    /// Soluk yazı.
    dim: Option<String>,
    /// İkincil yazı.
    sub: Option<String>,
    /// Vurgu.
    accent: Option<String>,
    /// Mavi.
    blue: Option<String>,
    /// Camgöbeği.
    teal: Option<String>,
    /// Yeşil.
    green: Option<String>,
    /// Sarı.
    yellow: Option<String>,
    /// Turuncu.
    orange: Option<String>,
    /// Kırmızı.
    red: Option<String>,
    /// Mor.
    mauve: Option<String>,
}

/// `#rrggbb` yazısını sayıya çevirir.
fn hex(s: &str) -> Option<u32> {
    let h = s.trim().strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    u32::from_str_radix(h, 16).ok()
}

/// Rengi `0xRRGGBB` sayısına çevirir.
fn number(c: Color) -> u32 {
    if let Color::Rgb(r, g, b) = c { (r as u32) << 16 | (g as u32) << 8 | b as u32 } else { 0 }
}

/// Aynı yazı ikinci kez yüklenince bellekte yeni yer tutmaz.
fn keep(s: &str) -> &'static str {
    let old = USER.with_borrow(|u| u.iter().flat_map(|t| [t.id, t.name]).find(|x| *x == s));
    old.unwrap_or_else(|| s.to_string().leak())
}

/// Tema dosyasının metnini temaya çevirir.
fn parse(id: &str, text: &str) -> Result<Theme, String> {
    let x: File = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let name = if x.name.trim().is_empty() { id } else { x.name.trim() };
    let base = match &x.base {
        // Kullanıcının başka bir temasına dayanmak dosyaların okunma sırasına bağlı olurdu.
        Some(b) => *ALL
            .iter()
            .find(|t| t.id == b)
            .ok_or_else(|| f!("bilinmeyen `base`: {b}", "unknown `base`: {b}"; b))?,
        None => DARK,
    };
    let get = |v: &Option<String>, or: Color| match v {
        None => Ok(number(or)),
        Some(s) => hex(s).ok_or_else(
            || f!("renk `#rrggbb` olmalı: {s}", "a color must look like `#rrggbb`: {s}"; s),
        ),
    };
    let (bg, fg) = (get(&x.bg, base.bg)?, get(&x.fg, base.fg)?);
    let light =
        [(16, 3), (8, 6), (0, 1)].map(|(s, k)| (bg >> s & 255) * k).iter().sum::<u32>() / 10;
    let v = [
        get(&x.blue, base.blue)?,
        get(&x.teal, base.teal)?,
        get(&x.green, base.green)?,
        get(&x.yellow, base.yellow)?,
        get(&x.orange, base.orange)?,
        get(&x.red, base.red)?,
        get(&x.mauve, base.mauve)?,
    ];
    let made = make(keep(id), keep(name), Syn::Base16, light < 128, bg, fg, v);
    let mut t = Theme { syntax: base.syntax, ..made };
    // Zemin ve yazı değişmediyse temel temanın elle seçilmiş tonları da gelir.
    if (t.bg, t.fg) == (base.bg, base.fg) {
        (t.panel, t.deep, t.raised, t.select) = (base.panel, base.deep, base.raised, base.select);
        (t.faint, t.dim, t.sub) = (base.faint, base.dim, base.sub);
    }
    if x.blue.is_none() {
        t.accent = base.accent;
    }
    for (own, to) in [
        (&x.panel, &mut t.panel),
        (&x.deep, &mut t.deep),
        (&x.raised, &mut t.raised),
        (&x.select, &mut t.select),
        (&x.faint, &mut t.faint),
        (&x.dim, &mut t.dim),
        (&x.sub, &mut t.sub),
        (&x.accent, &mut t.accent),
    ] {
        *to = c(get(own, *to)?);
    }
    Ok(t)
}

/// Kullanıcı temalarının klasörü.
pub fn dir() -> PathBuf {
    crate::config::config_path().with_file_name("themes")
}

/// Dosya bir kullanıcı teması.
pub fn is_theme(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "toml") && crate::packs::in_dir(&dir(), p)
}

/// Dosyanın tema kimliği. Hazır temanın adını taşıyan dosya onun yerine geçmez.
pub fn id_of(p: &Path) -> String {
    let s = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if ALL.iter().any(|t| t.id == s) { format!("{s}-user") } else { s }
}

/// Temaları okur, hatalıları döndürür. Düzenlenirken bozulan temanın son düzgün hâli kalır.
pub fn load(dir: &Path) -> Vec<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    let (mut v, mut bad) = (Vec::new(), Vec::new());
    for p in files {
        let id = id_of(&p);
        let read = std::fs::read_to_string(&p).map_err(|e| crate::document::io_text(&e));
        match read.and_then(|s| parse(&id, &s)) {
            Ok(t) => v.push(t),
            Err(e) => {
                let file = p.file_name().unwrap_or_default().to_string_lossy();
                bad.push(format!("{file}: {e}"));
                v.extend(USER.with_borrow(|u| u.iter().find(|t| t.id == id).copied()));
            }
        }
    }
    USER.set(v);
    bad
}

/// Tema dosyası şu an okunabiliyor.
pub fn valid(p: &Path) -> bool {
    std::fs::read_to_string(p).is_ok_and(|s| parse("", &s).is_ok())
}

/// Açık temadan başlayan, açıklamalı yeni tema dosyası.
pub fn template(name: &str, t: &Theme, turkish: bool) -> String {
    // Önce kendisi: hazır temanın kopyası onun üstüne kurulur.
    let same = ALL.iter().find(|b| b.id == t.id);
    let base = same.or(ALL.iter().find(|b| b.syntax == t.syntax)).unwrap_or(&DARK).id;
    let x = |c: Color| format!("\"#{:06x}\"", number(c));
    let q = toml::Value::String(name.into()).to_string();
    let s = |tr: &'static str, en: &'static str| if turkish { tr } else { en };
    let mut out = format!(
        "{}\n\nname = {q}\n\n{}\nbase = \"{base}\"\n\n{}\nbg = {}\nfg = {}\n\n{}\n",
        s(
            "# yont teması. Kaydedince uygulanır. Yazmadığın her renk kendiliğinden bulunur.",
            "# yont theme. Applied when you save. Every color you leave out is filled in."
        ),
        s(
            "# Kod renklerinin alındığı hazır tema:",
            "# Built-in theme that provides the code colors:"
        ),
        s("# Editörün zemini ve ana yazı:", "# Editor background and main text:"),
        x(t.bg),
        x(t.fg),
        s("# İşaret ve simge renkleri:", "# Colors of marks and icons:"),
    );
    for (k, c) in [
        ("blue", t.blue),
        ("teal", t.teal),
        ("green", t.green),
        ("yellow", t.yellow),
        ("orange", t.orange),
        ("red", t.red),
        ("mauve", t.mauve),
    ] {
        out += &format!("{k} = {}\n", x(c));
    }
    out += "\n";
    out += s(
        "# Bunlar zemin ve yazıdan türetilir. Kendin seçmek için başındaki # işaretini kaldır:",
        "# These are derived from the background and text. Remove the # to choose your own:",
    );
    let v = [t.blue, t.teal, t.green, t.yellow, t.orange, t.red, t.mauve].map(number);
    let d = make("", "", Syn::Base16, t.dark, number(t.bg), number(t.fg), v);
    for (k, c, own, note) in [
        ("panel", t.panel, t.panel != d.panel, s("Kenar paneli", "Side panel")),
        ("deep", t.deep, t.deep != d.deep, s("Üst ve alt çubuk", "Top and bottom bars")),
        (
            "raised",
            t.raised,
            t.raised != d.raised,
            s("Düğmeler, seçili satır", "Buttons, selected row"),
        ),
        ("select", t.select, t.select != d.select, s("Seçili metin", "Selected text")),
        ("faint", t.faint, t.faint != d.faint, s("En soluk yazı", "Faintest text")),
        ("dim", t.dim, t.dim != d.dim, s("Soluk yazı", "Dim text")),
        ("sub", t.sub, t.sub != d.sub, s("İkincil yazı", "Secondary text")),
        ("accent", t.accent, t.accent != d.accent, s("Vurgu", "Accent")),
    ] {
        // Elle seçilmiş renk yeni temada da açık satır olarak kalır.
        let off = if own { "" } else { "# " };
        out += &format!("\n{off}{k} = {}{}# {note}", x(c), " ".repeat(9 - k.len()));
    }
    out + "\n"
}

/// Terminal 24 bit renk gösterebiliyor.
pub fn truecolor() -> bool {
    let v = |k| std::env::var(k).unwrap_or_default().to_lowercase();
    let term = v("TERM");
    matches!(v("COLORTERM").as_str(), "truecolor" | "24bit")
        || std::env::var_os("WT_SESSION").is_some()
        || ["direct", "kitty", "ghostty", "alacritty", "foot", "wezterm"]
            .iter()
            .any(|t| term.contains(t))
}

/// 24 bit rengi en yakın 256 renk girdisine çevirir.
pub fn to_256(c: Color) -> Color {
    let Color::Rgb(r, g, b) = c else { return c };
    let level = |v: u8| {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            ((v as i32 - 35) / 40).min(5)
        }
    };
    let val = |l: i32| if l == 0 { 0 } else { 55 + l * 40 };
    let (lr, lg, lb) = (level(r), level(g), level(b));
    let gray = ((r as i32 + g as i32 + b as i32) / 3 - 3).clamp(0, 235) / 10;
    let gv = 8 + gray.min(23) * 10;
    let d = |x: i32, y: i32, z: i32| {
        (x - r as i32).pow(2) + (y - g as i32).pow(2) + (z - b as i32).pow(2)
    };
    if d(gv, gv, gv) < d(val(lr), val(lg), val(lb)) {
        Color::Indexed((232 + gray.min(23)) as u8)
    } else {
        Color::Indexed((16 + 36 * lr + 6 * lg + lb) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Her temada yazı, zeminden ayırt edilir.
    #[test]
    fn themes_are_readable() {
        let lum = |c| {
            if let Color::Rgb(r, g, b) = c {
                0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32
            } else {
                0.0
            }
        };
        for t in ALL {
            assert_eq!(by_name(t.id).name, t.name);
            assert_eq!(t.dark, lum(t.bg) < 128.0, "{}", t.id);
            // Vurgu düğmelerde yazı zemini de olur; ikisinde de okunmalı.
            assert!((lum(t.accent) - lum(t.deep)).abs() > 60.0, "{}", t.id);
            for c in [t.fg, t.sub, t.dim] {
                assert!((lum(c) - lum(t.raised)).abs() > 25.0, "{}", t.id);
            }
        }
        assert_eq!(by_name("koyu").id, DARK.id);
        assert_eq!(by_name("acik").id, LIGHT.id);
    }

    /// Dosyadaki tema okunur, eksik renkler türetilir, bozulan dosyanın eski hâli kalır.
    #[test]
    fn user_themes() {
        let d = tempfile::tempdir().unwrap();
        let w = |n: &str, s: &str| std::fs::write(d.path().join(n), s).unwrap();
        w(
            "deniz.toml",
            "name = \"Deniz\"\nbase = \"dracula\"\nbg = \"#ffffff\"\nfg = \"#102030\"\npanel = \"#010203\"\n",
        );
        w("kotu.toml", "bg = \"mavi\"\n");
        w("base.toml", "base = \"yok\"\n");
        w("alan.toml", "renk = 1\n");
        let bad = load(d.path());
        assert_eq!(bad.len(), 3, "{bad:?}");
        let t = find("deniz").unwrap();
        // Kullanıcı temasından kopyalanınca elle seçilmiş renkler de gelir.
        let copy = parse("x", &template("K", &t, true)).unwrap();
        assert_eq!(Theme { id: t.id, name: t.name, ..copy }, t);
        assert_eq!((t.name, t.dark, t.panel), ("Deniz", false, c(0x010203)));
        assert!(t.deep != DARK.deep && t.syntax == by_name("dracula").syntax);
        assert_eq!(all().len(), ALL.len() + 1);
        // Yalnızca adı değişen tema, dayandığı temanın aynısıdır.
        let same = parse("k", "base = \"crimson-dark\"").unwrap();
        assert_eq!(Theme { id: CRIMSON_DARK.id, name: CRIMSON_DARK.name, ..same }, CRIMSON_DARK);
        w("deniz.toml", "bg = ");
        assert_eq!(load(d.path()).len(), 4);
        assert_eq!(find("deniz"), Some(t));
        std::fs::remove_file(d.path().join("deniz.toml")).unwrap();
        load(d.path());
        assert_eq!((find("deniz"), by_name("deniz").id), (None, DARK.id));
    }

    /// Yeni tema dosyası, kopyalandığı temanın aynısını verir; kapalı satırlar açılınca da geçerlidir.
    #[test]
    fn theme_template() {
        for t in ALL {
            for tr in [true, false] {
                let s = template("Benim \"tema\"", t, tr);
                let x = parse("a", &s).unwrap();
                assert_eq!(Theme { id: t.id, name: t.name, ..x }, *t);
                assert_eq!(x.name, "Benim \"tema\"");
                let open: String = s
                    .lines()
                    .map(|l| l.strip_prefix("# ").filter(|r| r.contains(" = \"#")).unwrap_or(l))
                    .collect::<Vec<_>>()
                    .join("\n");
                let y = parse("a", &open).unwrap();
                assert_eq!(Theme { id: t.id, name: t.name, ..y }, *t, "{open}");
            }
        }
    }

    /// Renkler 256'lık palete doğru iner.
    #[test]
    fn color_downgrade() {
        assert_eq!(to_256(Color::Rgb(255, 0, 0)), Color::Indexed(196));
        assert_eq!(to_256(Color::Rgb(8, 8, 8)), Color::Indexed(232));
        assert_eq!(to_256(Color::Reset), Color::Reset);
    }
}
