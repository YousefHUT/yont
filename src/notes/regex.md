---
title: Düzenli ifade‖Regular expressions
source: PCRE2 · docs.rs/regex · MDN
link: https://docs.rs/regex/latest/regex/#syntax
---
# Yazım‖Syntax
| kod‖code | eşleşir‖matches |
|---|---|
| `.` | satır sonu dışında her şey‖anything except a line end |
| `\d` | rakam; `\D` değil‖digit; `\D` not |
| `\w` | harf, rakam, _; `\W` değil‖letter, digit, _; `\W` not |
| `\s` | boşluk, sekme, satır sonu‖space, tab, line end |
| `[abc]` | biri; `[^abc]` hiçbiri‖one of them; `[^abc]` none |
| `[a-z0-9]` | aralık‖range |
| `a\|b` | a ya da b‖a or b |
| `a*` | 0 ya da çok; `+` en az 1, `?` 0 ya da 1‖0 or more; `+` at least 1, `?` 0 or 1 |
| `a{2,4}` | 2–4 kez; `{2,}` en az 2‖2–4 times; `{2,}` at least 2 |
| `a+?` | olabildiğince kısa‖as short as possible |
| `^` | başı; `$` sonu‖start; `$` end |
| `\b` | sözcük sınırı‖word boundary |
| `(a)` | grup; `(?:a)` saklamaz‖group; `(?:a)` does not store |
| `(?P<ad>a)`‖`(?P<name>a)` | adlı grup; JS'te `(?<ad>a)`‖named group; in JS `(?<name>a)` |
| `(?i)a` | büyük küçük harf ayırmaz‖ignores case |
| `\.` | noktanın kendisi‖a real dot |

# Sık gerekenler‖Often needed
| kod‖code | ne‖what |
|---|---|
| `^\s*$` | boş satır‖empty line |
| `\s+$` | satır sonundaki boşluk‖spaces at the end of a line |
| `-?\d+(?:\.\d+)?` | sayı‖number |
| `\b0[xX][0-9a-fA-F]+\b` | onaltılık sayı‖hexadecimal number |
| `\b\d{4}-\d{2}-\d{2}\b` | 2026-12-31 |
| `#[0-9a-fA-F]{6}\b` | renk‖color |
| `"(?:[^"\\]\|\\.)*"` | tırnaklı metin‖quoted text |
| `[^@\s]+@[^@\s]+\.[^@\s]+` | e-posta (kaba)‖e-mail (rough) |
| `https?://\S+` | adres‖link |
## Bakmak (Rust ve Go'da yok)‖Looking (not in Rust or Go)
`a(?=b)` ardında b olan a; `a(?!b)` olmayan‖`a(?=b)` a followed by b; `a(?!b)` not followed
`(?<=b)a` önünde b olan a; `(?<!b)a` olmayan‖`(?<=b)a` a after b; `(?<!b)a` not after b
yont'un araması Rust'ın yazımını kullanır; yerine koyarken `$1`‖Yont's search uses the Rust syntax; `$1` in replacements
