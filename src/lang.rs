//! Arayüz dili. Türkçe ve İngilizce kodda yan yana yazılır; diğer diller `translations.tsv` tablosundan
//! İngilizce metinle aranır. Tabloda olmayan metin İngilizce gösterilir.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{OnceLock, RwLock};

/// Kod ve dilin kendi adı. İlk ikisi kodda, kalanı tabloda bu sırayla sütundur.
pub const ALL: &[(&str, &str)] = &[
    ("tr", "Türkçe"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("pt", "Português (Brasil)"),
    ("ru", "Русский"),
    ("zh", "简体中文"),
    ("ja", "日本語"),
];

/// Türkçe ve İngilizce dışındaki dillerin çeviri tablosu.
const TABLE: &str = include_str!("translations.tsv");

/// Seçili dilin `ALL` içindeki sırası.
static NOW: AtomicU8 = AtomicU8::new(0);

/// `ALL` içindeki sıra.
pub fn get() -> usize {
    NOW.load(Ordering::Relaxed) as usize
}

/// Türkçe dışındaki diller ayar şablonunu ve komut adlarını İngilizce kullanır.
pub fn en() -> bool {
    get() != 0
}

/// Dil kodu ya da sistem dili için `auto`.
pub fn set(name: &str) {
    let find = |n: &str| ALL.iter().position(|l| n.starts_with(l.0));
    let i = find(name).unwrap_or_else(|| {
        // Testler Türkçe metin arar ve dili paylaşır; sonuç makinenin diline bağlı olmamalı.
        if cfg!(test) {
            return 0;
        }
        let v = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok());
        v.into_iter().find(|v| !v.is_empty()).and_then(|v| find(&v.to_lowercase())).unwrap_or(1)
    });
    NOW.store(i as u8, Ordering::Relaxed);
}

/// İngilizce metinden diğer dillerdeki karşılıklarına tablo.
type Table = HashMap<&'static str, Vec<&'static str>>;

/// Satır sonları tabloda `\n` olarak yazılır.
fn unescape(s: &'static str) -> &'static str {
    if s.contains('\\') { s.replace("\\n", "\n").leak() } else { s }
}

/// Çeviri tablosu; ilk kullanımda bir kez çözülür.
fn table() -> &'static Table {
    /// Çözülmüş tablo.
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        TABLE
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .map(|l| {
                let mut c = l.split('\t').map(unescape);
                (c.next().unwrap_or(""), c.collect())
            })
            .collect()
    })
}

/// İngilizce metnin seçili dildeki karşılığı. Baştaki ve sondaki boşluklar korunur.
pub fn find(en: &'static str) -> &'static str {
    let i = get();
    if i < 2 {
        return en;
    }
    let key = en.trim_matches(' ');
    let Some(t) = table().get(key).and_then(|v| v.get(i - 2)) else { return en };
    if key.len() == en.len() {
        return t;
    }
    /// Boşluklarıyla birlikte hazırlanmış çeviriler.
    static PADDED: OnceLock<RwLock<HashMap<(usize, &'static str), &'static str>>> = OnceLock::new();
    let cache = PADDED.get_or_init(Default::default);
    if let Some(s) = cache.read().ok().and_then(|c| c.get(&(i, en)).copied()) {
        return s;
    }
    let left = en.len() - en.trim_start_matches(' ').len();
    let right = en.len() - en.trim_end_matches(' ').len();
    let s: &'static str = format!("{}{t}{}", " ".repeat(left), " ".repeat(right)).leak();
    if let Ok(mut c) = cache.write() {
        c.insert((i, en), s);
    }
    s
}

/// `{}`, `{0}` ve `{ad}` yer tutucularını doldurur.
pub fn fill(t: &str, args: &[&dyn Display], named: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(t.len() + 16);
    let mut next = 0;
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let Some(e) = rest[i..].find('}') else {
            rest = &rest[i..];
            break;
        };
        let key = &rest[i + 1..i + e];
        let v = if key.is_empty() {
            next += 1;
            args.get(next - 1).copied()
        } else if let Ok(n) = key.parse::<usize>() {
            args.get(n).copied()
        } else {
            named.iter().find(|a| a.0 == key).map(|a| a.1)
        };
        if let Some(v) = v {
            out.push_str(&v.to_string());
        }
        rest = &rest[i + e + 1..];
    }
    out + rest
}

/// Sabit metin: `s!("Kaydet", "Save")`.
#[macro_export]
macro_rules! s {
    ($tr:literal, $en:literal $(,)?) => {
        if $crate::lang::en() { $crate::lang::find($en) } else { $tr }
    };
}

/// Biçimli metin. Metinde adıyla geçen değişkenler noktalı virgülden sonra da yazılır:
/// `f!("{n} dosya: {}", "{n} files: {}", list; n)`.
#[macro_export]
macro_rules! f {
    ($tr:literal, $en:literal $(, $p:expr)* $(,)? $(; $($c:ident),* $(,)?)?) => {
        match $crate::lang::get() {
            0 => format!($tr $(, $p)*),
            1 => format!($en $(, $p)*),
            _ => $crate::lang::fill(
                $crate::lang::find($en),
                &[$(&$p as &dyn std::fmt::Display),*],
                &[$($((stringify!($c), &$c as &dyn std::fmt::Display)),*)?],
            ),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Metindeki yer tutucular.
    fn holes(s: &str) -> Vec<&str> {
        let mut v: Vec<&str> = s
            .match_indices('{')
            .filter_map(|(i, _)| s[i + 1..].find('}').map(|e| &s[i + 1..i + 1 + e]))
            .collect();
        // `{0}` ve `{1}` sıra değiştirmek içindir; sayıları `{}` ile aynı olmalı.
        v.iter_mut().filter(|h| h.parse::<usize>().is_ok()).for_each(|h| *h = "");
        v.sort_unstable();
        v
    }

    /// Kaynaktaki `s!` ve `f!` çağrılarının İngilizce metinleri ile komut başlıkları.
    fn keys() -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut dirs = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        let re = regex::Regex::new(
            r#"(?s)(?:^|[^\w:$`])[sf]!\(\s*"(?:[^"\\]|\\.)*"\s*,\s*"((?:[^"\\]|\\.)*)""#,
        )
        .unwrap();
        while let Some(d) = dirs.pop() {
            for p in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|e| e == "rs") && !p.ends_with("lang.rs") {
                    let s = std::fs::read_to_string(p).unwrap();
                    for c in re.captures_iter(&s) {
                        out.insert(
                            c[1].replace("\\n", "\n")
                                .replace("\\\"", "\"")
                                .trim_matches(' ')
                                .to_string(),
                        );
                    }
                }
            }
        }
        for c in crate::keymap::Command::ALL {
            let (g, t) = c.title_en();
            out.extend([g.to_string(), t.to_string()]);
        }
        out
    }

    /// Her metnin bütün dillerde çevirisi vardır, fazlası yoktur.
    #[test]
    fn translation_table_is_complete() {
        let t = table();
        let keys = keys();
        assert!(keys.len() > 300);
        let missing: Vec<_> = keys.iter().filter(|k| !t.contains_key(k.as_str())).collect();
        assert!(missing.is_empty(), "çevrilmemiş {}: {missing:#?}", missing.len());
        let unused: Vec<_> = t.keys().filter(|k| !keys.contains(**k)).collect();
        assert!(unused.is_empty(), "kullanılmayan: {unused:#?}");
        for (k, v) in t {
            assert_eq!(v.len(), ALL.len() - 2, "sütun sayısı: {k}");
            for (c, (code, _)) in v.iter().zip(&ALL[2..]) {
                assert!(!c.trim().is_empty(), "{code}: {k}");
                assert_eq!(holes(k), holes(c), "{code}: {k}");
                assert_eq!(k.matches('\n').count(), c.matches('\n').count(), "{code}: {k}");
            }
        }
    }

    /// Yer tutucular sırayla, numarayla ve adla dolar.
    #[test]
    fn filling() {
        let (a, n) = ("x".to_string(), 3);
        assert_eq!(fill("{1}/{0} {n} {", &[&a, &n], &[("n", &7)]), "3/x 7 {");
        assert_eq!(fill("{} {}", &[&1, &2], &[]), "1 2");
    }
}
