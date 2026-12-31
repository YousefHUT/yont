---
title: PHP
for: [php, phtml]
versions: php
source: php.net/manual · php-src UPGRADING
link: https://www.php.net/manual/en/
---
# Metin ve dizi‖Text and arrays
| kod‖code | ne yapar‖what it does |
|---|---|
| `"Ad: {$a['x']}"`‖`"Name: {$a['x']}"` | çift tırnak değeri yazar, tek yazmaz‖double quotes expand, single do not |
| `$s . 'x'` | birleştirir; `+` sayı toplar‖joins; `+` adds numbers |
| `explode(',', $s)` | böler; tersi `implode(',', $v)`‖splits; reverse `implode(',', $v)` |
| `strlen($s)` | bayt; harf için `mb_strlen`‖bytes; `mb_strlen` for characters |
| `sprintf('%05.1f', $x)` | biçimler: `003.1`‖formats: `003.1` |
| `preg_match('/(\d+)/', $s, $m)` | 1 ya da 0; `$m[1]` ilk grup‖1 or 0; `$m[1]` first group |
| `$v[] = 4;` | sona ekler‖appends |
| `['a' => 1, 'b' => 2]` | anahtarlı; sırası korunur‖keyed; keeps its order |
| `isset($v['a'])` | var ve null değil‖exists and is not null |
| `in_array(3, $v, true)` | `true`: tür de aynı olmalı‖`true`: the type must match too |
| `array_map(fn($x) => $x * 2, $v)` | önce fonksiyon‖function first |
| `array_filter($v, fn($x) => $x)` | önce dizi; anahtarlar kalır‖array first; keys stay |
| `usort($v, fn($a, $b) => $a <=> $b);` | yerinde sıralar‖sorts in place |
| `['a' => $x] = $v;` | parçalara ayırır‖takes it apart |
| `foreach ($v as $k => $x) {}` | anahtar ve değer‖key and value |
Diziler kopyalanır, nesneler paylaşılır‖Arrays are copied, objects are shared
`foreach ($v as &$x)` sonrası `unset($x)` yaz: bağ kalır‖After `foreach ($v as &$x)` write `unset($x)`: the reference stays

# Karşılaştırma, hata, tür‖Comparing, errors, types
| kod‖code | ne yapar‖what it does |
|---|---|
| `$a === $b` | tür de aynı; `"1" == "01"` doğrudur‖same type too; `"1" == "01"` is true |
| `$a ?? 'x'` | yoksa ya da null ise `'x'`‖`'x'` when missing or null |
| `$a ??= 'x';` | yalnızca boşsa atar‖assigns only when null |
| `$a ?: 'x'` | 0, `''` ve `[]` de boş sayılır‖0, `''` and `[]` count as empty |
| `$a <=> $b` | -1, 0 ya da 1‖-1, 0 or 1 |
| `intdiv(7, 2)` | 3; `7 / 2` ise 3.5‖3; `7 / 2` is 3.5 |
| `declare(strict_types=1);` | dosyanın ilk satırı; tür çevirmez‖first line; no type juggling |
| `function f(?int $a, int ...$r): void {}` | null olabilir; kalanlar‖may be null; the rest |
| `fn($x) => $x + $n` | dıştaki `$n`'yi görür‖sees the outer `$n` |
| `function ($x) use (&$n) {}` | dıştaki açıkça verilir‖outer names are listed |
| `try {} catch (A \| B $e) {} finally {}` | iki tür birden‖two types at once |
| `throw new RuntimeException('x');` | `Throwable` hepsini yakalar‖`Throwable` catches everything |

# Sınıf‖Classes
| kod‖code | ne yapar‖what it does |
|---|---|
| `class A extends B implements C {}` | tek üst sınıf, çok arayüz‖one parent, many interfaces |
| `$this->x` | nesnenin alanı; `$` yalnız başta‖a field; `$` only in front |
| `self::X` | sabit; `static::` alt sınıfı görür‖constant; `static::` sees the subclass |
| `parent::__construct();` | kendiliğinden çağrılmaz‖is not called by itself |
| `$a instanceof A` | türü sorar‖asks for the type |
| `trait T {}` | sınıfa `use T;` ile eklenir‖added to a class with `use T;` |
| `__get` `__set` `__call` | olmayan ad kullanılınca‖when a missing name is used |
| `__toString` `__invoke` | metin olarak; fonksiyon gibi‖as text; like a function |
| `namespace App;` | `use App\Model\Tas;` ile kısalt‖shorten with `use App\Model\Tas;` |

# Web ve veritabanı‖Web and database
| kod‖code | ne yapar‖what it does |
|---|---|
| `$_GET['q'] ?? ''` | `$_POST`, `$_COOKIE`, `$_SERVER` |
| `htmlspecialchars($s)` | sayfaya yazmadan önce‖before printing into a page |
| `json_decode($s, true)` | dizi verir; `true` olmazsa nesne‖array; an object without `true` |
| `header('Location: /');` | ardından `exit;` yaz‖write `exit;` after it |
| `session_start();` | sonra `$_SESSION`‖then `$_SESSION` |
| `$q = $db->prepare('SELECT * FROM t WHERE id = ?');` | sorgu‖query |
| `$q->execute([$id]);` | değer ayrı gider: enjeksiyon olmaz‖sent apart: no injection |
| `$q->fetchAll(PDO::FETCH_ASSOC)` | satırlar, sütun adıyla‖rows by column name |
| `password_hash($p, PASSWORD_DEFAULT)` | denetimi `password_verify`‖checked by `password_verify` |
| `file_get_contents('php://input')` | isteğin ham gövdesi‖raw body of the request |

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `match($x) { 1, 2 => 'a', default => 'b' }` | değer verir; `===`‖gives a value; `===` @8.0 |
| `$a?->b?->c` | null ise durur‖stops at null @8.0 |
| `f(boy: 3)`‖`f(size: 3)` | adıyla argüman‖named argument @8.0 |
| `str_contains($s, 'a')` | `str_starts_with` de‖also `str_starts_with` @8.0 |
| `function f(int\|string $a) {}` | birkaç tür‖several types @8.0 |
| `enum R: string { case A = 'a'; }` | `R::from('a')` @8.1 |
| `strlen(...)` | fonksiyonun kendisi‖the function itself @8.1 |
| `final readonly class A {}` | alanlar bir kez yazılır‖fields are written once @8.2 |
| `class A { const int X = 1; }` | türü yazılı sabit‖typed constant @8.3 |
| `json_validate($s)` | çözmeden denetler‖checks without decoding @8.3 |
| `class A { public private(set) int $s = 0; }` | dışarıdan okunur‖read only outside @8.4 |
| `class A { public string $a { set => trim($value); } }` | kanca‖hook @8.4 |
| `array_find($v, fn($x) => $x > 2)` | ilk uyan‖first match @8.4 |
| `new A()->f()` | parantez gerekmez‖no parentheses needed @8.4 |
| `$s \|> trim(...) \|> strlen(...)` | soldan sağa akış‖left to right pipe @8.5 |
| `array_first($v)` | `array_last` da‖also `array_last` @8.5 |
| `clone($a, ['x' => 9])` | değiştirerek kopya‖copy with changes @8.5 |
`readonly` alanı `clone(…)` ile yalnızca sınıfın içi değiştirir‖Only code inside the class can change a `readonly` field with `clone(…)`
