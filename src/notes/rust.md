---
title: Rust
for: [rs]
versions: rust
source: doc.rust-lang.org
link: https://doc.rust-lang.org/std/
---
# Sahiplik ve türler‖Ownership and types
| yazım‖syntax | anlamı‖meaning |
|---|---|
| `&T` | okumak için ödünç; istediğin kadar‖borrowed for reading; as many as you like |
| `&mut T` | değiştirmek için; aynı anda tek‖for changing; one at a time |
| `T` | taşınır; `Copy` ise kopyalanır‖moved; copied if `Copy` |
| `&str` | metin parçası; sahibi `String`‖text slice; the owner is `String` |
| `&[T]` | dizi parçası; sahibi `Vec<T>`‖array slice; the owner is `Vec<T>` |
| `Box<T>` | öbekte tek sahip‖on the heap, one owner |
| `Rc<T>` | çok sahip, tek iş parçacığı; `Arc` çok‖many owners, one thread; `Arc` many |
| `RefCell<T>` | kuralı çalışırken denetler‖checks the rule at run time |
| `Mutex<T>` | iş parçacıkları arasında değiştirme‖change across threads |
| `impl Trait` | tek tür, derlemede belli‖one type, known at compile time |
| `dyn Trait` | türü çalışırken belli: `Box<dyn Trait>`‖type known at run time: `Box<dyn Trait>` |
| `'a` | ödünçün ömrü; `'static` hep‖lifetime of a borrow; `'static` forever |

# Option ve Result‖Option and Result
| kod‖code | ne yapar‖what it does |
|---|---|
| `x?` | hata ya da `None` ise hemen döner‖returns early on error or `None` |
| `x.unwrap_or(0)` | yoksa 0; `unwrap_or_else(f)` hesaplar‖else 0; `unwrap_or_else(f)` computes |
| `x.map(f)` | içini dönüştürür‖changes the inside |
| `x.and_then(f)` | f de Option ya da Result verir‖f also gives an Option or Result |
| `x.ok_or(e)` | Option → Result |
| `r.ok()` | Result → Option |
| `r.map_err(f)` | hatayı dönüştürür‖changes the error |
| `x.as_deref()` | Option<String> → Option<&str> |
| `x.take()` | alır, yerine `None` bırakır‖takes it, leaves `None` |
| `x.is_some_and(f)` | var ve koşula uyuyor‖present and matches @1.70 |
| `x.is_none_or(f)` | yok ya da uyuyor‖absent or matches @1.82 |
| `if let Some(v) = x {}` | varsa‖if present |
| `let Some(v) = x else { return };` | yoksa çık‖leave if absent @1.65 |
| `matches!(x, Some(1..=9))` | desene uyuyor mu‖does it match the pattern |

# Yineleyiciler ve metin‖Iterators and text
| kod‖code | ne yapar‖what it does |
|---|---|
| `v.iter()` | &T; `iter_mut()` &mut T, `into_iter()` T |
| `.collect::<Vec<_>>()` | toplar; `String`, `HashMap` da olur‖gathers; also `String`, `HashMap` |
| `.filter_map(f)` | `None`'ları atar‖drops `None` |
| `.fold(0, f)` | tek değere indirir‖reduces to one value |
| `.position(f)` | ilk uyanın sırası‖index of the first match |
| `.max_by_key(f)` | en büyük; `min_by_key`‖largest; `min_by_key` |
| `v.windows(2)` | kayan pencere; `chunks(3)` gruplar‖sliding window; `chunks(3)` groups |
| `v.retain(f)` | uymayanları siler‖removes the ones that do not match |
| `v.sort_by_key(f)` | sıralar; ters: `cmp::Reverse`‖sorts; reversed: `cmp::Reverse` |
| `s.split_once('=')` | Option<(önce, sonra)>‖Option<(before, after)> |
| `s.parse::<i32>()` | Result<i32, _> |
| `format!("{x:>8.2}")` | sağa yaslı, 2 ondalık‖right-aligned, 2 decimals @1.58 |
| `format!("{x:#?}")` | ayrıntılı, çok satırlı‖detailed, many lines @1.58 |
| `s.chars().rev()` | harfler; `s.len()` bayt sayar‖characters; `s.len()` counts bytes |

# Sürüm sürüm: dil‖Version by version: language
| kod‖code | ne‖what |
|---|---|
| `println!("{x}")` | metinde değişken‖variable inside the text @1.58 |
| `type Item<'a>;` | trait'te ömürlü tür (GAT)‖trait type with a lifetime (GAT) @1.65 |
| `async fn` | trait içinde‖inside a trait @1.75 |
| `c"metin"` | C metni, `&CStr`‖C string, `&CStr` @1.77 |
| `const { … }` | derlemede hesaplanan blok‖block computed at compile time @1.79 |
| `#[expect(lint)]` | uyarı çıkmazsa uyarır‖warns if the warning is missing @1.81 |
| `async \|x\| {}` | async kapanış‖async closure @1.85 |
| `edition = "2024"` | yeni sürüm kuralları‖new edition rules @1.85 |
| `&dyn Alt → &dyn Üst` | üst trait'e çevirme‖converting to the parent trait @1.86 |
| `if let Some(a) = x && a > 0 {}` | zincir, edition 2024‖chain, edition 2024 @1.88 |

# Sürüm sürüm: kitaplık‖Version by version: library
| kod‖code | ne‖what |
|---|---|
| `thread::scope` | yereli ödünç alan iş parçacığı‖threads borrowing locals @1.63 |
| `OnceLock` | bir kez kurulan değer‖value set once @1.70 |
| `div_ceil` | yukarı yuvarlayan bölme‖division rounding up @1.73 |
| `inspect_err` | hataya bakar, dokunmaz‖looks at the error, keeps it @1.76 |
| `LazyLock` | ilk kullanımda kurulur‖set up on first use @1.80 |
| `repeat_n` | n kez‖n times @1.82 |
| `get_disjoint_mut` | iki öğeye birden `&mut`‖`&mut` to two items at once @1.86 |
| `as_chunks` | sabit boylu parçalar‖chunks of fixed size @1.88 |
