---
title: Bash
for: [sh, bash]
versions: bash
source: GNU Bash Reference Manual
link: https://www.gnu.org/software/bash/manual/bash.html
---
# Değişken ve tırnak‖Variables and quotes
| kod‖code | ne‖what |
|---|---|
| `a=5` | eşittirin yanında boşluk olmaz‖no spaces around the equals sign |
| `"$a"` | hep çift tırnakla; tek tırnak açmaz‖always in double quotes; single do not expand |
| `${a:-x}` | boşsa x; `:=` atar da‖x if empty; `:=` also sets it |
| `${a:?eksik}`‖`${a:?missing}` | boşsa hatayla çıkar‖exits with an error if empty |
| `${#a}` | uzunluk‖length |
| `${a:0:3}` | ilk 3 harf‖first 3 characters |
| `${a#*/}` | baştan siler; `##` en uzunu‖removes from the start; `##` the longest |
| `${a%.*}` | sondan siler: uzantısız ad‖removes from the end: name without extension |
| `${a/x/y}` | ilk x'i y yapar; `//` hepsini‖first x to y; `//` all |
| `${a^^}` | büyük harf; `,,` küçük‖upper case; `,,` lower @4.0 |
| `$(komut)`‖`$(command)` | çıktısı‖its output |
| `$((a + 1))` | hesap‖arithmetic |
| `$1 $# "$@"` | 1. argüman, sayısı, hepsi‖argument 1, count, all |
| `$? $$ $!` | son sonuç, kendi no, arka plan no‖last result, own id, background id |

# Koşul ve döngü‖Conditions and loops
| kod‖code | doğruysa‖true when |
|---|---|
| `[[ -f $a ]]` | dosya; `-d` klasör, `-e` var‖file; `-d` folder, `-e` exists |
| `[[ -z $a ]]` | boş; `-n` dolu‖empty; `-n` not empty |
| `[[ $a == b* ]]` | desene uyuyor; `!=`‖matches the pattern; `!=` |
| `[[ $a =~ ^[0-9]+$ ]]` | düzenli ifade; `BASH_REMATCH`‖regular expression; `BASH_REMATCH` |
| `(( a > 5 ))` | sayı; `[ ]` içinde `-gt`‖number; `-gt` inside `[ ]` |
| `[[ -x $a && ! -L $a ]]` | çalıştırılabilir ve bağ değil‖executable and not a link |
| `a && b` | a başarılıysa b; `\|\|` değilse‖b if a succeeds; `\|\|` if not |
## Döngüler‖Loops
`for f in *.txt; do echo "$f"; done`
`for ((i = 0; i < 3; i++)); do echo $i; done`
`while IFS= read -r l; do echo "$l"; done < a.txt`
`case $a in x) echo 1 ;; *) echo 2 ;; esac`
`f() { local a=$1; return 0; }`

# Yönlendirme ve güvenli betik‖Redirection and safe scripts
| kod‖code | ne‖what |
|---|---|
| `x > a` | dosyaya; `>>` sonuna ekler‖to a file; `>>` appends |
| `x 2> a` | hatalar dosyaya‖errors to a file |
| `x > a 2>&1` | ikisi birden; sıra önemli‖both; the order matters |
| `x &> /dev/null` | hiçbiri‖neither |
| `x \| y` | çıktı → girdi‖output → input |
| `diff <(x) <(y)` | çıktıyı dosya gibi‖output as a file |
| `cat <<'S'` | S satırına kadar, açmadan‖up to the S line, not expanded |
| `set -euo pipefail` | hatada dur, tanımsızı reddet‖stop on errors, reject undefined |
| `trap 'rm -f "$t"' EXIT` | çıkarken temizle‖clean up on exit |
| `t=$(mktemp)` | geçici dosya‖temporary file |

# Diziler ve sürümler‖Arrays and versions
| kod‖code | ne‖what |
|---|---|
| `v=(a b "c d")` | dizi; `v+=(e)` ekler‖array; `v+=(e)` adds |
| `"${v[@]}"` | hepsi; `${#v[@]}` sayısı‖all; `${#v[@]}` the count |
| `"${v[@]:1:2}"` | 1'den 2 tane‖2 items from 1 |
| `declare -A m=([a]=1)` | sözlük; `"${!m[@]}"` anahtarlar‖dictionary; `"${!m[@]}"` keys @4.0 |
| `mapfile -t v < a.txt` | satırları diziye‖lines into an array @4.0 |
| `shopt -s globstar` | `**` alt klasörlere iner‖`**` goes into folders @4.0 |
| `[[ -v a ]]` | tanımlı mı‖is it set @4.2 |
| `declare -n r=a` | başka değişkene ad‖another name for a variable @4.3 |
| `${a@Q}` | tırnaklanmış hâli‖quoted form @4.4 |
| `$EPOCHSECONDS` | saniye olarak zaman‖time in seconds @5.0 |
| `${ echo a; }` | alt kabuk açmadan çıktı‖output without a subshell @5.3 |
macOS'un kendi bash'i 3.2'dir: bu sayfadaki etiketliler yok‖The bash of macOS is 3.2: the tagged lines are missing there
