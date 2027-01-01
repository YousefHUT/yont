//! Hatırlatma notları: tek ekranlık kısa sayfalar. Dosyaları okur ve açık dosyaya uyanı seçer.
//!
//! Gömülü notlarda iki dil yan yana durur: `dönüş değeri‖return value`. Kod kısmı ortak olduğu için
//! diller birbirinden ayrı düşmez. Kullanıcının notları düz Markdown'dır.

use crate::config;
use std::path::{Path, PathBuf};

/// Bir sayfadaki en çok satır; notların uzamasını engeller.
pub const MAX_ROWS: usize = 24;
/// Bir satırın en çok genişliği.
pub const MAX_WIDTH: usize = 72;
/// Bir nottaki en çok sayfa.
pub const MAX_PAGES: usize = 6;

/// Sayfanın bir satırı.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// Ara başlık.
    Head(String),
    /// Tablonun sütun adları.
    Names(Vec<String>),
    /// Tablonun satırı ve geçerli olduğu sürümler.
    Cells(Vec<String>, Span),
    /// Düz satır ve geçerli olduğu sürümler.
    Text(String, Span),
}

/// Satırın geçerli olduğu sürümler. Dosyada satır sonuna `@3.10` (o sürümde geldi) ya da `@<3.12`
/// (o sürümde kalktı) yazılır.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    /// Geldiği sürüm.
    since: Option<String>,
    /// Artık olmadığı ilk sürüm.
    until: Option<String>,
}

/// Sürüm metninin karşılaştırılan sayıları. İki haneli yıllar (C99, C++20) dört haneye tamamlanır.
pub fn numbers(v: &str) -> Vec<u32> {
    let year = v.starts_with('C');
    let n = v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok());
    n.map(|n: u32| {
        if year && n < 70 {
            2000 + n
        } else if year && n < 100 {
            1900 + n
        } else {
            n
        }
    })
    .collect()
}

impl Span {
    /// Satırın sonundaki sürüm etiketini ayırır.
    fn take(s: &str) -> (String, Self) {
        let t = s.trim_end();
        let hit = t.rfind('@').filter(|i| {
            let v = t[i + 1..].trim_start_matches('<');
            let before = t[..*i].chars().next_back().is_none_or(char::is_whitespace);
            // `@override` gibi kodlar sürüm değildir.
            before && v.contains(|c: char| c.is_ascii_digit()) && !v.contains([' ', '`', '('])
        });
        let Some(i) = hit else { return (s.into(), Self::default()) };
        let v = &t[i + 1..];
        let span = match v.strip_prefix('<') {
            Some(v) => Self { since: None, until: Some(v.into()) },
            None => Self { since: Some(v.into()), until: None },
        };
        (t[..i].trim_end().into(), span)
    }

    /// Sağda gösterilen etiket: `3.10+` ya da `<3.12`.
    pub fn label(&self) -> String {
        match (&self.since, &self.until) {
            (Some(v), _) => format!("{v}+"),
            (_, Some(v)) => format!("<{v}"),
            _ => String::new(),
        }
    }

    /// Projenin sürümünde kullanılabilir; sürüm bilinmiyorsa hepsi kullanılabilir.
    pub fn fits(&self, version: Option<&str>) -> bool {
        let Some(v) = version.map(numbers).filter(|v| !v.is_empty()) else { return true };
        // `3` ile `3.0` aynı sayılsın diye eksik haneler sıfırdır.
        let at = |x: &str| {
            let mut a = numbers(x);
            let n = a.len().max(v.len());
            a.resize(n, 0);
            let mut b = v.clone();
            b.resize(n, 0);
            b >= a
        };
        self.since.as_deref().is_none_or(at) && !self.until.as_deref().is_some_and(at)
    }
}

/// Bir ekranlık sayfa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    /// Başlığı.
    pub title: String,
    /// Satırları.
    pub rows: Vec<Row>,
}

/// Bir not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    /// Dosyasının uzantısız adı.
    pub id: String,
    /// Görünen ad.
    pub title: String,
    /// Uyduğu dosya uzantıları ve işlemciler.
    langs: Vec<String>,
    /// Dosya bunları içe aktarıyorsa eklenir.
    libraries: Vec<String>,
    /// Dayandığı belge.
    pub source: String,
    /// Resmî belgenin adresi.
    pub link: String,
    /// Sürüm etiketlerinin hangi dile ait olduğu; projenin sürümü buna göre okunur.
    pub versions: String,
    /// Sayfaları.
    pub pages: Vec<Page>,
    /// Kullanıcının ya da projenin dosyası; gömülü notta yoktur.
    pub path: Option<PathBuf>,
}

/// Gömülü notların adı ve metni.
macro_rules! notes {
    ($($n:literal),* $(,)?) => {
        &[$(($n, include_str!(concat!("notes/", $n, ".md")))),*]
    };
}

/// yont ile gelen notlar.
const OWN: &[(&str, &str)] = notes![
    "x86-64",
    "x86-32",
    "riscv",
    "arm",
    "arm64",
    "avr",
    "mips",
    "c",
    "cpp",
    "rust",
    "python",
    "javascript",
    "csharp",
    "go",
    "fabric",
    "neoforge",
    "minecraft",
    "mixin",
    "java",
    "php",
    "ruby",
    "zig",
    "gdscript",
    "bash",
    "git",
    "regex",
    "printf",
    "make",
    "markdown",
    "sql",
    "numpy",
    "libc",
    "arduino",
    "godot",
];

/// Notların Türkçe ve İngilizce dışındaki dillere çevirisi; sütunlar `lang::ALL` sırasındadır.
const TABLE: &str = include_str!("notes/translations.tsv");

/// İngilizce not metninin `lang` dilindeki karşılığı; tabloda yoksa kendisi.
fn translate(en: &str, lang: usize) -> &str {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    /// Çözülmüş tablo.
    static T: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    let table = T.get_or_init(|| {
        let rows = TABLE.lines().filter(|l| !l.is_empty() && !l.starts_with("//"));
        let split = |l: &'static str| {
            let mut c = l.split('\t');
            (c.next().unwrap_or(""), c.collect())
        };
        rows.map(split).collect()
    });
    let found = lang.checked_sub(2).and_then(|i| table.get(en)?.get(i).copied());
    found.unwrap_or(en)
}

/// İki dilli satırdan `lang` dilindekini alır (0 Türkçe, 1 İngilizce, sonrakiler tablodan). Tabloda her hücre kendi çevirisini taşır.
fn pick(line: &str, lang: usize) -> String {
    if !line.contains('‖') {
        return line.into();
    }
    let one = |c: &str| {
        // Sürüm etiketi çeviriden sonra bir kez yazılır, iki dilde de geçerlidir.
        let (c, span) = Span::take(c);
        let tag = match (&span.since, &span.until) {
            (Some(v), _) => format!(" @{v}"),
            (_, Some(v)) => format!(" @<{v}"),
            _ => String::new(),
        };
        let part = match c.split_once('‖') {
            Some((tr, _)) if lang == 0 => tr.trim(),
            Some((_, en)) => translate(en.trim(), lang),
            None => c.trim(),
        };
        format!("{part}{tag}")
    };
    if line.trim_start().starts_with('|') {
        let cells: Vec<String> = cells(line).iter().map(|c| one(&c.replace('|', r"\|"))).collect();
        return format!("| {} |", cells.join(" | "));
    }
    // Başlık ve madde işareti çevirinin dışında kalır.
    let mark = line.len() - line.trim_start_matches(['#', '-', ' ']).len();
    format!("{}{}", &line[..mark], one(&line[mark..]))
}

/// Tablo satırının hücreleri; `\|` hücrenin içindeki çizgidir.
fn cells(line: &str) -> Vec<String> {
    let t = line.trim().trim_start_matches('|');
    let t = t.strip_suffix('|').filter(|t| !t.ends_with('\\')).unwrap_or(t);
    t.replace(r"\|", "\u{1}").split('|').map(|c| c.trim().replace('\u{1}', "|")).collect()
}

/// `[a, b]` ya da `a, b` biçimindeki liste.
fn list(v: &str) -> Vec<String> {
    let v = v.trim().trim_start_matches('[').trim_end_matches(']');
    v.split(',')
        .map(|x| x.trim().trim_matches(['"', '\'']).to_lowercase())
        .filter(|x| !x.is_empty())
        .collect()
}

/// Not dosyasını okur.
pub fn parse(id: &str, text: &str, lang: usize) -> Note {
    let mut n = Note { id: id.into(), title: id.into(), ..Default::default() };
    let mut lines = text.trim_start_matches('\u{feff}').lines().peekable();
    if lines.peek().is_some_and(|l| l.trim() == "---") {
        lines.next();
        for l in lines.by_ref().take_while(|l| l.trim() != "---") {
            let Some((k, v)) = l.split_once(':') else { continue };
            // Satır sonundaki açıklama değere girmez.
            let v = v.split(" #").next().unwrap_or(v).trim();
            match k.trim() {
                "title" => n.title = pick(v, lang),
                "for" => n.langs = list(v),
                "library" => n.libraries = list(v),
                "source" => n.source = pick(v, lang),
                "versions" => n.versions = v.into(),
                // Yalnızca web adresi: projeden gelen not başka bir şey açtıramaz.
                "link" if v.starts_with("https://") => n.link = v.into(),
                _ => {}
            }
        }
    }
    let mut code = false;
    let mut table = false;
    for l in lines {
        if l.trim_start().starts_with("```") {
            (code, table) = (!code, false);
            continue;
        }
        let l = if code { l.to_string() } else { pick(l, lang) };
        let t = l.trim();
        if let Some(h) = t.strip_prefix("# ").filter(|_| !code) {
            n.pages.push(Page { title: h.trim().into(), rows: Vec::new() });
            table = false;
            continue;
        }
        if n.pages.is_empty() {
            if t.is_empty() {
                continue;
            }
            n.pages.push(Page { title: n.title.clone(), rows: Vec::new() });
        }
        let rows = &mut n.pages.last_mut().expect("sayfa").rows;
        if code {
            rows.push(Row::Text(format!("`{l}`"), Span::default()));
        } else if t.starts_with('|') {
            let c = cells(t);
            let rule = |c: &String| !c.is_empty() && c.chars().all(|x| "-: ".contains(x));
            if c.iter().all(rule) {
                // Çizgi satırı, üstündekinin sütun adları olduğunu gösterir.
                if let Some(Row::Cells(names, _)) = rows.last().cloned() {
                    rows.pop();
                    rows.push(Row::Names(names));
                }
            } else {
                let mut c = c;
                let (last, span) = Span::take(c.last().map_or("", String::as_str));
                if let Some(x) = c.last_mut() {
                    *x = last;
                }
                rows.push(Row::Cells(c, span));
            }
            table = true;
        } else if let Some(h) = t.strip_prefix("##") {
            rows.push(Row::Head(h.trim_start_matches('#').trim().into()));
            table = false;
        } else if !t.is_empty() {
            let (t, span) = Span::take(t.strip_prefix("- ").unwrap_or(t));
            rows.push(Row::Text(t, span));
            table = false;
        } else if table {
            table = false;
        }
    }
    n.pages.retain(|p| !p.rows.is_empty());
    n
}

/// Kullanıcının notlarının klasörü.
pub fn dir() -> PathBuf {
    config::config_path().with_file_name("notes")
}

/// Bu adda gömülü bir not var.
pub fn built_in(id: &str) -> bool {
    OWN.iter().any(|n| n.0 == id)
}

/// Dosya, gömülü bir notun yerine geçen nottur; silinince gömülü olan geri gelir.
pub fn replaces(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "md")
        && p.parent().is_some_and(|d| d == dir() || d.ends_with(".yont/notes"))
        && p.file_stem().is_some_and(|s| built_in(&s.to_string_lossy()))
}

/// Yeni notun örneği; `ext` açık dosyanın uzantısıdır, not onda açılır.
pub fn template(name: &str, ext: &str, turkish: bool) -> String {
    let (page, head, code, rest) = if turkish {
        ("Sayfa", "| yazılan | ne yapar |", "`örnek`", "açıklaması")
    } else {
        ("Page", "| code | what it does |", "`example`", "its description")
    };
    let name = name.replace(['\n', '\r'], " ");
    format!(
        "---\ntitle: {name}\nfor: [{ext}]\n---\n# {page}\n{head}\n|---|---|\n| {code} | {rest} |\n"
    )
}

/// Klasördeki notlar. Projeden gelen dosyalar yalnızca metin olarak gösterilir.
fn read(dir: &Path, lang: usize) -> Vec<Note> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .filter(|p| p.metadata().is_ok_and(|m| m.is_file() && m.len() < 256 << 10))
        .collect();
    files.sort();
    files.truncate(200);
    let one = |p: PathBuf| {
        let id = p.file_stem()?.to_string_lossy().into_owned();
        let n = parse(&id, &std::fs::read_to_string(&p).ok()?, lang);
        Some(Note { path: Some(p), ..n })
    };
    files.into_iter().filter_map(one).collect()
}

/// Bütün notlar. Aynı adı taşıyanlardan projeninki, sonra kullanıcınınki öne geçer.
pub fn all(root: Option<&Path>, lang: usize) -> Vec<Note> {
    let mut v: Vec<Note> = OWN.iter().map(|(id, t)| parse(id, t, lang)).collect();
    let own = root.map(|r| read(&r.join(".yont/notes"), lang)).unwrap_or_default();
    for mut n in read(&dir(), lang).into_iter().chain(own) {
        // Baştan yazılan not, bilgi satırları silinmişse yerine geçtiğininkini kullanır.
        if let Some(i) = v.iter().position(|x| x.id == n.id) {
            let old = v.remove(i);
            if n.langs.is_empty() && n.libraries.is_empty() {
                (n.langs, n.libraries) = (old.langs, old.libraries);
            }
        }
        v.push(n);
    }
    v.retain(|n| !n.pages.is_empty());
    v
}

/// Gömülü notun arayüz dilindeki düz Markdown'ı; düzenlenmek üzere kopyalanır.
pub fn text(id: &str, lang: usize) -> Option<String> {
    let t = OWN.iter().find(|n| n.0 == id)?.1;
    Some(t.lines().map(|l| pick(l, lang) + "\n").collect())
}

/// Metnin içe aktarma satırları.
fn imports(text: &str) -> Vec<String> {
    let start = [
        "import ",
        "from ",
        "#include",
        "# include",
        "use ",
        "using ",
        "extern crate ",
        "extends ",
        "require",
        "source ",
        ". ",
    ];
    let hit = |l: &&str| start.iter().any(|s| l.starts_with(s)) || l.contains("require(");
    text.lines().take(400).map(str::trim).filter(hit).map(str::to_lowercase).collect()
}

/// Satırda sözcük bir bütün olarak geçiyor.
fn has_word(line: &str, w: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(w).any(|(i, _)| {
        !line[..i].chars().next_back().is_some_and(part)
            && !line[i + w.len()..].chars().next().is_some_and(part)
    })
}

/// Dosyanın projesinde yazan dil sürümü; yazmıyorsa `None`. Python'unki yorumlayıcıdan okunur.
pub fn project_version(lang: &str, file: &Path) -> Option<String> {
    let find = |name: &str| {
        let dirs = file.ancestors().skip(1).take(8);
        dirs.map(|d| d.join(name))
            .find(|p| p.is_file())
            .and_then(|p| std::fs::read_to_string(p).ok())
    };
    let first = |text: &str, rule: &str| {
        let r = regex::Regex::new(rule).ok()?;
        r.captures(text).map(|c| c[1].to_string())
    };
    match lang {
        "minecraft" => crate::mods::version(file),
        "java" => crate::java::language(file),
        "rust" => first(&find("Cargo.toml")?, r#"(?m)^\s*rust-version\s*=\s*"([\d.]+)""#),
        "go" => first(&find("go.mod")?, r"(?m)^go\s+([\d.]+)"),
        "php" => first(&find("composer.json")?, r#""php"\s*:\s*"[^\d"]*(\d+(?:\.\d+)?)"#),
        "ruby" => find(".ruby-version")
            .and_then(|t| first(&t, r"^\s*(?:ruby-)?(\d+\.\d+)"))
            .or_else(|| first(&find("Gemfile")?, r#"(?m)^\s*ruby\s*\(?\s*['"][^\d'"]*(\d+\.\d+)"#)),
        "zig" => first(&find("build.zig.zon")?, r#"\.minimum_zig_version\s*=\s*"(\d+\.\d+)"#),
        "godot" => {
            first(&find("project.godot")?, r#"config/features=PackedStringArray\("(\d+\.\d+)"#)
        }
        "c++" => {
            let t = find("CMakeLists.txt").or_else(|| find("Makefile"))?;
            let v = first(&t, r"CMAKE_CXX_STANDARD\s+(\d+)")
                .or_else(|| first(&t, r"-std=(?:c|gnu)\+\+(\d+)"));
            v.map(|v| format!("C++{v}"))
        }
        "c" => {
            let t = find("CMakeLists.txt").or_else(|| find("Makefile"))?;
            let v = first(&t, r"CMAKE_C_STANDARD\s+(\d+)")
                .or_else(|| first(&t, r"-std=(?:c|gnu)(\d+)"));
            v.map(|v| format!("C{v}"))
        }
        "c#" => {
            let near = file.ancestors().skip(1).take(8).find_map(|d| {
                let all = std::fs::read_dir(d).ok()?.flatten().map(|e| e.path());
                let mut own = all.filter(|p| p.extension().is_some_and(|e| e == "csproj"));
                own.next().and_then(|p| std::fs::read_to_string(p).ok())
            })?;
            if let Some(v) = first(&near, r"<LangVersion>\s*(\d+(?:\.\d+)?)") {
                return Some(v);
            }
            // .NET 5'ten beri dilin sürümü çatınınkinden dört fazladır.
            let net: u32 = first(&near, r"<TargetFrameworks?>[^<]*?net(\d+)\.\d")?.parse().ok()?;
            (net >= 5).then(|| (net + 4).to_string())
        }
        _ => None,
    }
}

/// Dosyaya uyan notlar: önce dilin, sonra içe aktardığı kütüphanelerin.
pub fn matching(all: Vec<Note>, keys: &[String], text: &str) -> Vec<Note> {
    let lines = imports(text);
    let lang = |n: &Note| n.libraries.is_empty() && n.langs.iter().any(|l| keys.contains(l));
    // Kütüphane notu dil de belirtmişse yalnızca o dilde eklenir.
    let library = |n: &Note| {
        (n.langs.is_empty() || n.langs.iter().any(|l| keys.contains(l)))
            && n.libraries.iter().any(|w| lines.iter().any(|l| has_word(l, w)))
    };
    let (mut first, rest): (Vec<Note>, Vec<Note>) = all.into_iter().partition(lang);
    first.extend(rest.into_iter().filter(library));
    first
}

impl Row {
    /// Satırın düz yazısı.
    pub fn text(&self) -> String {
        match self {
            Row::Head(t) | Row::Text(t, _) => t.replace('`', ""),
            Row::Names(c) | Row::Cells(c, _) => c.join("  ").replace('`', ""),
        }
    }

    /// Satırın geçerli olduğu sürümler.
    pub fn span(&self) -> Option<&Span> {
        match self {
            Row::Cells(_, s) | Row::Text(_, s) => Some(s),
            _ => None,
        }
    }

    /// Kopyalanacak kod: ilk ters tırnaklı parça, yoksa ilk hücre ya da satırın kendisi.
    pub fn code(&self) -> String {
        let all = match self {
            Row::Head(t) | Row::Text(t, _) => t.clone(),
            Row::Names(c) | Row::Cells(c, _) => c.join(" "),
        };
        if let Some(c) = all.split('`').nth(1).filter(|c| !c.is_empty()) {
            return c.into();
        }
        match self {
            Row::Names(c) | Row::Cells(c, _) => c.first().cloned().unwrap_or_default(),
            _ => all,
        }
    }

    /// Seçilebilir satır; başlıklar atlanır.
    pub fn selectable(&self) -> bool {
        matches!(self, Row::Cells(..) | Row::Text(..))
    }

    /// Sözcük satırda geçiyor: 2 ilk hücrelerdeki kodda, 1 başka bir yerinde, 0 yok.
    fn rank(&self, w: &str) -> u8 {
        let own = |c: char| !(c.is_alphanumeric() || c == '_');
        let hit = |t: &str| {
            t.split(own).any(|x| x.eq_ignore_ascii_case(w))
                || t.split_whitespace().any(|x| in_range(x, w))
        };
        match self {
            Row::Cells(c, _) if c.first().is_some_and(|c| hit(c)) => 3,
            Row::Cells(c, _) if c.iter().take(4).any(|c| hit(c)) => 2,
            Row::Cells(..) | Row::Text(..) if hit(&self.text()) => 1,
            _ => 0,
        }
    }
}

/// `t0–t2` ve `$a0–$a3` gibi bir aralık sözcüğü kapsıyor: `t1`.
fn in_range(range: &str, w: &str) -> bool {
    let split = |s: &str| -> Option<(String, u32)> {
        let s = s.trim_start_matches(['$', '`', '%']).trim_end_matches('`').to_lowercase();
        let n = s.find(|c: char| c.is_ascii_digit())?;
        Some((s[..n].into(), s[n..].parse().ok()?))
    };
    let Some((a, b)) = range.split_once('–') else { return false };
    let (Some(a), Some(b), Some(w)) = (split(a), split(b), split(w)) else { return false };
    // `xmm0–7` gibi kısa yazımda ikinci harfler yazılmaz.
    !a.0.is_empty() && w.0 == a.0 && (b.0 == a.0 || b.0.is_empty()) && (a.1..=b.1).contains(&w.1)
}

/// Her dosyada geçen, aranan şey sayılmayan sözcükler.
const COMMON: &[&str] = &[
    "fn", "for", "if", "def", "import", "from", "let", "var", "const", "class", "int", "return",
    "in", "function", "public", "static", "void", "using", "use", "pub", "async", "func",
    "package", "a", "include", "extends", "section", "global", "main", "text", "data", "x", "i",
    "s", "v", "n", "f",
];

/// Sözcüğün en iyi geçtiği yer: sayfanın ve satırın sırası.
pub fn locate(pages: &[(String, Page)], word: &str) -> Option<(usize, usize)> {
    if COMMON.contains(&word) {
        return None;
    }
    let mut best = (0, (0, 0));
    for (i, (_, p)) in pages.iter().enumerate() {
        for (j, r) in p.rows.iter().enumerate() {
            let n = r.rank(word);
            if n > best.0 {
                best = (n, (i, j));
            }
        }
    }
    (best.0 > 0).then_some(best.1)
}

/// Satırların en genişi, sürüm etiketiyle birlikte.
pub fn row_width(rows: &[Row]) -> usize {
    use unicode_width::UnicodeWidthStr;
    let one = |(r, w): (&Row, Vec<usize>)| {
        let tag = r.span().map_or(0, |s| s.label().width());
        let body = match r {
            Row::Cells(c, _) => {
                let last = c.iter().rposition(|x| !x.is_empty()).unwrap_or(0);
                let at = |i: usize| c[i].replace('`', "").width();
                (0..last).map(|i| at(i).max(w[i]) + 2).sum::<usize>() + at(last)
            }
            _ => r.text().width(),
        };
        body + if tag > 0 { tag + 1 } else { 0 }
    };
    rows.iter().zip(widths(rows)).map(one).max().unwrap_or(0)
}

/// Hizayı belirleyen en geniş hücre; daha uzunu yalnızca kendi satırını iter.
const MAX_COLUMN: usize = 30;

/// Sayfanın sütun genişlikleri. Bir tablonun satırları aynı hizayı kullanır.
pub fn widths(rows: &[Row]) -> Vec<Vec<usize>> {
    use unicode_width::UnicodeWidthStr;
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    let mut i = 0;
    while i < rows.len() {
        let end = rows[i..]
            .iter()
            .enumerate()
            .position(|(n, r)| {
                // Yeni sütun adları yeni tablo demektir.
                !matches!(r, Row::Cells(..)) && (n > 0 || !matches!(r, Row::Names(_)))
            })
            .map_or(rows.len(), |n| i + n);
        let mut w: Vec<usize> = Vec::new();
        for r in &rows[i..end] {
            if let Row::Names(c) | Row::Cells(c, _) = r {
                for (k, x) in c.iter().enumerate() {
                    let n = x.replace('`', "").width();
                    let n = if n > MAX_COLUMN { 0 } else { n };
                    if k == w.len() {
                        w.push(n);
                    } else {
                        w[k] = w[k].max(n);
                    }
                }
            }
        }
        for o in &mut out[i..end] {
            o.clone_from(&w);
        }
        i = end.max(i + 1);
    }
    out
}

#[cfg(test)]
#[path = "notes/tests.rs"]
mod tests;
