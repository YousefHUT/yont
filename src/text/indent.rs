//! Girinti algılama ve yapı düzeltme.

/// Girinti ayarı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Indent {
    /// Boşluk yerine sekme karakteri kullanılır.
    pub tabs: bool,
    /// Bir adımın sütun sayısı.
    pub width: usize,
}

impl Default for Indent {
    /// Dört boşluk.
    fn default() -> Self {
        Self { tabs: false, width: 4 }
    }
}

impl Indent {
    /// Bir adım girintinin metni.
    pub fn unit(self) -> String {
        if self.tabs { "\t".into() } else { " ".repeat(self.width) }
    }

    /// `col` sütunluk boşluğu bu türde yazar.
    pub fn make(self, col: usize) -> String {
        if self.tabs {
            "\t".repeat(col / self.width) + &" ".repeat(col % self.width)
        } else {
            " ".repeat(col)
        }
    }
}

/// Satır başındaki boşluklar.
pub fn leading(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Boşlukların kapladığı sütun sayısı.
pub fn columns(ws: &str, tab: usize) -> usize {
    ws.chars().fold(0, |c, ch| if ch == '\t' { c + tab - c % tab } else { c + 1 })
}

/// İlk satırlardan girinti türünü ve genişliğini tahmin eder.
pub fn detect<'a>(lines: impl Iterator<Item = &'a str>) -> Option<Indent> {
    let (mut tabs, mut spaces) = (0usize, 0usize);
    let mut steps = [0usize; 9];
    let mut prev = 0usize;
    for line in lines.take(2000) {
        if line.trim().is_empty() {
            continue;
        }
        let ws = leading(line);
        if ws.starts_with('\t') {
            tabs += 1;
            prev = 0;
            continue;
        }
        let n = ws.len();
        // Blok yorum hizaları (" * ...") girinti sayılmaz.
        if line.trim_start().starts_with('*') {
            continue;
        }
        if n > 0 {
            spaces += 1;
        }
        let d = n.abs_diff(prev);
        if (2..=8).contains(&d) {
            steps[d] += 1;
        }
        prev = n;
    }
    if tabs == 0 && spaces == 0 {
        return None;
    }
    if tabs > spaces {
        return Some(Indent { tabs: true, width: 4 });
    }
    let width = [2usize, 4, 8, 3].into_iter().max_by_key(|&w| (steps[w], std::cmp::Reverse(w)))?;
    Some(Indent { tabs: false, width: if steps[width] == 0 { 4 } else { width } })
}

/// Mevcut girintileri yeni birime çevirir; yapı değişmez.
pub fn convert(text: &str, from: Indent, to: Indent) -> String {
    map_lines(text, |line| {
        let ws = leading(line);
        let col = columns(ws, from.width);
        let (level, rest) = (col / from.width, col % from.width);
        format!("{}{}", to.make(level * to.width + rest), &line[ws.len()..])
    })
}

/// Satır sonlarını koruyarak her satırı dönüştürür.
fn map_lines(text: &str, mut f: impl FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    for raw in text.split_inclusive('\n') {
        let body = raw.trim_end_matches(['\n', '\r']);
        out.push_str(&f(body));
        out.push_str(&raw[body.len()..]);
    }
    out
}

/// Girintinin anlam taşıdığı ya da parantezle ölçülemediği diller.
pub fn brace_language(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "cc"
            | "cxx"
            | "ino"
            | "cs"
            | "java"
            | "kt"
            | "kts"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "go"
            | "dart"
            | "json"
            | "jsonc"
            | "css"
            | "scss"
            | "less"
            | "swift"
            | "php"
            | "zig"
            | "glsl"
            | "shader"
            | "hlsl"
            | "wgsl"
            | "qml"
            | "proto"
            | "scala"
            | "groovy"
            | "gradle"
            | "tf"
    )
}

/// Parantez derinliğinden girinti hesaplar. Çok satırlı metin ve yorumların içine dokunmaz.
/// Parantezler dengeli değilse `None` döner; yarım kod bozulmaz.
pub fn reindent(text: &str, ind: Indent, base: usize) -> Option<String> {
    /// Taramanın bulunduğu yer.
    #[derive(PartialEq, Clone, Copy)]
    enum St {
        /// Kod.
        Code,
        /// Blok yorum.
        Block,
        /// Tırnağı verilen metin.
        Str(char),
        /// Rust ham metni ve `#` sayısı.
        Raw(usize),
    }
    let mut st = St::Code;
    // Her açık parantez için: açıldığı satırın girintisini artırıp artırmadığı.
    let mut stack: Vec<bool> = Vec::new();
    let mut failed = false;
    let mut continuation = false;
    let out = map_lines(text, |line| {
        let starts_in = st;
        let body = line.trim_start_matches([' ', '\t']);
        let level_at_start = stack.iter().filter(|b| **b).count();
        let mut leading_close = 0;
        let mut only_close = true;
        let chars: Vec<char> = line.chars().collect();
        let opened_from = stack.len();
        let mut min_depth = stack.len();
        let mut i = 0;
        let mut last_code = ' ';
        while i < chars.len() {
            let c = chars[i];
            let n = chars.get(i + 1).copied().unwrap_or('\0');
            match st {
                St::Block => {
                    if c == '*' && n == '/' {
                        st = St::Code;
                        i += 1;
                    }
                }
                St::Raw(h) => {
                    if c == '"' && chars[i + 1..].iter().take_while(|c| **c == '#').count() >= h {
                        st = St::Code;
                        i += h;
                    }
                }
                St::Str(q) => {
                    if c == '\\' {
                        i += 1;
                    } else if c == q {
                        st = St::Code;
                    }
                }
                St::Code => {
                    if c == '/' && n == '/' {
                        break;
                    }
                    if c == '/' && n == '*' {
                        st = St::Block;
                        i += 2;
                        continue;
                    }
                    if !c.is_whitespace() {
                        last_code = c;
                    }
                    match c {
                        'r' if (n == '"' || n == '#')
                            && (i == 0 || !chars[i - 1].is_alphanumeric()) =>
                        {
                            let h = chars[i + 1..].iter().take_while(|c| **c == '#').count();
                            if chars.get(i + 1 + h) == Some(&'"') {
                                st = St::Raw(h);
                                i += h + 1;
                            }
                        }
                        '"' | '`' => st = St::Str(c),
                        '\'' => {
                            // Karakter sabiti ya da tek tırnaklı metin; Rust ömür adı (`'a`) değil.
                            let end = chars[i + 1..].iter().position(|c| *c == '\'');
                            if let Some(e) = end
                                && (e <= 2
                                    || n == '\\'
                                    || !chars[i + 1..i + 1 + e]
                                        .iter()
                                        .any(|c| "<>&,(){}".contains(*c)))
                            {
                                i += e + 1;
                                if chars[i - 1] == '\\' && chars.get(i + 1) == Some(&'\'') {
                                    i += 1;
                                }
                            }
                        }
                        '{' | '(' | '[' => {
                            stack.push(false);
                            only_close = false;
                        }
                        '}' | ')' | ']' => {
                            match stack.pop() {
                                Some(b) => {
                                    if only_close && b {
                                        leading_close += 1;
                                    }
                                }
                                None => failed = true,
                            }
                            min_depth = min_depth.min(stack.len());
                        }
                        c if !c.is_whitespace() => only_close = false,
                        _ => {}
                    }
                }
            }
            i += 1;
        }
        // Tek/çift tırnak satır sonunda kapanır; ters tırnak ve ham metin sürer.
        if matches!(st, St::Str(q) if q != '`') {
            st = St::Code;
        }
        // Aynı satırda açılan parantezlerden yalnızca biri girinti artırır.
        if stack.len() > min_depth.min(opened_from)
            && let Some(last) = stack.last_mut()
        {
            *last = true;
        }
        let was_cont = continuation;
        if starts_in == St::Code && !body.is_empty() {
            continuation = last_code == '=' && st == St::Code;
        }
        if starts_in != St::Code {
            return line.to_string();
        }
        if body.is_empty() {
            return String::new();
        }
        let mut level = level_at_start - leading_close.min(level_at_start);
        // Zincir çağrısı (`.map(...)`) ve `=` sonrası satır bir kademe içeride durur.
        if body.starts_with('.') && !body.starts_with("..") || was_cont && leading_close == 0 {
            level += 1;
        }
        // Rust etiketleri ve C ön işlemci satırları sola yaslanır.
        if body.starts_with('#') && !body.starts_with("#[") && !body.starts_with("#!") {
            return format!("{}{}", leading(line), body);
        }
        format!("{}{}", ind.make(base + level * ind.width), body)
    });
    (!failed && stack.is_empty() && st == St::Code).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Girinti dosyanın içeriğinden bulunur.
    #[test]
    fn detection() {
        assert_eq!(detect("a\n  b\n    c\n  d".lines()), Some(Indent { tabs: false, width: 2 }));
        assert_eq!(detect("a\n    b\n        c".lines()), Some(Indent { tabs: false, width: 4 }));
        assert_eq!(detect("a\n\tb".lines()), Some(Indent { tabs: true, width: 4 }));
        assert_eq!(detect("a\nb".lines()), None);
    }

    /// Boşluk ve sekme girintileri birbirine çevrilir.
    #[test]
    fn conversion() {
        let f = Indent { tabs: false, width: 4 };
        assert_eq!(
            convert("a\n    b\n      c\n", f, Indent { tabs: false, width: 2 }),
            "a\n  b\n    c\n"
        );
        assert_eq!(convert("    b\r\n", f, Indent { tabs: true, width: 4 }), "\tb\r\n");
    }

    /// Bozuk girintili kod düzelir, düzgün kod değişmez.
    #[test]
    fn structure_fix() {
        let broken =
            "fn a() {\nif x {\n        foo(1,\n2);\n} else {\nlet s = \"{\";\n}\n// }\n}\n";
        let good = "fn a() {\n    if x {\n        foo(1,\n            2);\n    } else {\n        let s = \"{\";\n    }\n    // }\n}\n";
        assert_eq!(reindent(broken, Indent::default(), 0).unwrap(), good);
        assert_eq!(reindent(good, Indent::default(), 0).unwrap(), good);
    }

    /// Parantezi eksik koda dokunulmaz.
    #[test]
    fn reindent_keeps_unbalanced_code() {
        assert_eq!(reindent("fn a() {\n x\n", Indent::default(), 0), None);
        assert_eq!(reindent("}\n", Indent::default(), 0), None);
    }

    /// Yorum, metin ve iç içe çağrılar girintiyi bozmaz.
    #[test]
    fn reindents_comments_and_calls() {
        let s = "a(b, {\n/* x {\n   y */\nc: '}',\n});\n";
        assert_eq!(
            reindent(s, Indent { tabs: false, width: 2 }, 0).unwrap(),
            "a(b, {\n  /* x {\n   y */\n  c: '}',\n});\n"
        );
        let r = "impl<'a> X<'a> {\nfn f(&'a self) -> &'a str { \"\" }\n}\n";
        assert_eq!(
            reindent(r, Indent::default(), 0).unwrap(),
            "impl<'a> X<'a> {\n    fn f(&'a self) -> &'a str { \"\" }\n}\n"
        );
    }
}
