//! Bağlam grafı: dosyalar, semboller ve aralarındaki bağlar. Çıkarma satır kurallarıyla yapılır;
//! ad eşleşmesi ve birlikte değişme "tahmin" olarak işaretlenir.

use crate::markdown::{self, Target};
use crate::{Msg, Tx, config, git};
use crate::{f, s};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, OnceLock};

/// Dosyadaki bir tanım.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    /// Adı.
    pub name: Box<str>,
    /// Satırı.
    pub line: u32,
    /// Tanım satırının kısaltılmış metni.
    pub sig: Box<str>,
}

/// Bir dosyadan çıkarılan bilgiler.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    /// Tanımlar.
    pub symbols: Vec<Symbol>,
    /// İçe aktarılanlar ve satırları.
    imports: Vec<(String, usize)>,
    /// Java/Kotlin paketi veya C# ad alanı.
    package: Option<String>,
    /// Dosyada geçen adların kimlikleri (sıralı).
    idents: Vec<u64>,
}

impl Facts {
    /// Büyürken ayrılan fazlalığı bırakır; on binlerce dosyada yüzlerce MB tutar.
    fn tighten(&mut self) {
        self.symbols.shrink_to_fit();
        self.imports.shrink_to_fit();
        self.idents.shrink_to_fit();
    }
}

/// Tanımları çıkarılabilen diller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Lang {
    /// Rust.
    Rust,
    /// Python.
    Python,
    /// JavaScript ve TypeScript.
    Js,
    /// C ve C++.
    C,
    /// C#.
    CSharp,
    /// Go.
    Go,
    /// Java ve Kotlin.
    Java,
    /// Dart.
    Dart,
    /// GDScript.
    Gd,
    /// PHP.
    Php,
    /// Ruby.
    Ruby,
    /// Zig.
    Zig,
    /// Markdown.
    Md,
}

/// Uzantının dili.
fn lang(path: &str) -> Option<Lang> {
    Some(match path.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "rs" => Lang::Rust,
        "py" | "pyi" => Lang::Python,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte" => Lang::Js,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "ino" => Lang::C,
        "cs" => Lang::CSharp,
        "go" => Lang::Go,
        "java" | "kt" | "kts" => Lang::Java,
        "dart" => Lang::Dart,
        "gd" => Lang::Gd,
        "php" | "phtml" => Lang::Php,
        "rb" | "rake" | "gemspec" => Lang::Ruby,
        "zig" | "zon" => Lang::Zig,
        "md" | "markdown" => Lang::Md,
        _ => return None,
    })
}

/// Bir dilin tarama kuralları.
struct Rules {
    /// Tanım satırlarını bulur.
    symbol: Regex,
    /// İçe aktarmaları bulur.
    import: Regex,
    /// Dosyanın paketini ya da ad alanını bulur.
    package: Option<Regex>,
}

/// Dilin kuralları; ilk kullanımda bir kez derlenir.
fn rules(l: Lang) -> &'static Rules {
    /// Derlenmiş kurallar.
    static R: OnceLock<HashMap<Lang, Rules>> = OnceLock::new();
    &R.get_or_init(|| {
        let r = |s: &str| Regex::new(s).expect("kural");
        let none = r"[^\s\S]";
        [
            (
                Lang::Rust,
                r#"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:default\s+|async\s+|unsafe\s+|const\s+|extern\s+"[^"]*"\s+)*(?:fn|struct|enum|trait|type|union|macro_rules!)\s+(\w+)"#,
                r"^\s*(?:pub(?:\([^)]*\))?\s+)?(use\s+[^;]+|mod\s+\w+)\s*;",
                None,
            ),
            (Lang::Python, r"^\s*(?:async\s+)?(?:def|class)\s+(\w+)", r"^\s*(from\s+[\w.]+\s+import\s+.+|import\s+[\w., ]+)", None),
            (
                Lang::Js,
                r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(?:(?:function\s*\*?|class|interface|enum|type)\s+(\w+)|(?:const|let|var)\s+(\w+)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:\([^)]*\)|\w+)\s*(?::[^=]+)?=>)",
                r#"(?:\bfrom\s*|\brequire\s*\(\s*|\bimport\s*\(?\s*)["']([^"']+)["']"#,
                None,
            ),
            (
                Lang::C,
                r"^(?:(?:typedef\s+)?(?:struct|class|enum(?:\s+class)?|union)\s+(\w+)\s*(?:final\s*)?(?::[^;]*)?\{?\s*$|#define\s+(\w+)|(?:[\w:<>,*&]+\s+)+[*&]*((?:\w+::)*~?\w+)\s*\([^;]*$)",
                r#"^\s*#\s*include\s*"([^"]+)""#,
                None,
            ),
            (
                Lang::CSharp,
                r"^\s*(?:\[[^\]]*\]\s*)?(?:(?:public|private|protected|internal|static|abstract|sealed|partial|virtual|override|async|readonly|unsafe|extern|new)\s+)*(?:(?:class|struct|interface|enum|record)\s+(\w+)|(?:[\w<>\[\],.?]+\s+)(\w+)\s*(?:<[^>]*>)?\([^;]*\)\s*(?:\{|=>|$))",
                r"^\s*(?:global\s+)?using\s+(?:static\s+)?([\w.]+)\s*;",
                Some(r"^\s*namespace\s+([\w.]+)"),
            ),
            (Lang::Go, r"^(?:func\s+(?:\([^)]*\)\s*)?(\w+)|type\s+(\w+))", r#"^\s*(?:import\s+)?(?:[\w.]+\s+)?"([^"\s]+)"\s*$"#, None),
            (
                Lang::Java,
                r"^\s*(?:@\w+(?:\([^)]*\))?\s+)*(?:(?:public|private|protected|internal|static|final|abstract|open|override|suspend|inline|sealed|data|synchronized|default|native|operator|lateinit)\s+)*(?:(?:class|interface|enum(?:\s+class)?|record|object|@interface)\s+(\w+)|fun\s+(?:<[^>]*>\s*)?(?:\w+\.)?(\w+)\s*\(|(?:[\w<>\[\],.?]+\s+)(\w+)\s*\([^;=]*\)\s*(?:throws\s+[\w., ]+)?\{)",
                r"^\s*import\s+(?:static\s+)?([\w.]+(?:\.\*)?)",
                Some(r"^\s*package\s+([\w.]+)"),
            ),
            (
                Lang::Dart,
                r"^\s*(?:(?:abstract|sealed|base|final|mixin)\s+)*(?:(?:class|mixin|enum|extension|typedef)\s+(\w+)|(?:static\s+|external\s+)*(?:[\w<>\[\],.?]+\s+)(\w+)\s*\([^;]*\)\s*(?:async\*?\s*)?(?:\{|=>))",
                r#"^\s*(?:import|export|part)\s+['"]([^'"]+)['"]"#,
                None,
            ),
            (Lang::Gd, r"^\s*(?:static\s+)?(?:func|class|class_name|signal|enum)\s+(\w+)", r#"["'](res://[^"']+)["']"#, None),
            (
                Lang::Php,
                r"^\s*(?:(?:abstract|final|readonly|public|private|protected|static)\s+)*(?:function\s+&?|class\s+|interface\s+|trait\s+|enum\s+)(\w+)",
                r#"^\s*(?:use\s+(?:function\s+|const\s+)?([\w\\]+)|(?:require|include)(?:_once)?\s*\(?\s*(?:__DIR__\s*\.\s*)?['"]([^'"]+)['"])"#,
                Some(r"^\s*namespace\s+([\w\\]+)"),
            ),
            (
                Lang::Ruby,
                r"^\s*(?:(?:private|protected|public|module_function)\s+)?(?:def\s+(?:self\.)?([\w]+[?!=]?)|(?:class|module)\s+([A-Z][\w:]*))",
                r#"^\s*(?:require_relative|require|load)\s*\(?\s*['"]([^'"]+)['"]"#,
                None,
            ),
            (
                Lang::Zig,
                r#"^\s*(?:pub\s+)?(?:(?:export|inline|noinline|extern(?:\s+"[^"]*")?)\s+)*(?:fn\s+(\w+)|const\s+(\w+)\s*=\s*(?:(?:packed|extern)\s+)?(?:struct|enum|union|error|opaque)\b)"#,
                r#"@import\(\s*"([^"]+\.z(?:ig|on))"\s*\)"#,
                None,
            ),
            (Lang::Md, none, none, None),
        ]
        .into_iter()
        .map(|(l, s, i, p)| (l, Rules { symbol: r(s), import: r(i), package: p.map(r) }))
        .collect()
    })[&l]
}

/// Tanım adı sanılmaması gereken sözcükler.
const KEYWORDS: &[&str] = &[
    "if", "for", "while", "switch", "return", "catch", "else", "new", "using", "lock", "foreach",
    "sizeof", "await", "throw", "when", "do",
];

/// Dosya Markdown.
pub fn is_markdown(path: &str) -> bool {
    lang(path) == Some(Lang::Md)
}

/// Yalnızca tanımlar; ad eşleştirmede kullanılan sözcükler çıkarılmaz.
pub fn symbols(path: &str, text: &str) -> Vec<Symbol> {
    parse(path, text, false).symbols
}

/// Dosyanın tanımlarını, bağlantılarını ve kullandığı adları çıkarır.
pub fn extract(path: &str, text: &str) -> Facts {
    parse(path, text, true)
}

/// Metni tarar; `idents` ise geçen adları da toplar.
fn parse(path: &str, text: &str, idents: bool) -> Facts {
    let Some(l) = lang(path) else { return Facts::default() };
    let mut f = Facts::default();
    if l == Lang::Md {
        let code = markdown::code_lines(text.lines());
        for (i, line) in text.lines().enumerate().filter(|(i, _)| !code[*i]) {
            for t in markdown::links(line) {
                match t {
                    Target::Wiki { file, .. } if !file.is_empty() => {
                        f.imports.push((format!("[[{file}"), i))
                    }
                    Target::Path { file, .. } if !file.is_empty() => f.imports.push((file, i)),
                    _ => {}
                }
            }
        }
        f.symbols = markdown::headings(text)
            .into_iter()
            .map(|(n, name, line)| Symbol {
                sig: format!("{} {name}", "#".repeat(n)).into(),
                name: name.into(),
                line: line as u32,
            })
            .collect();
        f.tighten();
        return f;
    }
    let r = rules(l);
    let comment = if matches!(l, Lang::Python | Lang::Gd | Lang::Ruby) { "#" } else { "//" };
    let mut block = false;
    let mut go_import = false;
    let mut pending: Option<(String, usize)> = None;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if block {
            block = !t.contains("*/");
            continue;
        }
        if t.starts_with("/*") && !t.contains("*/") {
            block = true;
            continue;
        }
        if t.is_empty() || t.starts_with(comment) || line.len() > 2000 {
            continue;
        }
        // Rust `use {…}` ve Python `import (…)` birden çok satıra yayılabilir.
        if let Some((s, at)) = &mut pending {
            s.push(' ');
            s.push_str(t);
            let done = if l == Lang::Rust { t.contains(';') } else { t.contains(')') };
            if done || i - *at > 60 {
                let (s, at) = pending.take().unwrap();
                f.imports.push((
                    s.replace(['(', ')'], " ").trim_end_matches(';').trim().to_string(),
                    at,
                ));
            }
            continue;
        }
        if l == Lang::Rust
            && (t.starts_with("use ") || t.starts_with("pub use "))
            && !t.contains(';')
            || l == Lang::Python && t.starts_with("from ") && t.contains('(') && !t.contains(')')
        {
            pending = Some((t.trim_start_matches("pub ").to_string(), i));
            continue;
        }
        if let Some(p) = &r.package
            && f.package.is_none()
            && let Some(c) = p.captures(line)
        {
            f.package = Some(c[1].into());
            continue;
        }
        if l == Lang::Go {
            if t.starts_with("import") {
                go_import = t.contains('(');
            } else if go_import && t.starts_with(')') {
                go_import = false;
                continue;
            }
            if !go_import && !t.starts_with("import") {
                if let Some(c) = r.symbol.captures(line) {
                    push_symbol(&mut f, &c, i, t);
                }
                continue;
            }
        }
        let mut imported = false;
        for c in r.import.captures_iter(line) {
            let mut s = c
                .iter()
                .skip(1)
                .flatten()
                .next()
                .map_or("", |m| m.as_str())
                .replace(['(', ')'], " ")
                .trim()
                .to_string();
            // Dosya içi modüldeki (`mod tests`) `super` dosyanın kendisidir.
            if l == Lang::Rust && line.starts_with([' ', '\t']) && s.starts_with("use super::") {
                s = s.replacen("super", "self", 1);
            }
            f.imports.push((s, i));
            imported = true;
        }
        if !imported && let Some(c) = r.symbol.captures(line) {
            push_symbol(&mut f, &c, i, t);
        }
    }
    if !idents {
        return f;
    }
    let own: HashSet<&str> = f.symbols.iter().map(|s| &*s.name).collect();
    let mut ids: Vec<u64> = words(text)
        .filter(|w| w.len() >= 4 && !own.contains(w))
        .map(|w| config::hash(w.as_bytes()))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    f.idents = ids;
    f.tighten();
    f
}

/// Eşleşen tanımı ekler; anahtar sözcükleri atlar.
fn push_symbol(f: &mut Facts, c: &regex::Captures, line: usize, text: &str) {
    if let Some(m) = c.iter().skip(1).flatten().next() {
        let name = m.as_str();
        if !KEYWORDS.contains(&name) && !text.starts_with("return ") && !text.starts_with("else ") {
            let sig: String =
                text.trim_end().trim_end_matches('{').trim_end().chars().take(160).collect();
            f.symbols.push(Symbol { name: name.into(), line: line as u32, sig: sig.into() });
        }
    }
}

/// Ad olabilecek sözcükler.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty() && !w.starts_with(|c: char| c.is_ascii_digit()))
}

// ---- içe aktarma çözümü ----

/// İçe aktarmaları dosyalara bağlamak için arama tabloları.
struct Index<'a> {
    /// Projedeki dosyalar.
    files: HashSet<&'a str>,
    /// Dosya adından yollara.
    by_name: HashMap<&'a str, Vec<&'a str>>,
    /// Bütün yollar.
    list: Vec<String>,
    /// Paketten dosyalara.
    packages: HashMap<&'a str, Vec<&'a str>>,
    /// Klasörden dosyalara.
    dirs: HashMap<&'a str, Vec<&'a str>>,
}

/// Yolun klasör kısmı.
fn dir_of(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |(d, _)| d)
}

/// Göreli yolu klasöre ekler; `.` ve `..` çözülür.
fn join(dir: &str, r: &str) -> String {
    let mut v: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for p in r.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            p => v.push(p),
        }
    }
    v.join("/")
}

/// `use a::{b, c::{d}}` ifadesini tek tek yollara açar.
fn expand_use(s: &str, prefix: &str, out: &mut Vec<String>) {
    let s = s.trim();
    let (mut depth, mut start) = (0, 0);
    let mut parts = Vec::new();
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    for p in parts.into_iter().map(str::trim).filter(|p| !p.is_empty()) {
        match p.find('{') {
            Some(i) => expand_use(
                p[i + 1..].trim_end().trim_end_matches('}'),
                &format!("{prefix}{}", &p[..i]),
                out,
            ),
            None => out.push(format!("{prefix}{}", p.split(" as ").next().unwrap_or(p).trim())),
        }
    }
}

impl<'a> Index<'a> {
    /// Dosya bilgilerinden tabloları kurar.
    fn new(facts: &'a BTreeMap<String, Arc<Facts>>) -> Self {
        let mut ix = Self {
            files: HashSet::new(),
            by_name: HashMap::new(),
            list: Vec::new(),
            packages: HashMap::new(),
            dirs: HashMap::new(),
        };
        for (p, f) in facts {
            ix.files.insert(p);
            ix.list.push(p.clone());
            ix.by_name.entry(p.rsplit('/').next().unwrap_or(p)).or_default().push(p);
            ix.dirs.entry(dir_of(p)).or_default().push(p);
            if let Some(k) = &f.package {
                ix.packages.entry(k).or_default().push(p);
            }
        }
        ix
    }

    /// Yol projede varsa döndürür.
    fn get(&self, p: &str) -> Option<String> {
        self.files.get(p).map(|s| s.to_string())
    }

    /// Yolun sonuyla eşleşen tek dosya; birden çoksa kaynağa en yakın olan.
    fn suffix(&self, from: &str, want: &str) -> Option<String> {
        let w = want.trim_start_matches("./");
        let near = |p: &str| p.bytes().zip(from.bytes()).take_while(|(a, b)| a == b).count();
        self.by_name
            .get(w.rsplit('/').next()?)?
            .iter()
            .filter(|p| **p == w || p.ends_with(&format!("/{w}")))
            .max_by_key(|p| (near(p), std::cmp::Reverse(p.len())))
            .map(|s| s.to_string())
    }

    /// Rust `use` ve `mod` satırlarının gösterdiği dosyalar.
    fn rust(&self, from: &str, s: &str) -> Vec<String> {
        let d = dir_of(from);
        let stem = from.rsplit('/').next().unwrap_or("").trim_end_matches(".rs");
        let own =
            if matches!(stem, "main" | "lib" | "mod") { d.to_string() } else { join(d, stem) };
        if let Some(m) = s.strip_prefix("mod ") {
            let m = m.trim();
            return [format!("{own}/{m}.rs"), format!("{own}/{m}/mod.rs")]
                .iter()
                .filter_map(|p| self.get(p.trim_start_matches('/')))
                .collect();
        }
        let mut v = Vec::new();
        expand_use(s.trim_start_matches("use ").trim_start_matches("::"), "", &mut v);
        let root = match from.rfind("src/") {
            Some(i) => &from[..i + 3],
            None => d,
        };
        let try_mod = |base: &str, segs: &[&str]| {
            (0..=segs.len()).rev().find_map(|n| {
                let p = join(base, &segs[..n].join("/"));
                let opts = if n == 0 {
                    vec![
                        format!("{p}/mod.rs"),
                        format!("{p}.rs"),
                        format!("{p}/lib.rs"),
                        format!("{p}/main.rs"),
                    ]
                } else {
                    vec![format!("{p}.rs"), format!("{p}/mod.rs")]
                };
                opts.iter().find_map(|p| self.get(p.trim_start_matches('/')))
            })
        };
        v.iter()
            .filter_map(|u| {
                let segs: Vec<&str> = u.split("::").collect();
                match segs[0] {
                    "crate" => try_mod(root, &segs[1..]),
                    "self" => try_mod(&own, &segs[1..]),
                    "super" => {
                        let n = segs.iter().take_while(|s| **s == "super").count();
                        let base = (0..n).fold(own.clone(), |b, _| dir_of(&b).to_string());
                        try_mod(&base, &segs[n..])
                    }
                    "std" | "core" | "alloc" => None,
                    // Çalışma alanındaki başka bir kasa ya da bu kasanın kütüphanesi.
                    c => {
                        let dash = c.replace('_', "-");
                        self.dirs
                            .keys()
                            .filter(|k| k.ends_with("src"))
                            .find(|k| {
                                let name = dir_of(k).rsplit('/').next().unwrap_or("");
                                name == c || name == dash
                            })
                            .and_then(|k| try_mod(k, &segs[1..]))
                    }
                }
            })
            .filter(|p| p != from)
            .collect()
    }

    /// Python `import` satırlarının gösterdiği dosyalar.
    fn python(&self, from: &str, s: &str) -> Vec<String> {
        let mut mods: Vec<(String, Vec<String>)> = Vec::new();
        if let Some(r) = s.strip_prefix("from ") {
            let (m, names) = r.split_once(" import ").unwrap_or((r, ""));
            let names = names
                .split(',')
                .map(|n| n.split(" as ").next().unwrap_or("").trim().to_string())
                .filter(|n| !n.is_empty())
                .collect();
            mods.push((m.trim().into(), names));
        } else if let Some(r) = s.strip_prefix("import ") {
            mods.extend(
                r.split(',')
                    .map(|m| (m.split(" as ").next().unwrap_or("").trim().to_string(), Vec::new())),
            );
        }
        let find = |base: &str| {
            [format!("{base}.py"), format!("{base}/__init__.py"), format!("{base}.pyi")]
                .iter()
                .find_map(|p| self.get(p.trim_start_matches('/')))
        };
        let mut out = Vec::new();
        for (m, names) in mods {
            let dots = m.chars().take_while(|c| *c == '.').count();
            let path = m[dots..].replace('.', "/");
            let bases: Vec<String> = if dots > 0 {
                vec![(1..dots).fold(dir_of(from).to_string(), |b, _| dir_of(&b).to_string())]
            } else {
                // Betikler çoğunlukla kendi klasöründen veya bir üst kökten içe aktarır.
                let mut v = vec![dir_of(from).to_string()];
                while !v.last().unwrap().is_empty() {
                    v.push(dir_of(v.last().unwrap()).to_string());
                }
                v.push("src".into());
                v
            };
            for b in bases {
                let p = join(&b, &path);
                let subs: Vec<String> = names.iter().filter_map(|n| find(&join(&p, n))).collect();
                let hit = if subs.is_empty() { find(&p).into_iter().collect() } else { subs };
                if !hit.is_empty() {
                    out.extend(hit);
                    break;
                }
            }
        }
        out
    }

    /// JavaScript içe aktarmasının gösterdiği dosyalar.
    fn js(&self, from: &str, s: &str) -> Vec<String> {
        let bases = if s.starts_with('.') {
            vec![join(dir_of(from), s)]
        } else if let Some(r) = s.strip_prefix("@/").or_else(|| s.strip_prefix("~/")) {
            let mut d = dir_of(from);
            let mut v = Vec::new();
            loop {
                v.push(join(d, &format!("src/{r}")));
                v.push(join(d, r));
                if d.is_empty() {
                    break v;
                }
                d = dir_of(d);
            }
        } else {
            return Vec::new();
        };
        /// Uzantısız içe aktarmada denenecek ekler.
        const E: &[&str] = &[
            "",
            ".ts",
            ".tsx",
            ".js",
            ".jsx",
            ".mjs",
            ".vue",
            ".svelte",
            ".d.ts",
            ".json",
            "/index.ts",
            "/index.tsx",
            "/index.js",
            "/index.jsx",
        ];
        bases
            .iter()
            .flat_map(|b| {
                // TypeScript ESM kaynakta `.js` yazar, dosya `.ts`'tir.
                let alt = b.strip_suffix(".js").map(String::from);
                std::iter::once(b.clone()).chain(alt)
            })
            .find_map(|b| E.iter().find_map(|e| self.get(&format!("{b}{e}"))))
            .into_iter()
            .collect()
    }

    /// İçe aktarmayı dile göre dosyalara çevirir.
    fn resolve(&self, l: Lang, from: &str, s: &str) -> Vec<String> {
        match l {
            Lang::Rust => self.rust(from, s),
            Lang::Python => self.python(from, s),
            Lang::Js => self.js(from, s),
            Lang::C => self
                .get(&join(dir_of(from), s))
                .or_else(|| self.suffix(from, s))
                .into_iter()
                .collect(),
            Lang::CSharp => self
                .packages
                .get(s)
                .filter(|v| v.len() <= 12)
                .map(|v| v.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default(),
            Lang::Java => {
                if let Some(p) = s.strip_suffix(".*") {
                    return self
                        .packages
                        .get(p)
                        .filter(|v| v.len() <= 12)
                        .map(|v| v.iter().map(|s| s.to_string()).collect())
                        .unwrap_or_default();
                }
                let Some((p, c)) = s.rsplit_once('.') else { return Vec::new() };
                let in_pkg = |p: &str, c: &str| {
                    self.packages
                        .get(p)?
                        .iter()
                        .find(|f| f.rsplit('/').next().and_then(|n| n.split('.').next()) == Some(c))
                        .map(|s| s.to_string())
                };
                in_pkg(p, c)
                    .or_else(|| p.rsplit_once('.').and_then(|(p, c)| in_pkg(p, c)))
                    .into_iter()
                    .collect()
            }
            Lang::Go => {
                let mut p = s;
                loop {
                    if let Some(v) = self.dirs.get(p) {
                        let v: Vec<String> = v
                            .iter()
                            .filter(|f| f.ends_with(".go") && !f.ends_with("_test.go"))
                            .map(|s| s.to_string())
                            .collect();
                        if !v.is_empty() {
                            return v.into_iter().take(12).collect();
                        }
                    }
                    match p.split_once('/') {
                        Some((_, r)) => p = r,
                        None => return Vec::new(),
                    }
                }
            }
            Lang::Dart => {
                if let Some(r) = s.strip_prefix("package:") {
                    let r = r.split_once('/').map_or(r, |(_, r)| r);
                    return self.suffix(from, &format!("lib/{r}")).into_iter().collect();
                }
                if s.contains(':') {
                    Vec::new()
                } else {
                    self.get(&join(dir_of(from), s)).into_iter().collect()
                }
            }
            Lang::Gd => self.suffix(from, s.trim_start_matches("res://")).into_iter().collect(),
            Lang::Zig => self.get(&join(dir_of(from), s)).into_iter().collect(),
            Lang::Ruby => {
                let f = if s.ends_with(".rb") { s.to_string() } else { format!("{s}.rb") };
                // `require` yolu kitaplık klasöründen, `require_relative` dosyanın yanından başlar.
                self.get(&join(dir_of(from), &f))
                    .or_else(|| self.suffix(from, &f))
                    .into_iter()
                    .collect()
            }
            Lang::Php => {
                let near = s.trim_start_matches('/');
                if s.ends_with(".php") {
                    let own = self.get(&join(dir_of(from), near));
                    return own.or_else(|| self.suffix(from, near)).into_iter().collect();
                }
                // Sınıfın adı dosyanın adıdır; ad alanı klasörlere karşılık gelir.
                let Some((p, c)) = s.trim_start_matches('\\').rsplit_once('\\') else {
                    return Vec::new();
                };
                let file = format!("{c}.php");
                let all = self.packages.get(p).into_iter().flatten();
                let mut own = all.filter(|f| f.rsplit('/').next() == Some(file.as_str()));
                own.next().map(|f| f.to_string()).into_iter().collect()
            }
            Lang::Md => {
                let t = match s.strip_prefix("[[") {
                    Some(f) => Target::Wiki { file: f.into(), heading: None },
                    None => Target::Path { file: s.into(), heading: None },
                };
                markdown::resolve(&t, from, &self.list).cloned().into_iter().collect()
            }
        }
    }
}

// ---- graf ----

/// İki dosya arasındaki ilişki.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rel {
    /// İçe aktarır.
    Imports,
    /// Belgede bağlantı verir.
    Links,
    /// Tanımladığı adı kullanır.
    Uses,
    /// Sık sık aynı commit'te değişirler.
    Together,
    /// graphify çıktısından gelen bağ.
    Graphify,
}

/// İki dosya arasındaki bağ.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Bağın çıktığı dosya.
    pub from: Arc<str>,
    /// Bağın gittiği dosya.
    pub to: Arc<str>,
    /// İlişkinin türü.
    pub rel: Rel,
    /// Bağın kurulduğu satır (kaynak dosyada).
    pub line: usize,
    /// Kısa açıklama.
    pub detail: Box<str>,
    /// Kesin değil, tahmin.
    pub guess: bool,
}

/// Bir dosyanın graftaki komşusu.
#[derive(Debug, Clone, PartialEq)]
pub struct Neighbor {
    /// Komşu dosya.
    pub file: String,
    /// Neden bağlı oldukları.
    pub why: String,
    /// Kesin değil, tahmin.
    pub guess: bool,
    /// Komşuda gidilecek satır.
    pub line: usize,
    /// Kullanılan sembol adları.
    pub names: Vec<String>,
    /// Sıralama önceliği.
    rank: (bool, Rel),
}

/// Projedeki dosyaların bağlam grafı.
#[derive(Default)]
pub struct Graph {
    /// Dosyaların bilgileri.
    pub facts: BTreeMap<String, Arc<Facts>>,
    /// Bütün bağlar.
    pub edges: Vec<Edge>,
    /// Dosyadan çıkan bağların sıraları.
    from: HashMap<Arc<str>, Vec<u32>>,
    /// Dosyaya gelen bağların sıraları.
    to: HashMap<Arc<str>, Vec<u32>>,
    /// Okunan graphify çıktısı: `Some(true)` güncel, `Some(false)` eski.
    pub graphify: Option<bool>,
}

impl Graph {
    /// Dosya bilgileri, ortak commitler ve ek bağlardan grafı kurar.
    pub fn build(
        facts: BTreeMap<String, Arc<Facts>>,
        together: &[(String, String, u32)],
        extra: &[Edge],
    ) -> Self {
        let mut edges: Vec<Edge> = Vec::new();
        // Aynı dosya adı bütün bağlarda tek kopyadır.
        let mut names: HashMap<String, Arc<str>> = HashMap::new();
        let mut name = |s: &str| match names.get(s) {
            Some(n) => n.clone(),
            None => {
                let n: Arc<str> = s.into();
                names.insert(s.into(), n.clone());
                n
            }
        };
        {
            let ix = Index::new(&facts);
            for (p, f) in &facts {
                let Some(l) = lang(p) else { continue };
                let mut seen = HashSet::new();
                for (s, line) in &f.imports {
                    for to in ix.resolve(l, p, s) {
                        if to != *p && seen.insert(to.clone()) {
                            let rel = if l == Lang::Md { Rel::Links } else { Rel::Imports };
                            edges.push(Edge {
                                from: name(p),
                                to: name(&to),
                                rel,
                                line: *line,
                                detail: "".into(),
                                guess: false,
                            });
                        }
                    }
                }
            }
            let imported: HashSet<(Arc<str>, Arc<str>)> =
                edges.iter().map(|e| (e.from.clone(), e.to.clone())).collect();
            // Ad eşleşmesi yalnızca projede tek tanımı olan adlar için kurulur. `push`, `mode` gibi
            // sıradan adlar rastlantı olabilir; onlar için ayrıca içe aktarma bağı aranır.
            let distinct = |n: &str| {
                n.chars().count() >= 9
                    || n.trim_matches('_').contains('_')
                    || n.chars().skip(1).any(char::is_uppercase)
            };
            let mut defs: HashMap<u64, Option<(&str, &Symbol)>> = HashMap::new();
            for (p, f) in facts.iter().filter(|(p, _)| !p.ends_with(".md")) {
                for s in f.symbols.iter().filter(|s| s.name.len() >= 4) {
                    defs.entry(config::hash(s.name.as_bytes()))
                        .and_modify(|e| *e = None)
                        .or_insert(Some((p, s)));
                }
            }
            let family = |l| match l {
                Some(Lang::Js) => 1,
                Some(Lang::Java) => 2,
                Some(x) => 10 + x as i32,
                None => 0,
            };
            for (p, f) in &facts {
                for id in &f.idents {
                    if let Some(Some((to, s))) = defs.get(id)
                        && *to != p
                        && family(lang(to)) == family(lang(p))
                        && (distinct(&s.name) || imported.contains(&(name(p), name(to))))
                    {
                        edges.push(Edge {
                            from: name(p),
                            to: name(to),
                            rel: Rel::Uses,
                            line: s.line as usize,
                            detail: s.name.clone(),
                            guess: true,
                        });
                    }
                }
            }
        }
        for (a, b, n) in together {
            if facts.contains_key(a) && facts.contains_key(b) {
                edges.push(Edge {
                    from: name(a),
                    to: name(b),
                    rel: Rel::Together,
                    line: 0,
                    detail: format!("{n} commit").into(),
                    guess: true,
                });
            }
        }
        edges.extend(
            extra
                .iter()
                .filter(|e| facts.contains_key(&*e.from) && facts.contains_key(&*e.to))
                .cloned(),
        );
        edges.shrink_to_fit();
        let (mut from, mut to) =
            (HashMap::<Arc<str>, Vec<u32>>::new(), HashMap::<Arc<str>, Vec<u32>>::new());
        for (i, e) in edges.iter().enumerate() {
            from.entry(e.from.clone()).or_default().push(i as u32);
            to.entry(e.to.clone()).or_default().push(i as u32);
        }
        Self { facts, edges, from, to, graphify: None }
    }

    /// (bu dosyayı kullananlar, bu dosyanın kullandıkları). Birlikte değişme yönsüzdür, ikinci listededir.
    pub fn neighbors(&self, file: &str) -> (Vec<Neighbor>, Vec<Neighbor>) {
        let empty = Vec::new();
        let ins = self.to.get(file).unwrap_or(&empty);
        let outs = self.from.get(file).unwrap_or(&empty);
        let group = |edges: Vec<(&Edge, &str)>| {
            let mut m: BTreeMap<&str, Vec<&Edge>> = BTreeMap::new();
            for (e, other) in edges {
                m.entry(other).or_default().push(e);
            }
            let mut v: Vec<Neighbor> = m
                .into_iter()
                .map(|(f, mut es)| {
                    es.sort_by_key(|e| (e.guess, e.rel));
                    let names: Vec<String> = es
                        .iter()
                        .filter(|e| e.rel == Rel::Uses)
                        .map(|e| e.detail.to_string())
                        .collect();
                    let mut why: Vec<String> = Vec::new();
                    for e in &es {
                        let w = match e.rel {
                            Rel::Imports => s!("içe aktarır", "imports").to_string(),
                            Rel::Links => s!("bağlantı verir", "links to").into(),
                            Rel::Uses if names.len() > 3 => f!(
                                "{} ve {} ad daha",
                                "{} and {} more names",
                                names[..2].join(", "),
                                names.len() - 2
                            ),
                            Rel::Uses => names.join(", "),
                            Rel::Together => {
                                f!("birlikte değişir ({})", "changes together ({})", e.detail)
                            }
                            Rel::Graphify => format!("graphify: {}", e.detail),
                        };
                        if !why.contains(&w) && why.len() < 3 {
                            why.push(w);
                        }
                    }
                    let line = es[0].line;
                    Neighbor {
                        file: f.into(),
                        why: why.join(" · "),
                        guess: es.iter().all(|e| e.guess),
                        line,
                        names,
                        rank: (es[0].guess, es[0].rel),
                    }
                })
                .collect();
            v.sort_by(|a, b| {
                a.rank
                    .cmp(&b.rank)
                    .then(b.names.len().cmp(&a.names.len()))
                    .then(a.file.cmp(&b.file))
            });
            v
        };
        let e = |i: &u32| &self.edges[*i as usize];
        let incoming = group(
            ins.iter().map(e).filter(|e| e.rel != Rel::Together).map(|e| (e, &*e.from)).collect(),
        );
        let outgoing = group(
            outs.iter()
                .map(e)
                .map(|e| (e, &*e.to))
                .chain(ins.iter().map(e).filter(|e| e.rel == Rel::Together).map(|e| (e, &*e.from)))
                .collect(),
        );
        (incoming, outgoing)
    }

    /// En çok komşusu olan dosyalar.
    pub fn hubs(&self, n: usize) -> Vec<(String, usize)> {
        let mut m: HashMap<&str, HashSet<&str>> = HashMap::new();
        for e in self.edges.iter().filter(|e| e.rel != Rel::Together) {
            m.entry(&e.from).or_default().insert(&e.to);
            m.entry(&e.to).or_default().insert(&e.from);
        }
        let mut v: Vec<_> = m.into_iter().map(|(f, s)| (f.to_string(), s.len())).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }

    /// AI'a verilecek Markdown bağlamı. `budget` yaklaşık token sayısıdır (4 karakter ≈ 1 token).
    pub fn context(&self, file: &str, budget: usize) -> String {
        let max = budget * 4;
        let mut s = f!("# Bağlam: {file}\n", "# Context: {file}\n"; file);
        let mut left = 0;
        let mut size = s.chars().count();
        let tail = 60;
        let mut push = |s: &mut String, block: String| {
            let n = block.chars().count();
            if size + n + tail <= max {
                s.push_str(&block);
                size += n;
                true
            } else {
                false
            }
        };
        let sigs = |f: &Facts, only: Option<&[String]>, max: usize| -> String {
            f.symbols
                .iter()
                .filter(|s| only.is_none_or(|o| o.iter().any(|n| **n == *s.name)))
                .take(max)
                .map(|s| {
                    f!(
                        "- satır {}: `{}`\n",
                        "- line {}: `{}`\n",
                        s.line + 1,
                        s.sig.replace('`', "'")
                    )
                })
                .collect()
        };
        if let Some(f) = self.facts.get(file).filter(|f| !f.symbols.is_empty()) {
            push(
                &mut s,
                s!("\n## Bu dosyadaki tanımlar\n", "\n## Definitions in this file\n").into(),
            );
            for l in sigs(f, None, 200).split_inclusive('\n') {
                if !push(&mut s, l.into()) {
                    break;
                }
            }
        }
        let (ins, outs) = self.neighbors(file);
        for (title, v, used) in [
            (s!("Bu dosyanın kullandıkları", "Used by this file"), outs, true),
            (s!("Bu dosyayı kullananlar", "Files that use this file"), ins, false),
        ] {
            if v.is_empty() || !push(&mut s, format!("\n## {title}\n")) {
                left += v.len();
                continue;
            }
            for n in v {
                let mut b = f!(
                    "\n### {}{}\nNeden: {}\n",
                    "\n### {}{}\nWhy: {}\n",
                    n.file,
                    if n.guess { s!(" (tahmin)", " (guess)") } else { "" },
                    n.why
                );
                if used && let Some(f) = self.facts.get(&n.file) {
                    b += &if n.names.is_empty() {
                        sigs(f, None, 12)
                    } else {
                        sigs(f, Some(&n.names), 12)
                    };
                }
                if !push(&mut s, b) {
                    left += 1;
                }
            }
        }
        if left > 0 {
            s.push_str(&f!(
                "\n_{left} komşu boyut sınırına sığmadı._\n",
                "\n_{left} neighbors did not fit the size limit._\n"; left));
        }
        s
    }
}

/// Metnin yaklaşık token sayısı.
pub fn tokens(s: &str) -> usize {
    s.chars().count().div_ceil(4)
}

/// Gizli bilgi taşıyabilen dosyalar grafa ve bağlama hiç girmez.
fn secret(p: &str) -> bool {
    let n = p.rsplit('/').next().unwrap_or(p);
    n.starts_with(".env")
        || n.ends_with(".pem")
        || n.ends_with(".key")
        || n == "id_rsa"
        || n == "id_ed25519"
}

/// `graphify-out/graph.json` bağlarını dosya düzeyinde okur. Dönen commit, çıktının üretildiği sürümdür.
pub fn load_graphify(path: &Path) -> Option<(Vec<Edge>, Option<String>)> {
    /// graphify düğümü.
    #[derive(Deserialize)]
    struct N {
        /// Düğümün kimliği.
        id: String,
        /// Görünen ad.
        #[serde(default)]
        label: String,
        /// Tanımın bulunduğu dosya.
        #[serde(default)]
        source_file: Option<String>,
    }
    /// graphify bağı.
    #[derive(Deserialize)]
    struct L {
        /// Bağın çıktığı düğüm.
        source: String,
        /// Bağın gittiği düğüm.
        target: String,
        /// İlişkinin adı.
        #[serde(default)]
        relation: String,
        /// Kesin mi, çıkarım mı.
        #[serde(default)]
        confidence: String,
        /// İlişkinin görüldüğü satır.
        #[serde(default)]
        source_location: Option<String>,
    }
    /// graphify dosyasının tamamı.
    #[derive(Deserialize)]
    struct G {
        /// Düğümler.
        nodes: Vec<N>,
        /// Bağlar.
        #[serde(alias = "edges")]
        links: Vec<L>,
        /// Grafın kurulduğu commit.
        #[serde(default)]
        built_at_commit: Option<String>,
    }
    let g: G = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let by: HashMap<&str, &N> = g.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut seen = HashSet::new();
    let edges = g
        .links
        .iter()
        .filter_map(|l| {
            let (a, b) = (by.get(l.source.as_str())?, by.get(l.target.as_str())?);
            let (fa, fb) = (
                a.source_file.as_ref()?.replace('\\', "/"),
                b.source_file.as_ref()?.replace('\\', "/"),
            );
            if fa == fb || !seen.insert((fa.clone(), fb.clone(), l.relation.clone())) {
                return None;
            }
            let line = l
                .source_location
                .as_deref()
                .and_then(|s| s.trim_start_matches('L').split('-').next()?.parse::<usize>().ok())
                .unwrap_or(1);
            let guess = l.confidence != "EXTRACTED";
            let tag =
                if guess { format!(" [{}]", l.confidence.to_lowercase()) } else { String::new() };
            Some(Edge {
                from: fa.into(),
                to: fb.into(),
                rel: Rel::Graphify,
                line: line.saturating_sub(1),
                detail: format!("{} → {}{tag}", a.label, b.label).into(),
                guess,
            })
        })
        .collect();
    Some((edges, g.built_at_commit))
}

// ---- işçi ----

/// Graf iş parçacığına gönderilen komutlar.
pub enum Cmd {
    /// Projedeki dosyaların yeni listesi.
    Files(Arc<Vec<String>>),
    /// Değişen dosyalar.
    Changed(Vec<String>),
    /// graphify çıktısını yeniden oku.
    Reload,
}

/// Önbellek biçiminin sürümü; değişince eskisi atılır.
const CACHE_VERSION: u32 = 2;

/// Dosya bilgilerinin diskteki önbelleği.
#[derive(Default, Serialize, Deserialize)]
struct Cache {
    /// Biçim sürümü.
    version: u32,
    /// Yola göre damga ve bilgiler.
    files: BTreeMap<String, (u64, Arc<Facts>)>,
}

/// Dosyanın değişip değişmediğini anlatan damga; büyük dosyada yoktur.
fn stamp(p: &Path) -> Option<u64> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64;
    (m.len() <= 2 << 20).then_some(t ^ m.len().rotate_left(40))
}

/// Bir aydır açılmamış projelerin önbelleğini siler; kullanılanın tarihini yeniler.
fn clean_cache(used: &Path) {
    let now = std::time::SystemTime::now();
    if let Ok(f) = std::fs::File::options().append(true).open(used) {
        let _ = f.set_modified(now);
    }
    let old = std::time::Duration::from_secs(30 * 86400);
    for e in used.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        let age =
            e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok());
        if e.path().extension().is_some_and(|x| x == "json") && age.is_some_and(|a| a > old) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Grafı kuran ve güncel tutan iş parçacığını başlatır.
pub fn spawn(root: PathBuf, out: Tx) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    std::thread::Builder::new()
        .name("graph".into())
        .spawn(move || {
            let file = config::cache_dir()
                .join("graph")
                .join(format!("{:016x}.json", config::hash(root.as_os_str().as_encoded_bytes())));
            let mut cache: Cache = std::fs::read(&file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .filter(|c: &Cache| c.version == CACHE_VERSION)
                .unwrap_or_default();
            cache.version = CACHE_VERSION;
            for (_, f) in cache.files.values_mut() {
                Arc::get_mut(f).expect("yeni okundu").tighten();
            }
            clean_cache(&file);
            let mut files: Arc<Vec<String>> = Arc::default();
            let mut together: Option<Vec<(String, String, u32)>> = None;
            let mut extra: Option<(Vec<Edge>, Option<String>)> = None;
            while let Ok(first) = rx.recv() {
                let (mut dirty, mut reload) = (false, false);
                let mut batch = vec![first];
                std::thread::sleep(std::time::Duration::from_millis(150));
                batch.extend(rx.try_iter());
                for c in batch {
                    match c {
                        Cmd::Files(f) => {
                            dirty |= files != f;
                            files = f;
                        }
                        Cmd::Changed(v) => {
                            for p in v {
                                reload |= p == "graphify-out/graph.json";
                                dirty |= cache.files.remove(&p).is_some() || lang(&p).is_some();
                            }
                        }
                        Cmd::Reload => reload = true,
                    }
                }
                if together.is_none() || reload {
                    // Depo projenin üstündeyse yollar köke göre çevrilir.
                    let top = git::top(&root).ok();
                    together = Some(
                        top.map(|t| {
                            let pre = crate::project::rel(&t, &root);
                            let cut = |s: String| {
                                if pre.is_empty() || Path::new(&pre).is_absolute() {
                                    Some(s)
                                } else {
                                    s.strip_prefix(&format!("{pre}/")).map(String::from)
                                }
                            };
                            git::cochanges(&t)
                                .into_iter()
                                .filter_map(|(a, b, n)| Some((cut(a)?, cut(b)?, n)))
                                .collect()
                        })
                        .unwrap_or_default(),
                    );
                    extra = load_graphify(&root.join("graphify-out/graph.json"));
                    dirty = true;
                }
                if !dirty {
                    continue;
                }
                let mut facts = BTreeMap::new();
                let none = Arc::new(Facts::default());
                let mut fresh = 0;
                for f in files.iter().filter(|f| !secret(f)) {
                    if lang(f).is_none() {
                        facts.insert(f.clone(), none.clone());
                        continue;
                    }
                    let p = root.join(f);
                    let Some(st) = stamp(&p) else { continue };
                    let hit = cache.files.get(f).filter(|(s, _)| *s == st).map(|(_, x)| x.clone());
                    let v = hit.unwrap_or_else(|| {
                        fresh += 1;
                        let v = std::fs::read(&p)
                            .map(|b| Arc::new(extract(f, &String::from_utf8_lossy(&b))))
                            .unwrap_or_default();
                        cache.files.insert(f.clone(), (st, v.clone()));
                        v
                    });
                    facts.insert(f.clone(), v);
                }
                cache.files.retain(|k, _| facts.contains_key(k));
                if fresh > 0 && !config::private() {
                    let _ = config::write_atomic_with(&file, |w| {
                        serde_json::to_writer(w, &cache).map_err(Into::into)
                    });
                }
                let mut g = Graph::build(
                    facts,
                    together.as_deref().unwrap_or(&[]),
                    extra.as_ref().map_or(&[], |e| &e.0),
                );
                g.graphify = extra.as_ref().map(|(_, c)| {
                    let head = std::process::Command::new("git")
                        .arg("-C")
                        .arg(&root)
                        .args(["rev-parse", "HEAD"])
                        .output()
                        .ok();
                    let head = head
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        .unwrap_or_default();
                    c.as_deref().is_some_and(|c| !head.is_empty() && head.starts_with(c))
                });
                if out.send(Msg::Graph(Arc::new(g))).is_err() {
                    return;
                }
                // Kurarken kullanılan geçici bellek sisteme geri verilir.
                #[cfg(all(target_os = "linux", target_env = "gnu"))]
                // SAFETY: malloc_trim her iş parçacığından çağrılabilir.
                unsafe {
                    libc::malloc_trim(0);
                }
            }
        })
        .expect("iş parçacığı");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verilen dosyalardan graf kurar.
    fn graph(files: &[(&str, &str)]) -> Graph {
        Graph::build(
            files.iter().map(|(p, t)| (p.to_string(), Arc::new(extract(p, t)))).collect(),
            &[],
            &[],
        )
    }
    /// Dosyanın içe aktardığı ve bağlantı verdiği dosyalar.
    fn imports(g: &Graph, f: &str) -> Vec<String> {
        let mut v: Vec<_> = g
            .edges
            .iter()
            .filter(|e| *e.from == *f && matches!(e.rel, Rel::Imports | Rel::Links))
            .map(|e| e.to.to_string())
            .collect();
        v.sort();
        v
    }
    /// Dosyadaki tanımların adları.
    fn names(g: &Graph, f: &str) -> Vec<String> {
        g.facts[f].symbols.iter().map(|s| s.name.to_string()).collect()
    }

    /// Dokuz dilde tanımlar ve içe aktarmalar bulunur.
    #[test]
    fn languages() {
        let g = graph(&[
            (
                "src/main.rs",
                "mod app;\nuse crate::app::{\n    view::Draw,\n    state,\n};\nfn main() {}\n",
            ),
            ("src/app/mod.rs", "pub mod view;\nmod state;\npub(crate) async fn run_app() {}\n"),
            ("src/app/view.rs", "use super::state::St;\npub struct Draw;\n"),
            ("src/app/state.rs", "pub enum St { A }\n"),
            (
                "py/a.py",
                "from .lib import (\n  yardim,\n)\nimport lib.alt as x\nclass Sinif:\n    def yap(self): pass\n",
            ),
            ("py/lib/__init__.py", "def yardim(): pass\n"),
            ("py/lib/alt.py", ""),
            (
                "web/src/a.tsx",
                "import { B } from './b';\nimport C from '@/lib/c';\nexport const Kart = ({x}: P) => null;\nexport default function Ana() {}\n",
            ),
            ("web/src/b.ts", "export class B {}"),
            ("web/src/lib/c/index.ts", "export interface C {}"),
            (
                "c/a.cpp",
                "#include \"inc/a.h\"\n#include <vector>\nint Sinif::topla(int a) {\n  return f(a);\n}\n",
            ),
            ("c/inc/a.h", "class Sinif {\n};\n#define BOY 3\n"),
            (
                "cs/A.cs",
                "using Oyun.Cekirdek;\nnamespace Oyun;\npublic class A : B {\n  public void Vur(int x) {\n  }\n}\n",
            ),
            ("cs/B.cs", "namespace Oyun.Cekirdek {\n  public abstract class B { }\n}\n"),
            (
                "go/main.go",
                "package main\nimport (\n\t\"fmt\"\n\t\"ornek.com/uygulama/go/pkg\"\n)\nfunc (s *S) Kos() {}\ntype S struct {}\n",
            ),
            ("go/pkg/p.go", "package pkg\nfunc Yaz() {}\n"),
            (
                "j/a/Ana.java",
                "package a;\nimport b.Diger;\npublic class Ana {\n  public static void main(String[] args) {\n  }\n}\n",
            ),
            ("j/b/Diger.kt", "package b\ndata class Diger(val x: Int)\nfun yardimci(a: Int) = a\n"),
            (
                "d/lib/a.dart",
                "import 'package:app/src/b.dart';\nclass Widget1 extends W {\n  void build(BuildContext c) {\n  }\n}\n",
            ),
            ("d/lib/src/b.dart", "enum Renk { a }\n"),
            (
                "gd/oyuncu.gd",
                "extends Node\nclass_name Oyuncu\nconst M = preload(\"res://silah.gd\")\nfunc zipla() -> void:\n\tpass\n",
            ),
            ("gd/silah.gd", "signal vurdu\n"),
            (
                "php/src/Ana.php",
                "<?php\nnamespace App;\nuse App\\Model\\Tas;\nrequire_once __DIR__ . '/../yardim.php';\nfinal class Ana {\n    public static function calis(): void {}\n}\n",
            ),
            ("php/src/Model/Tas.php", "<?php\nnamespace App\\Model;\nenum Tas { case A; }\n"),
            ("php/yardim.php", "<?php\nfunction yardim() {}\n"),
            (
                "rb/ana.rb",
                "require_relative 'lib/tas'\nrequire 'ek'\n# def yorum\nclass Ana\n  def self.kes?(a)\n  end\nend\n",
            ),
            ("rb/lib/tas.rb", "module Tas\nend\n"),
            ("rb/lib/ek.rb", ""),
            (
                "zig/ana.zig",
                "const std = @import(\"std\");\nconst t = @import(\"tas.zig\");\npub const Kutu = struct { a: u8 };\npub export fn topla(a: u8) u8 {\n}\n",
            ),
            ("zig/tas.zig", "const Renk = enum { a };\n"),
            ("docs/a.md", "# Baş\nbak [[b]] ve [kod](../src/main.rs)\n```\n[[yok]]\n```\n"),
            ("docs/b.md", "# B\n"),
        ]);
        assert_eq!(
            imports(&g, "src/main.rs"),
            ["src/app/mod.rs", "src/app/state.rs", "src/app/view.rs"]
        );
        assert_eq!(imports(&g, "src/app/view.rs"), ["src/app/state.rs"]);
        assert_eq!(names(&g, "src/app/mod.rs"), ["run_app"]);
        assert_eq!(imports(&g, "py/a.py"), ["py/lib/__init__.py", "py/lib/alt.py"]);
        assert_eq!(names(&g, "py/a.py"), ["Sinif", "yap"]);
        assert_eq!(imports(&g, "web/src/a.tsx"), ["web/src/b.ts", "web/src/lib/c/index.ts"]);
        assert_eq!(names(&g, "web/src/a.tsx"), ["Kart", "Ana"]);
        assert_eq!(imports(&g, "c/a.cpp"), ["c/inc/a.h"]);
        assert_eq!(names(&g, "c/a.cpp"), ["Sinif::topla"]);
        assert_eq!(names(&g, "c/inc/a.h"), ["Sinif", "BOY"]);
        assert_eq!(imports(&g, "cs/A.cs"), ["cs/B.cs"]);
        assert_eq!(names(&g, "cs/A.cs"), ["A", "Vur"]);
        assert_eq!(imports(&g, "go/main.go"), ["go/pkg/p.go"]);
        assert_eq!(names(&g, "go/main.go"), ["Kos", "S"]);
        assert_eq!(imports(&g, "j/a/Ana.java"), ["j/b/Diger.kt"]);
        assert_eq!(names(&g, "j/a/Ana.java"), ["Ana", "main"]);
        assert_eq!(names(&g, "j/b/Diger.kt"), ["Diger", "yardimci"]);
        assert_eq!(imports(&g, "d/lib/a.dart"), ["d/lib/src/b.dart"]);
        assert_eq!(names(&g, "d/lib/a.dart"), ["Widget1", "build"]);
        assert_eq!(imports(&g, "gd/oyuncu.gd"), ["gd/silah.gd"]);
        assert_eq!(names(&g, "gd/oyuncu.gd"), ["Oyuncu", "zipla"]);
        assert_eq!(imports(&g, "php/src/Ana.php"), ["php/src/Model/Tas.php", "php/yardim.php"]);
        assert_eq!(names(&g, "php/src/Ana.php"), ["Ana", "calis"]);
        assert_eq!(imports(&g, "rb/ana.rb"), ["rb/lib/ek.rb", "rb/lib/tas.rb"]);
        assert_eq!(names(&g, "rb/ana.rb"), ["Ana", "kes?"]);
        assert_eq!(imports(&g, "zig/ana.zig"), ["zig/tas.zig"]);
        assert_eq!(names(&g, "zig/ana.zig"), ["Kutu", "topla"]);
        assert_eq!(imports(&g, "docs/a.md"), ["docs/b.md", "src/main.rs"]);
    }

    /// Aynı adı kullanan dosyalar tahminle bağlanır ve bağlama girer.
    #[test]
    fn guess_and_context() {
        let g = graph(&[
            ("a.rs", "fn ana() { hesapla_iki(1); ortak(); topla(); }\n"),
            ("b.rs", "pub fn hesapla_iki(x: i32) -> i32 {\n x }\nfn ortak() {}\n"),
            ("d.rs", "fn topla() {}\n#[cfg(test)]\nmod t {\n    use super::*;\n}\n"),
            ("c.rs", "fn ortak() {}\n"),
        ]);
        let (_, out) = g.neighbors("a.rs");
        assert_eq!(
            (out.len(), out[0].file.as_str(), out[0].guess, out[0].names.as_slice()),
            (1, "b.rs", true, &["hesapla_iki".to_string()][..])
        );
        let c = g.context("a.rs", 4000);
        assert!(
            c.contains("### b.rs (tahmin)")
                && c.contains("- satır 1: `pub fn hesapla_iki(x: i32) -> i32`"),
            "{c}"
        );
        assert!(g.neighbors("b.rs").0[0].file == "a.rs");
        assert_eq!(g.hubs(5)[0].1, 1);
    }

    /// AI bağlamı sınırı aşmaz, gizli dosyaları içermez.
    #[test]
    fn context_respects_budget_and_secrets() {
        let many: Vec<(String, String)> = (0..200)
            .map(|i| {
                (
                    format!("f{i}.rs"),
                    format!("use crate::merkez;\npub fn islev_{i}(a: usize) {{}}\n"),
                )
            })
            .collect();
        let mut v: Vec<(&str, &str)> = many.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        v.push(("merkez.rs", "pub fn orta() {}\n"));
        let g = graph(&v);
        for b in [50, 300, 1000] {
            let c = g.context("merkez.rs", b);
            assert!(tokens(&c) <= b, "{b}: {}", tokens(&c));
            assert!(c.contains("sığmadı"));
        }
        assert!(secret("a/.env.local") && secret(".env") && !secret("env.rs"));
    }

    /// graphify çıktısı okunur.
    #[test]
    fn reads_graphify() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("graph.json");
        std::fs::write(
            &p,
            r#"{"directed":false,"nodes":[{"id":"a","label":"A","source_file":"a.rs"},{"id":"b","label":"B","source_file":"b.rs","source_location":"L3"},{"id":"k","label":"Kavram"}],
            "links":[{"source":"a","target":"b","relation":"calls","confidence":"INFERRED","source_location":"L7"},{"source":"a","target":"k","relation":"x"}],"built_at_commit":"abc"}"#,
        )
        .unwrap();
        let (e, c) = load_graphify(&p).unwrap();
        assert_eq!(c.as_deref(), Some("abc"));
        assert_eq!(
            (e.len(), e[0].line, e[0].guess, &*e[0].detail),
            (1, 6, true, "A → B [inferred]")
        );
        std::fs::write(&p, "{bozuk").unwrap();
        assert!(load_graphify(&p).is_none());
    }
}
