---
title: Ruby
for: [rb, rake, gemspec]
versions: ruby
source: docs.ruby-lang.org · ruby/ruby NEWS
link: https://docs.ruby-lang.org/en/
---
# Metin ve sayı‖Text and numbers
| kod‖code | ne yapar‖what it does |
|---|---|
| `"Ad: #{x}"`‖`"Name: #{x}"` | çift tırnak değeri yazar, tek yazmaz‖double quotes expand, single do not |
| `s.size` | harf; `s.bytesize` bayt‖characters; `s.bytesize` bytes |
| `s[0, 3]` | baştan 3 harf; `s[-1]` son‖first 3; `s[-1]` is the last |
| `s.sub(/a/, "b")` | ilkini; `gsub` hepsini‖the first; `gsub` all |
| `s[/\d+/]` | uyan parça ya da nil‖the matching part or nil |
| `s.scan(/\d/)` | uyanların listesi‖list of all matches |
| `s.split(",")` | böler; tersi `v.join(",")`‖splits; reverse `v.join(",")` |
| `format("%05.1f", x)` | biçimler: `003.1`‖formats: `003.1` |
| `:ad`‖`:name` | simge: değişmeyen ad‖symbol: a fixed name |
| `%w[a b]` | `["a", "b"]`; `%i[a b]` simge‖`["a", "b"]`; `%i[a b]` symbols |
| `Integer("12")` | bozuksa hata; `to_i` 0 verir‖fails when bad; `to_i` gives 0 |
| `7 / 2` | 3, `-7 / 2` ise -4; `7.fdiv(2)` 3.5‖3, but `-7 / 2` is -4; `7.fdiv(2)` 3.5 |
| `x.clamp(1, 3)` | sınırlar arasında tutar‖keeps it in range |
Yalnızca `nil` ve `false` yanlıştır; `0` ve `""` doğrudur‖Only `nil` and `false` are false; `0` and `""` are true

# Dizi ve hash‖Arrays and hashes
| kod‖code | ne yapar‖what it does |
|---|---|
| `v << 4` | sona ekler; `v.pop` sondan alır‖appends; `v.pop` takes the last |
| `v.map { \|x\| x * 2 }` | dönüştürür; `map(&:to_s)` kısası‖transforms; short: `map(&:to_s)` |
| `v.select { \|x\| x > 1 }` | uyanlar; tersi `reject`‖matches; reverse `reject` |
| `v.find { \|x\| x > 1 }` | ilk uyan ya da nil‖first match or nil |
| `v.each_with_index { \|x, i\| p i }` | öğe önce, sıra sonra‖item first, then index |
| `v.reduce(0) { \|t, x\| t + x }` | biriktirir; toplam için `sum`‖accumulates; `sum` to add |
| `v.sort_by { \|x\| -x }` | anahtara göre; `max_by` da‖by a key; also `max_by` |
| `v.group_by(&:size)` | hash: anahtar → liste‖hash: key → list |
| `v.partition(&:odd?)` | uyanlar ve uymayanlar‖matches and the rest |
| `v.each_slice(2)` | ikişerli; `each_cons` kayar‖in pairs; `each_cons` slides |
| `h = {a: 1, "b" => 2}` | `a:` simge anahtardır‖`a:` is a symbol key |
| `h.fetch(:x, 0)` | yoksa 0; değersiz hata verir‖0 when missing; else an error |
| `h.dig(:a, :b)` | iç içe; yoksa nil‖nested; nil when missing |
| `h.each { \|k, x\| p k }` | anahtar ve değer‖key and value |
| `Hash.new { \|h, k\| h[k] = [] }` | her anahtara yeni liste‖a new list for every key |
`Hash.new([])` aynı listeyi paylaşır ve kaydetmez‖`Hash.new([])` shares one list and never stores it

# Yöntem, blok, sınıf‖Methods, blocks, classes
| kod‖code | ne yapar‖what it does |
|---|---|
| `def f(a, b = 2, *r, k:, o: 1, **h, &blk) = a` | bütün türleri‖every kind |
| `yield x if block_given?` | verilen bloğu çağırır‖calls the given block |
| `f = ->(x) { x * 2 }` | `f.call(3)` ya da `f.(3)`‖`f.call(3)` or `f.(3)` |
| `attr_accessor :ad`‖`attr_accessor :name` | okur ve yazar; `attr_reader`‖read and write; `attr_reader` |
| `@x` | nesnenin; `@@x` sınıfın‖the object's; `@@x` the class's |
| `class A < B; end` | üst sınıf; `super` onu çağırır‖parent; `super` calls it |
| `def self.f; end` | sınıfın yöntemi‖a method of the class |
| `include M` | nesneye; `extend M` sınıfa‖to objects; `extend M` to the class |
| `private` | altındakiler dışarıya kapalı‖everything below is hidden |
| `x&.ad`‖`x&.name` | nil ise nil‖nil when x is nil |
| `begin; f; rescue A => e; ensure; g; end` | hata; her durumda‖error; always |
| `raise ArgumentError, "x"` | hata verir; `retry` yeniden dener‖raises; `retry` tries again |
Sonu `?` olan soru sorar, `!` olan yerinde değiştirir‖Names ending in `?` ask, in `!` change in place

# Kalıp eşleme‖Pattern matching
```
case data
in {name: String => name, size: 1..9} if name != ""
  p name
in [first, *rest]
  p first, rest
in nil | []
  p :empty
end
```
Uyan yoksa `NoMatchingPatternError`; `else` ekle‖`NoMatchingPatternError` when nothing matches; add `else`

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `v.filter_map { \|x\| x if x }` | seçip dönüştürür‖selects and maps @2.7 |
| `v.tally` | kaç kez geçtiği‖how often each occurs @2.7 |
| `v.map { _1 * 2 }` | adsız parametre‖unnamed parameter @2.7 |
| `def f(x) = x * 2` | tek satırlık yöntem‖one line method @3.0 |
| `h => {a:}` | parçalar ya da hata verir‖takes apart or fails @3.0 |
| `h.except(:a)` | anahtarsız kopya‖copy without a key @3.0 |
| `{x:, y:}` | `{x: x, y: y}` @3.1 |
| `v.intersect?(w)` | ortak öğe var mı‖any item in common @3.1 |
| `P = Data.define(:x, :y)` | değişmez değer türü‖immutable value type @3.2 |
| `a.with(y: 3)` | değiştirerek kopya‖copy with changes @3.2 |
| `v.map { it * 2 }` | tek parametrenin adı‖name of the one parameter @3.4 |
| `v.rfind { \|x\| x > 1 }` | sondan ilk uyan‖first match from the end @4.0 |
