//! Metin araçları: seçimi biçimlendiren, çeviren ve sayan küçük işler. Hiçbiri internete çıkmaz.

use crate::s;
use sha2::Digest;

/// Aracın kimliği, adı ve işi.
pub struct Tool {
    /// Menüden seçilen işin kimliği.
    pub id: &'static str,
    /// Görünen ad.
    pub name: &'static str,
    /// Metni çevirir; uygulanamıyorsa nedenini döndürür.
    pub run: fn(&str) -> Result<String, String>,
}

/// Seçime uygulanan araçlar.
pub fn all() -> Vec<Tool> {
    let t = |id, name, run| Tool { id, name, run };
    vec![
        t("json", s!("JSON: girintile", "JSON: indent"), |x| json(x, Some("  "))),
        t("json-min", s!("JSON: tek satır", "JSON: one line"), |x| json(x, None)),
        t("base64", s!("Base64: kodla", "Base64: encode"), |x| Ok(base64(x.as_bytes()))),
        t("unbase64", s!("Base64: çöz", "Base64: decode"), unbase64),
        t("url", s!("URL: kodla", "URL: encode"), |x| Ok(url(x))),
        t("unurl", s!("URL: çöz", "URL: decode"), unurl),
        t("sha256", s!("SHA-256 özeti", "SHA-256 hash"), |x| Ok(sha256(x))),
        t("sort", s!("Satırlar: sırala", "Lines: sort"), |x| Ok(lines(x, |v| v.sort()))),
        t("unique", s!("Satırlar: yinelenenleri at", "Lines: remove duplicates"), |x| {
            let mut seen = std::collections::HashSet::new();
            Ok(lines(x, |v| v.retain(|l| seen.insert(l.to_string()))))
        }),
        t("reverse", s!("Satırlar: ters çevir", "Lines: reverse"), |x| {
            Ok(lines(x, |v| v.reverse()))
        }),
        t("upper", s!("BÜYÜK HARF", "UPPER CASE"), |x| Ok(x.to_uppercase())),
        t("lower", s!("küçük harf", "lower case"), |x| Ok(x.to_lowercase())),
        t("snake", "snake_case", |x| Ok(case(x, "_", false))),
        t("kebab", "kebab-case", |x| Ok(case(x, "-", false))),
        t("camel", "camelCase", |x| {
            let p = case(x, "", true);
            let mut c = p.chars();
            Ok(c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect()))
        }),
        t("pascal", "PascalCase", |x| Ok(case(x, "", true))),
        t("number", s!("Sayı: 10 ↔ 16 tabanı", "Number: decimal ↔ hex"), number),
        t("time", s!("Unix zamanı ↔ tarih (UTC)", "Unix time ↔ date (UTC)"), time),
    ]
}

/// JSON'u yeniden dizer. Sayıların ve metinlerin yazılışı, anahtarların sırası değişmez.
fn json(x: &str, indent: Option<&str>) -> Result<String, String> {
    serde_json::from_str::<serde::de::IgnoredAny>(x).map_err(|e| e.to_string())?;
    let (mut out, mut depth, mut text, mut skip) = (String::new(), 0usize, false, false);
    let line = |out: &mut String, n: usize| {
        if let Some(i) = indent {
            out.push('\n');
            out.push_str(&i.repeat(n));
        }
    };
    let mut it = x.chars().peekable();
    while let Some(c) = it.next() {
        if text {
            out.push(c);
            text = c != '"' || skip;
            skip = c == '\\' && !skip;
            continue;
        }
        match c {
            '"' => {
                text = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                while it.next_if(|c| c.is_whitespace()).is_some() {}
                // Boş küme tek satırda kalır.
                if let Some(end) = it.next_if(|c| matches!(c, '}' | ']')) {
                    out.push(end);
                } else {
                    depth += 1;
                    line(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                line(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                line(&mut out, depth);
            }
            ':' => out.push_str(if indent.is_some() { ": " } else { ":" }),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    Ok(out)
}

/// Base64 harfleri.
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Baytları Base64'e çevirir.
fn base64(b: &[u8]) -> String {
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            let v = (n >> (18 - 6 * i) & 63) as usize;
            out.push(if i <= c.len() { B64[v] as char } else { '=' });
        }
    }
    out
}

/// Base64'ü metne çevirir; URL'lerde kullanılan `-` ve `_` de geçerlidir.
fn unbase64(x: &str) -> Result<String, String> {
    let bad = || s!("geçersiz Base64", "invalid Base64").to_string();
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for c in x.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let c = match c {
            b'-' => b'+',
            b'_' => b'/',
            c => c,
        };
        let v = B64.iter().position(|b| *b == c).ok_or_else(bad)?;
        (n, bits) = (n << 6 | v as u32, bits + 6);
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    String::from_utf8(out).map_err(|_| s!("sonuç metin değil", "the result is not text").into())
}

/// Adreste özel anlamı olan karakterleri `%XX` yapar.
fn url(x: &str) -> String {
    x.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// `%XX` yazımını metne çevirir.
fn unurl(x: &str) -> Result<String, String> {
    let b = x.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 2;
            }
            (c, ..) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|_| s!("sonuç metin değil", "the result is not text").into())
}

/// Metnin SHA-256 özeti.
fn sha256(x: &str) -> String {
    sha2::Sha256::digest(x.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Satırları değiştirir; sondaki satır sonu korunur.
fn lines(x: &str, f: impl FnOnce(&mut Vec<&str>)) -> String {
    let mut v: Vec<&str> = x.lines().collect();
    f(&mut v);
    v.join("\n") + if x.ends_with('\n') { "\n" } else { "" }
}

/// Adı sözcüklere ayırıp `sep` ile birleştirir; `caps` ise her sözcük büyük harfle başlar.
fn case(x: &str, sep: &str, caps: bool) -> String {
    let (mut words, mut low): (Vec<String>, bool) = (Vec::new(), false);
    let mut fresh = true;
    for c in x.chars() {
        if !c.is_alphanumeric() {
            fresh = true;
            continue;
        }
        if fresh || (c.is_uppercase() && low) {
            words.push(String::new());
        }
        (fresh, low) = (false, c.is_lowercase() || c.is_numeric());
        let first = words.last().is_some_and(String::is_empty);
        let w = words.last_mut().expect("sözcük");
        if caps && first { w.extend(c.to_uppercase()) } else { w.extend(c.to_lowercase()) }
    }
    words.join(sep)
}

/// Onluk sayıyı on altılığa, `0x` ile başlayanı onluğa çevirir.
fn number(x: &str) -> Result<String, String> {
    let t = x.trim().replace('_', "");
    let bad = |_| s!("sayı değil", "not a number").to_string();
    match t.strip_prefix("0x").or(t.strip_prefix("0X")) {
        Some(h) => u128::from_str_radix(h, 16).map(|n| n.to_string()).map_err(bad),
        None => t.parse::<u128>().map(|n| format!("{n:#x}")).map_err(bad),
    }
}

/// Günden tarihe: 1 Ocak 1970'ten bu yana geçen gün sayısı.
fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let d = z.rem_euclid(146_097);
    let y = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let n = d - (365 * y + y / 4 - y / 100);
    let m = (5 * n + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (y + era * 400 + i64::from(month <= 2), month, n - (153 * m + 2) / 5 + 1)
}

/// Tarihten güne; `date` işinin tersi.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let (n, k) = (y.rem_euclid(400), if m > 2 { m - 3 } else { m + 9 });
    era * 146_097 + n * 365 + n / 4 - n / 100 + (153 * k + 2) / 5 + d - 1 - 719_468
}

/// Unix saniyesini `2027-01-01 12:00:00` biçimine, tarihi saniyeye çevirir. Milisaniye de tanınır.
fn time(x: &str) -> Result<String, String> {
    let t = x.trim();
    if let Ok(n) = t.parse::<i64>() {
        let n = if n.abs() >= 100_000_000_000 { n / 1000 } else { n };
        let (y, m, d) = date(n.div_euclid(86_400));
        let s = n.rem_euclid(86_400);
        return Ok(format!(
            "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
            s / 3600,
            s / 60 % 60,
            s % 60
        ));
    }
    let v: Vec<i64> = t
        .split(['-', ' ', 'T', ':', 'Z'])
        .filter(|p| !p.is_empty())
        .map_while(|p| p.parse().ok())
        .collect();
    let at = |i: usize| v.get(i).copied().unwrap_or(0);
    if v.len() < 3 || !(1..=12).contains(&v[1]) || !(1..=31).contains(&v[2]) {
        return Err(s!("sayı ya da tarih değil", "not a number or a date").into());
    }
    let s = days(v[0], v[1], v[2]) * 86_400 + at(3) * 3600 + at(4) * 60 + at(5);
    Ok(s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kimliği verilen aracı çalıştırır.
    fn run(id: &str, x: &str) -> Result<String, String> {
        (all().into_iter().find(|t| t.id == id).unwrap().run)(x)
    }

    /// Her araç beklenen sonucu verir; geri dönüşü olanlar aynı metne döner.
    #[test]
    fn tools() {
        let ok = |id: &str, x: &str| run(id, x).unwrap();
        // Büyük sayının ve anahtarların yazılışı bozulmaz.
        let j = "{\"b\" : [1,2.50, 12345678901234567890123], \"a\":{}, \"c\": \"x{,\\\"\"}";
        let min = "{\"b\":[1,2.50,12345678901234567890123],\"a\":{},\"c\":\"x{,\\\"\"}";
        assert_eq!(ok("json-min", j), min);
        assert_eq!(ok("json-min", &ok("json", j)), min);
        assert!(ok("json", j).starts_with("{\n  \"b\": [\n    1,\n    2.50,"));
        assert!(run("json", "{a}").is_err());
        for x in ["", "a", "ab", "abc", "ğüş ışık+/="] {
            assert_eq!(ok("unbase64", &ok("base64", x)), x);
            assert_eq!(ok("unurl", &ok("url", x)), x);
        }
        assert_eq!(
            (ok("base64", "yont"), ok("url", "a b/ç")),
            ("eW9udA==".into(), "a%20b%2F%C3%A7".into())
        );
        assert!(run("unbase64", "!").is_err() && ok("unurl", "%zz%4") == "%zz%4");
        assert!(ok("sha256", "abc").starts_with("ba7816bf8f01cfea"));
        assert_eq!(ok("sort", "b\na\nb\n"), "a\nb\nb\n");
        assert_eq!(
            (ok("unique", "b\na\nb"), ok("reverse", "1\n2")),
            ("b\na".into(), "2\n1".into())
        );
        for x in ["userName2Id", "user name2 id", "user-name2_id", "UserName2Id"] {
            assert_eq!(ok("snake", x), "user_name2_id", "{x}");
            assert_eq!(
                (ok("camel", x), ok("pascal", x)),
                ("userName2Id".into(), "UserName2Id".into())
            );
        }
        assert_eq!((ok("number", "255"), ok("number", "0xFF")), ("0xff".into(), "255".into()));
        assert_eq!(ok("time", "0"), "1970-01-01 00:00:00");
        assert_eq!(ok("time", "1709210096"), "2024-02-29 12:34:56");
        for n in ["-86400", "951782400", "1798761599", "4102444800"] {
            assert_eq!(ok("time", &ok("time", n)), n);
        }
        assert!(run("time", "dün").is_err() && run("number", "on").is_err());
    }
}
