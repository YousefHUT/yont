---
title: C#
for: [cs, csx]
versions: c#
source: learn.microsoft.com/dotnet/csharp
link: https://learn.microsoft.com/dotnet/csharp/
---
# Koleksiyonlar ve LINQ‖Collections and LINQ
| kod‖code | ne yapar‖what it does |
|---|---|
| `var v = new List<int> { 1, 2 };` | liste‖list |
| `d.TryGetValue(k, out var x)` | yoksa false‖false when missing |
| `d.GetValueOrDefault(k)` | yoksa varsayılan‖default when missing |
| `v.Where(x => x > 1)` | süzer‖filters |
| `v.Select(x => x * 2)` | dönüştürür‖changes each |
| `v.OrderBy(x => x)` | sıralar; `OrderByDescending`‖sorts; `OrderByDescending` |
| `v.GroupBy(x => x % 2)` | gruplar‖groups |
| `v.FirstOrDefault()` | ilk ya da varsayılan‖first or default |
| `v.Any(x => x > 1)` | en az biri; `All` hepsi‖at least one; `All` every one |
| `v.ToDictionary(x => x)` | sözlük yapar; `ToList`‖makes a dictionary; `ToList` |
| `v[^1]` | son öğe; `v[1..3]` dizide parça‖last item; `v[1..3]` slices arrays @8 |
| `int[] w = [1, 2, ..v];` | koleksiyon ifadesi‖collection expression @12 |
LINQ tembeldir: `ToList()` olmadan her gezişte yeniden çalışır‖LINQ is lazy: without `ToList()` it runs again on every pass

# Metin, null, async‖Text, null, async
| kod‖code | ne yapar‖what it does |
|---|---|
| `$"{x:F2}"` | iki ondalık; `N0` binlik, `X4` onaltılık‖two decimals; `N0` thousands, `X4` hex |
| `$"{x,8}"` | sağa yaslı 8; `-8` sola‖right-aligned 8; `-8` left |
| `$"{t:yyyy-MM-dd HH:mm}"` | tarih‖date |
| `@"C:\yol"`‖`@"C:\path"` | kaçışsız‖no escapes |
| `s?.Length` | null ise null |
| `s ?? "yok"`‖`s ?? "none"` | null ise öteki‖the other if null |
| `s ??= "a";` | null ise atar‖sets if null @8 |
| `s!` | null değil, uyarma‖not null, no warning @8 |
| `s is { Length: > 3 }` | özelliğe bakan desen‖pattern on a property @9 |
| `await Task.WhenAll(a, b)` | hepsini bekler‖waits for all |
| `await using var x = f();` | kapanışı da bekler‖also awaits the closing @8 |
`.Result` ve `.Wait()` kilitlenebilir; `await` kullan‖`.Result` and `.Wait()` can deadlock; use `await`
`async void` yalnızca olaylarda‖`async void` only for events

# Sınıflar‖Classes
| kod‖code | ne‖what |
|---|---|
| `public int X { get; private set; }` | dışarıdan salt okunur‖read-only from outside |
| `public int X { get; init; }` | yalnızca kurarken‖only while creating @9 |
| `public required int X { get; set; }` | verilmesi zorunlu‖must be given @11 |
| `record Nokta(int X, int Y);`‖`record Point(int X, int Y);` | değere göre eşit‖equal by value @9 |
| `p with { X = 1 }` | değiştirilmiş kopya‖changed copy @9 |
| `record struct N(int X);` | yığında duran record‖record as a value type @10 |
| `class A(int x) { }` | sınıf başında kurucu‖constructor in the class line @12 |
| `sealed` | türetilemez‖cannot be inherited |
| `virtual` | değiştirilebilir; `override` değiştirir‖may be replaced; `override` replaces |
| `internal` | aynı derleme içinde‖inside the same assembly |
| `ref` | başvuruyla; `out` yazılacak, `in` okunur‖by reference; `out` to write, `in` to read |
`struct` kopyalanır, `class` başvurudur‖A `struct` is copied, a `class` is a reference

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what | .NET |
|---|---|---|
| `x switch { 1 => "a", _ => "b" }` | değer döndüren switch‖switch with a value | 3 @8 |
| `using var f = File.OpenRead(p);` | bloksuz using‖using without a block | 3 @8 |
| `Console.WriteLine(1);` | `Main` gerekmez‖`Main` not needed | 5 @9 |
| `List<int> v = new();` | tür bir kez‖the type once | 5 @9 |
| `namespace A;` | dosya boyu‖for the whole file | 6 @10 |
| `global using System.Text;` | bütün projede‖in the whole project | 6 @10 |
| `var s = """a "b" c""";` | ham metin‖raw text | 7 @11 |
| `v is [1, .., 9]` | liste deseni‖list pattern | 7 @11 |
| `using N = (int X, int Y);` | her türe ad‖a name for any type | 8 @12 |
| `void F(params List<int> v) { }` | params koleksiyonu‖params collection | 9 @13 |
| `get => field;` | alan yazmadan özellik‖property without a field | 10 @14 |
| `a?.X = 1;` | null değilse atar‖sets if not null | 10 @14 |
| `extension(string s) { }` | uzantı üyeleri‖extension members | 10 @14 |
