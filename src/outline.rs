//! Açık dosyanın özeti: tanımlar ve başlıklar, dosyadaki sırasıyla.
//!
//! Dil sunucusu varsa onun listesi, yoksa grafın dil kuralları kullanılır; graf kurulmaz, yalnızca bu dosya okunur.

use crate::graph;
use serde_json::Value;

/// Tanımın türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Fonksiyon ya da yöntem.
    Func,
    /// Sınıf, yapı ya da başka bir tür.
    Type,
    /// Sabit seçenekler kümesi.
    Enum,
    /// Arayüz ya da trait.
    Trait,
    /// Modül ya da ad alanı.
    Module,
    /// Sabit ya da değişken.
    Const,
    /// Rust `impl` bloğu gibi, kendi adı olmayan kap.
    Group,
    /// Markdown başlığı ve düzeyi.
    Heading(u8),
}

impl Kind {
    /// Listede türü gösteren harf.
    pub fn letter(self) -> char {
        match self {
            Kind::Func => 'ƒ',
            Kind::Type => 'S',
            Kind::Enum => 'E',
            Kind::Trait => 'T',
            Kind::Module => 'M',
            Kind::Const => 'C',
            Kind::Group => 'I',
            Kind::Heading(_) => '#',
        }
    }
}

/// Özet panelindeki tanım.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Görünen ad.
    pub name: String,
    /// Tanımın türü.
    pub kind: Kind,
    /// Sıfırdan başlar.
    pub line: usize,
    /// İç içe geçme düzeyi.
    pub depth: usize,
}

/// Blok açan satırları tanıyan düzenli ifade.
static BLOCK: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

/// Tanım satırındaki sözcüklerden türü bulur.
fn kind(sig: &str) -> Kind {
    // Parametrelerdeki `struct x *` gibi sözler türü değiştirmesin.
    let head = sig.split('(').next().unwrap_or(sig);
    for w in head.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '#' || c == '!')) {
        return match w {
            "fn" | "func" | "def" | "function" | "fun" => Kind::Func,
            "struct" | "class" | "record" | "object" | "union" | "type" | "typedef"
            | "class_name" | "extension" | "mixin" => Kind::Type,
            "enum" => Kind::Enum,
            "trait" | "interface" => Kind::Trait,
            "mod" | "namespace" | "module" | "package" => Kind::Module,
            "#define" | "signal" => Kind::Const,
            "impl" => Kind::Group,
            _ => continue,
        };
    }
    Kind::Func
}

/// Dil sunucusu olmadan, satır kurallarıyla.
pub fn scan(path: &str, text: &str) -> Vec<Entry> {
    let lines: Vec<&str> = text.lines().collect();
    if crate::asm::is_asm(&crate::document::ext_of(std::path::Path::new(path))) {
        let all = crate::asm::symbols(text).into_iter();
        return all.map(|(name, kind, line)| Entry { name, kind, line, depth: 0 }).collect();
    }
    let mut found: Vec<(String, String, usize)> = graph::symbols(path, text)
        .into_iter()
        .map(|s| (s.name.into(), s.sig.into(), s.line as usize))
        .collect();
    if path.ends_with(".rs") {
        // `impl` ve iç modül graf için tanım değildir ama özette kap görevi görür.
        let re = BLOCK.get_or_init(|| {
            let r =
                r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:(mod\s+\w+)\s*\{|(impl\b[^{;]*))";
            regex::Regex::new(r).expect("kural")
        });
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.len() < 400) {
            if let Some(c) = re.captures(l) {
                let s = c.get(1).or(c.get(2)).map_or("", |m| m.as_str()).trim();
                found.push((s.trim_start_matches("mod ").trim().into(), s.into(), i));
            }
        }
        found.sort_by_key(|f| f.2);
    }
    nest(found, &lines, path)
}

/// Tanımları girintilerine göre iç içe dizer.
fn nest(found: Vec<(String, String, usize)>, lines: &[&str], path: &str) -> Vec<Entry> {
    // Açık kapların girintileri; satır daha soldaysa kap bitmiştir.
    let mut stack: Vec<usize> = Vec::new();
    found
        .into_iter()
        .map(|(name, sig, line)| {
            if let Some(n) =
                sig.strip_prefix('#').map(|r| 1 + r.len() - r.trim_start_matches('#').len())
                && graph::is_markdown(path)
            {
                return Entry { name, kind: Kind::Heading(n as u8), line, depth: n - 1 };
            }
            let indent = lines.get(line).map_or(0, |l| {
                l.chars()
                    .take_while(|c| c.is_whitespace())
                    .map(|c| if c == '\t' { 4 } else { 1 })
                    .sum()
            });
            while stack.last().is_some_and(|i| *i >= indent) {
                stack.pop();
            }
            let depth = stack.len();
            stack.push(indent);
            Entry { name, kind: kind(&sig), line, depth: depth.min(4) }
        })
        .collect()
}

/// Dil paketinin kuralıyla: son dolu grup tanımın adıdır.
pub fn by_rule(rule: &str, text: &str) -> Vec<Entry> {
    let Ok(re) = regex::Regex::new(rule) else { return Vec::new() };
    let found = text.lines().enumerate().filter(|(_, l)| l.len() < 2000).filter_map(|(i, l)| {
        let c = re.captures(l)?;
        let name = c.iter().skip(1).flatten().last().or(c.get(0))?.as_str().trim().to_string();
        (!name.is_empty()).then(|| (name, l.trim().to_string(), i))
    });
    nest(found.collect(), &text.lines().collect::<Vec<_>>(), "")
}

/// `textDocument/documentSymbol` yanıtı; iç içe ya da düz liste olabilir.
pub fn from_lsp(v: &Value) -> Vec<Entry> {
    /// İç içe tanımları listeye açar.
    fn walk(v: &Value, depth: usize, out: &mut Vec<Entry>) {
        for s in v.as_array().into_iter().flatten() {
            let kind = match s["kind"].as_u64().unwrap_or(0) {
                2..=4 => Kind::Module,
                5 | 23 | 26 => Kind::Type,
                6 | 9 | 12 | 25 => Kind::Func,
                10 => Kind::Enum,
                11 => Kind::Trait,
                14 => Kind::Const,
                19 => Kind::Group,
                // Değişkenler yalnızca dosya düzeyinde anlamlıdır.
                13 if depth == 0 => Kind::Const,
                _ => continue,
            };
            let range = [&s["selectionRange"], &s["range"], &s["location"]["range"]]
                .into_iter()
                .find(|r| !r.is_null());
            let line = range.and_then(|r| r["start"]["line"].as_u64()).unwrap_or(0) as usize;
            let name = s["name"].as_str().unwrap_or("").to_string();
            if !name.is_empty() {
                out.push(Entry { name, kind, line, depth: depth.min(4) });
            }
            // İşlevlerin içindeki yerel adlar listeyi doldurmasın.
            if kind != Kind::Func {
                walk(&s["children"], depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(v, 0, &mut out);
    out.sort_by_key(|e| e.line);
    out
}

/// İmlecin içinde bulunduğu tanım.
pub fn at(v: &[Entry], line: usize) -> Option<usize> {
    v.partition_point(|e| e.line <= line).checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tanımları kısa yazıyla gösterir.
    fn show(path: &str, text: &str) -> Vec<String> {
        scan(path, text)
            .iter()
            .map(|e| format!("{}{}{}:{}", " ".repeat(e.depth), e.kind.letter(), e.name, e.line))
            .collect()
    }

    /// Tanımlar kurallarla bulunur.
    #[test]
    fn with_rules() {
        let rust = "pub enum Mode {\n    A,\n}\nstruct S;\nimpl S {\n    pub fn yap(&self) {}\n}\nfn son() {}\nmod tests {\n    fn t() {}\n}\n";
        assert_eq!(
            show("a.rs", rust),
            ["EMode:0", "SS:3", "Iimpl S:4", " ƒyap:5", "ƒson:7", "Mtests:8", " ƒt:9"]
        );
        let py = "class A:\n    def b(self):\n        def c(): pass\n    def d(self): pass\ndef e(): pass\n";
        assert_eq!(show("a.py", py), ["SA:0", " ƒb:1", "  ƒc:2", " ƒd:3", "ƒe:4"]);
        assert_eq!(
            show("a.ts", "export interface P {}\nexport const f = (a: P) => 1;\nclass K {}\n"),
            ["TP:0", "ƒf:1", "SK:2"]
        );
        assert_eq!(
            show("a.h", "#define BOY 3\nstruct n {\n};\nint topla(struct n *a) {\n"),
            ["CBOY:0", "Sn:1", "ƒtopla:3"]
        );
        assert_eq!(
            show("a.gd", "class_name O\nsignal v\nfunc z():\n\tpass\n"),
            ["SO:0", "Cv:1", "ƒz:2"]
        );
        assert_eq!(
            show("a.md", "# A\n## B\n```\n# yok\n```\n### C\n# D\n"),
            ["#A:0", " #B:1", "  #C:5", "#D:6"]
        );
        let own = by_rule(r"^\s*(islev|tip)\s+(\w+)", "tip A\n  islev b\nislev c\n");
        let own: Vec<_> = own.iter().map(|e| (e.name.as_str(), e.line, e.depth)).collect();
        assert_eq!(own, [("A", 0, 0), ("b", 1, 1), ("c", 2, 0)]);
        assert!(scan("a.txt", "fn x() {}").is_empty() && scan("a.rs", "").is_empty());
    }

    /// Tanımlar sunucunun yanıtından okunur.
    #[test]
    fn from_server() {
        let r = |l: u64| serde_json::json!({"start": {"line": l, "character": 0}});
        let v = serde_json::json!([
            {"name": "impl S", "kind": 19, "range": r(4), "children": [
                {"name": "yap", "kind": 6, "range": r(4), "selectionRange": r(5), "children": [
                    {"name": "yerel", "kind": 13, "range": r(6)}
                ]}
            ]},
            {"name": "S", "kind": 23, "range": r(1), "children": [{"name": "alan", "kind": 8, "range": r(2)}]},
            {"name": "düz", "kind": 12, "location": {"uri": "file:///a", "range": r(9)}}
        ]);
        let e = from_lsp(&v);
        let s: Vec<_> =
            e.iter().map(|e| (e.name.as_str(), e.kind.letter(), e.line, e.depth)).collect();
        assert_eq!(
            s,
            [("S", 'S', 1, 0), ("impl S", 'I', 4, 0), ("yap", 'ƒ', 5, 1), ("düz", 'ƒ', 9, 0)]
        );
        assert_eq!(
            (at(&e, 0), at(&e, 4), at(&e, 7), at(&e, 99)),
            (None, Some(1), Some(2), Some(3))
        );
        assert!(from_lsp(&Value::Null).is_empty());
    }
}
