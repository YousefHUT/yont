---
title: Java
for: [java]
versions: java
source: docs.oracle.com/javase · openjdk.org JEP
link: https://docs.oracle.com/en/java/javase/
---
# Metin ve sayı‖Text and numbers
| kod‖code | ne yapar‖what it does |
|---|---|
| `a.equals(b)` | metin karşılaştırma; `==` aynı nesne mi‖compares text; `==` is identity |
| `s.substring(1, 3)` | 3 dahil değil‖3 is not included |
| `s.split(",")` | düzenli ifade alır; nokta `"\\."`‖takes a regex; a dot is `"\\."` |
| `String.join(",", v)` | birleştirir‖joins |
| `s.strip()` | baştaki ve sondaki boşluğu atar‖drops outer spaces |
| `String.format("%05.1f", x)` | biçimler: `003.1`‖formats: `003.1` |
| `Integer.parseInt(s)` | bozuksa `NumberFormatException`‖`NumberFormatException` when bad |
| `7 / 2` | 3; biri `2.0` ise 3.5‖3; 3.5 if one is `2.0` |
| `(int) 3.9` | 3; yuvarlamak için `Math.round`‖3; `Math.round` to round |
| `Math.floorMod(-1, 5)` | 4; `-1 % 5` ise -1‖4; `-1 % 5` is -1 |
| `Math.clamp(x, 0, 10)` | sınırlar arasında tutar‖keeps it in range @21 |
| `var b = new StringBuilder();` | döngüde metin eklerken‖for appending in a loop |

# Liste, eşlem, akış‖Lists, maps, streams
| kod‖code | ne yapar‖what it does |
|---|---|
| `List.of(1, 2, 3)` | değişmez liste; null alamaz‖fixed list; no nulls |
| `new ArrayList<>(v)` | değişebilen kopya‖a copy you can change |
| `v.removeIf(x -> x < 0);` | koşula uyanları siler‖removes the matches |
| `v.sort(Comparator.comparing(P::name));` | `.reversed()`, `.thenComparing(…)` |
| `m.getOrDefault(k, 0)` | yoksa 0‖0 when missing |
| `m.merge(k, 1, Integer::sum);` | sayaç‖counter |
| `m.computeIfAbsent(k, x -> new ArrayList<>()).add(v);` | gruplar‖groups |
| `for (var e : m.entrySet()) {}` | `e.getKey()`, `e.getValue()` |
| `v.stream().filter(x -> x > 1).map(f).toList()` | değişmez‖fixed list @16 |
| `s.collect(Collectors.groupingBy(P::kind))` | anahtar → liste‖key → list |
| `v.stream().mapToInt(P::age).sum()` | `max`, `average` da‖also `max`, `average` |
| `s.findFirst().orElse(null)` | `Optional` içinden‖out of an `Optional` |
| `int[] a = {1, 2};` | `Arrays.toString(a)` yazdırır‖`Arrays.toString(a)` prints it |
Döngüde listeden silmek hata verir; `removeIf` kullan‖Removing inside a loop fails; use `removeIf`

# Sınıf ve hata‖Classes and errors
| kod‖code | ne yapar‖what it does |
|---|---|
| `class A extends B implements C {}` | tek üst sınıf, çok arayüz‖one parent, many interfaces |
| `@Override` | üstte yoksa derlenmez‖fails if the parent lacks it |
| `static final int N = 1;` | sabit‖constant |
| `enum R { RED, BLUE }` | `R.valueOf("RED")`, `R.values()` |
| `interface F { int f(int x); }` | tek yöntemliyse lambda olur‖one method: a lambda fits |
| `<T extends Comparable<T>> T max(List<T> v) { return null; }` | genel‖generic |
| `try (var r = open()) { }` | bitince kapatır‖closes it at the end |
| `try { } catch (A \| B e) { } finally { }` | iki tür birden‖two types at once |
| `throw new IllegalStateException("x");` | `throws` istemez‖needs no `throws` |
| `Objects.requireNonNull(x)` | null ise hemen hata‖fails at once on null |
Erişim: `private` sınıf · yazmazsan paket · `protected` alt sınıf · `public`‖Access: `private` class · none package · `protected` subclass · `public`
Metin ve nesne alanları kopyalanmaz, adresleri paylaşılır‖Object fields are not copied, they are shared

# Dosya ve iş parçacığı‖Files and threads
| kod‖code | ne yapar‖what it does |
|---|---|
| `Files.readString(Path.of("a.txt"))` | bütün dosya, UTF-8‖whole file, UTF-8 |
| `Files.writeString(p, s);` | yazar; `Files.lines(p)` satır satır‖writes; `Files.lines(p)` by line |
| `Files.createDirectories(p);` | varsa sorun yok‖fine if it exists |
| `synchronized (o) { }` | aynı anda tek iş parçacığı‖one thread at a time |
| `volatile boolean stop;` | değişiklik hemen görünür‖changes are seen at once |
| `CompletableFuture.supplyAsync(f)` | `.thenAccept(x -> …)` |
| `new ConcurrentHashMap<>()` | çok iş parçacığıyla güvenli‖safe with many threads |
| `Thread.startVirtualThread(r);` | hafif iş parçacığı‖light thread @21 |

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `var v = new ArrayList<String>();` | türü sağdan alır‖type from the right @10 |
| `int n = switch (x) { case 1, 2 -> 5; default -> 0; };` | değer‖value @14 |
| `var s = """` | çok satırlı metin; sonu `"""`‖text block; ends with `"""` @15 |
| `record P(String name, int age) {}` | değişmez veri‖fixed data @16 |
| `if (o instanceof String s) { }` | sorar ve dönüştürür‖asks and casts @16 |
| `sealed interface S permits A, B {}` | alt türleri sınırlar‖limits subtypes @17 |
| `switch (o) { case P(var n, var a) -> f(n); default -> g(); }` | @21 |
| `v.getFirst()` | `getLast`, `reversed` da‖also `getLast`, `reversed` @21 |
| `catch (Exception _) { }` | kullanılmayan ad‖unused name @22 |
| `/// **Markdown** açıklama`‖`/// **Markdown** docs` | belge yorumu‖doc comment @23 |
| `s.gather(Gatherers.windowFixed(3))` | üçerli akış‖stream in threes @24 |
| `void main() { IO.println("a"); }` | sınıf yazmadan program‖program without a class @25 |
| `import module java.base;` | paketleri topluca alır‖imports its packages @25 |
