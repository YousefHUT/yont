---
title: JavaScript
for: [js, mjs, cjs, jsx, ts, mts, cts, tsx]
versions: ecmascript
source: MDN · ECMA-262 · typescriptlang.org
link: https://developer.mozilla.org/en-US/docs/Web/JavaScript
---
# Diziler‖Arrays
| kod‖code | ne yapar‖what it does |
|---|---|
| `v.map(f)` | dönüştürür‖changes each |
| `v.filter(f)` | süzer‖keeps the matches |
| `v.reduce((t, x) => t + x, 0)` | tek değere indirir‖reduces to one value |
| `v.find(f)` | ilk uyan; `findIndex` sırası‖first match; `findIndex` its index |
| `v.some(f)` | en az biri; `every` hepsi‖at least one; `every` all |
| `v.includes(x)` | içinde mi‖is it there |
| `v.slice(1, 3)` | parça, kopya‖part, a copy |
| `v.splice(1, 2)` | yerinde siler ve ekler‖removes and adds in place |
| `v.sort((a, b) => a - b)` | sayı sıralar; işlevsiz metin gibi sıralar‖sorts numbers; without it, as text |
| `v.at(-1)` | son öğe‖last item @ES2022 |
| `[...a, ...b]` | birleştirir‖joins |
| `v.flatMap(f)` | dönüştürüp düzleştirir‖maps, then flattens @ES2019 |
| `v.toSorted()` | kopyasını sıralar‖sorts a copy @ES2023 |
Yerinde değiştirir: push pop shift unshift splice sort reverse‖Change in place: push pop shift unshift splice sort reverse

# Nesne, eşitlik, async‖Objects, equality, async
| kod‖code | ne yapar‖what it does |
|---|---|
| `a?.b?.c` | yoksa `undefined`‖`undefined` when missing @ES2020 |
| `a ?? 0` | yalnızca null/undefined ise 0‖0 only for null/undefined @ES2020 |
| `a \|\| 0` | 0, "" ve false da 0 olur‖0, "" and false also become 0 |
| `({ ...a, x: 1 })` | kopyalar, x'i değiştirir‖copies, changes x |
| `Object.entries(a)` | [anahtar, değer] listesi‖list of [key, value] |
| `structuredClone(a)` | derin kopya‖deep copy |
| `===` | tür dönüştürmeden eşit; `==` kullanma‖equal without conversion; avoid `==` |
| `Number.isNaN(x)` | NaN === NaN false'tur‖NaN === NaN is false |
| `await Promise.all(v)` | hepsi; biri bozulursa hata‖all; one failure fails it |
| `await Promise.allSettled(v)` | hepsinin sonucu‖every result @ES2020 |
| `for (const x of v) {}` | değerler; `in` anahtarlar‖values; `in` gives keys |
Yanlış sayılanlar: false 0 "" null undefined NaN‖Falsy: false 0 "" null undefined NaN
`() => {}` kendi `this`'ini kurmaz, dıştakini kullanır‖`() => {}` has no own `this`, it uses the outer one

# TypeScript
| yazım‖syntax | anlamı‖meaning |
|---|---|
| `string \| number` | ikisinden biri‖either one |
| `A & B` | ikisi birden‖both |
| `x?: number` | olmayabilir‖may be missing |
| `Partial<T>` | hepsi isteğe bağlı; `Required` tersi‖all optional; `Required` the reverse |
| `Pick<T, "a">` | seçilen alanlar; `Omit` çıkarır‖chosen fields; `Omit` removes |
| `Record<string, number>` | anahtar → değer‖key → value |
| `ReturnType<typeof f>` | f'nin döndürdüğü‖what f returns |
| `keyof T` | alan adları‖field names |
| `x as const` | değişmez, dar tür‖constant, narrow type |
| `unknown` | kullanmadan denetle; `any` denetlemez‖check before use; `any` never checks |
| `x is string` | tür denetleyen fonksiyon‖function that checks a type |
| `x satisfies T` | uyar ama türü daraltmaz‖matches T, keeps its own type @TS4.9 |
| `<const T>(x: T)` | değeri olduğu gibi çıkarır‖infers the exact value @TS5.0 |

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `async () => { await 0 }` | async / await @ES2017 |
| `try {} catch {}` | hata adı gerekmez‖no error name needed @ES2019 |
| `await import("fs")` | gerekince yükler‖loads when needed @ES2020 |
| `10n ** 20n` | BigInt @ES2020 |
| `s.replaceAll("a", "b")` | hepsini değiştirir‖replaces all @ES2021 |
| `a ??= 1` | boşsa atar‖sets if empty @ES2021 |
| `class A { #gizli = 1 }` | gizli alan‖private field @ES2022 |
| `Object.hasOwn(a, "x")` | kendi alanı mı‖is it its own field @ES2022 |
| `new Error("x", { cause: e })` | nedeni taşır‖carries the cause @ES2022 |
| `v.findLast(f)` | sondan arar‖searches from the end @ES2023 |
| `v.with(0, 9)` | bir öğesi değişmiş kopya‖copy with one item changed @ES2023 |
| `Object.groupBy(v, f)` | gruplar‖groups @ES2024 |
| `Promise.withResolvers()` | promise, resolve, reject @ES2024 |
| `new Set(a).union(new Set(b))` | küme işlemleri‖set operations @ES2025 |
| `v.values().map(f)` | yineleyici yöntemleri‖iterator methods @ES2025 |
