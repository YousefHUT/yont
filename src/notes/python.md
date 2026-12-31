---
title: Python
for: [py, pyi, pyw]
versions: python
source: docs.python.org
link: https://docs.python.org/3/
---
# Metin ve biçim‖Text and format
| kod‖code | sonuç‖result |
|---|---|
| `f"{x:.2f}"` | 3.14 iki ondalık‖3.14 two decimals |
| `f"{x:>8}"` | sağa yaslı; `<` sol, `^` orta‖right-aligned; `<` left, `^` center |
| `f"{n:,}"` | 1,234,567 |
| `f"{n:08b}"` | ikili, 8 hane; `x` onaltılık‖binary, 8 digits; `x` hexadecimal |
| `f"{x=}"` | x=3 biçiminde yazar‖prints as x=3 @3.8 |
| `f"{x!r}"` | repr |
| `s.split(",")` | parçalara böler; boşsa her boşluktan‖splits; empty means any space |
| `",".join(v)` | birleştirir (metin listesi)‖joins (a list of strings) |
| `s.strip()` | baş ve sondaki boşluk‖spaces at both ends |
| `s.removeprefix("a")` | baştan siler‖removes from the start @3.9 |
| `s.partition("=")` | önce, ayraç, sonra‖before, separator, after |
| `s[::-1]` | tersi‖reversed |
| `s.encode()` | bytes; tersi `decode()`‖bytes; the reverse is `decode()` |

# Koleksiyonlar‖Collections
| kod‖code | ne yapar‖what it does |
|---|---|
| `v[-1]` | son öğe‖last item |
| `v[1:4]` | 1, 2, 3. sıradakiler‖items 1, 2 and 3 |
| `v.append(x)` | ekler; `extend` listeyi ekler‖adds; `extend` adds a list |
| `sorted(v, key=len)` | yeni liste; `v.sort()` yerinde‖new list; `v.sort()` in place |
| `[f(x) for x in v if x]` | süzerek dönüştürür‖maps and filters |
| `d.get(k, 0)` | yoksa 0‖0 when missing |
| `d.setdefault(k, []).append(x)` | gruplar‖groups |
| `d1 \| d2` | birleştirir, sağdaki kazanır‖merges, the right one wins @3.9 |
| `for k, v in d.items(): pass` | anahtar ve değer‖key and value |
| `for i, x in enumerate(v): pass` | sıra ve öğe‖index and item |
| `zip(a, b, strict=True)` | boylar farklıysa hata‖error if lengths differ @3.10 |
| `first, *rest = v` | ilk ve kalanı‖first and the rest |
| `a & b` | küme kesişimi; `\|` birleşim, `-` fark‖set intersection; `\|` union, `-` difference |
| `any(x > 0 for x in v)` | en az biri; `all` hepsi‖at least one; `all` every one |

# Fonksiyon, sınıf, dosya‖Functions, classes, files
| kod‖code | ne yapar‖what it does |
|---|---|
| `def f(a, /, b, *, c=1): pass` | a sıralı, c adıyla‖a by position, c by name @3.8 |
| `def f(*args, **kw): pass` | kalan argümanlar‖remaining arguments |
| `lambda x: x + 1` | adsız fonksiyon‖unnamed function |
| `@dataclass(slots=True)` | alanlardan sınıf‖class from fields @3.10 |
| `@property` | çağrısız okunur‖read without a call |
| `@staticmethod` | self almaz; `@classmethod` cls alır‖no self; `@classmethod` gets cls |
| `@functools.cache` | sonucu saklar‖remembers results @3.9 |
| `with open(p, encoding="utf-8") as f: pass` | kendiliğinden kapanır‖closes by itself |
| `Path(p).read_text()` | bütün dosya; `pathlib`‖the whole file; `pathlib` |
| `raise ValueError("x") from e` | nedenini saklar‖keeps the cause |
| `if __name__ == "__main__": pass` | doğrudan çalışınca‖when run directly |
`except E as e:` · `else:` hata yoksa · `finally:` her durumda‖`except E as e:` · `else:` if no error · `finally:` always
Varsayılan argüman bir kez kurulur: `def f(v=[])` paylaşılır‖A default is built once: `def f(v=[])` is shared

# Sürüm sürüm: dil‖Version by version: language
| kod‖code | ne‖what |
|---|---|
| `if (n := len(v)) > 9: pass` | ifade içinde atama‖assignment inside an expression @3.8 |
| `def f(v: list[int]): pass` | `typing.List` gerekmez‖`typing.List` not needed @3.9 |
| `match x:` | desenle ayırma, `case`‖pattern matching, `case` @3.10 |
| `def f(a: int \| None): pass` | `Optional` yerine‖instead of `Optional` @3.10 |
| `except* ValueError:` | hata grupları‖exception groups @3.11 |
| `type Ad = list[int]` | tür adı‖type name @3.12 |
| `def ilk[T](v: list[T]) -> T: pass` | genel tür‖generic @3.12 |
| `f"{", ".join(v)}"` | f-string'de aynı tırnak‖same quotes inside an f-string @3.12 |
| `def f[T = int](x: T): pass` | varsayılan tür‖default type @3.13 |
| `t"{ad}"` | şablon metin‖template string @3.14 |
| `except ValueError, TypeError:` | parantezsiz (`as` yoksa)‖no parentheses (without `as`) @3.14 |

# Sürüm sürüm: kitaplık‖Version by version: library
| kod‖code | ne‖what |
|---|---|
| `math.prod(v)` | çarpım‖product @3.8 |
| `zoneinfo.ZoneInfo("Europe/Istanbul")` | saat dilimi‖time zone @3.9 |
| `itertools.pairwise(v)` | komşu ikililer‖neighboring pairs @3.10 |
| `tomllib.loads(s)` | TOML okur‖reads TOML @3.11 |
| `asyncio.TaskGroup()` | görev grubu‖task group @3.11 |
| `typing.Self` | sınıfın kendisi‖the class itself @3.11 |
| `itertools.batched(v, 3)` | üçerli gruplar‖groups of three @3.12 |
| `typing.override` | üst sınıfı değiştirir‖overrides the parent @3.12 |
| `copy.replace(x, a=1)` | değiştirilmiş kopya‖changed copy @3.13 |
| `compression.zstd` | Zstandard @3.14 |
| `imp` | `importlib` kullan‖use `importlib` @<3.12 |
| `distutils` | `setuptools` kullan‖use `setuptools` @<3.12 |
| `cgi` | `telnetlib`, `crypt` de yok‖also gone: `telnetlib`, `crypt` @<3.13 |
