---
title: Go
for: [go]
versions: go
source: go.dev/ref/spec · go.dev/doc/devel/release
link: https://go.dev/doc/
---
# Dilim, eşlem, metin‖Slices, maps, text
| kod‖code | ne yapar‖what it does |
|---|---|
| `v = append(v, 1, 2)` | sonuç geri atanmalı‖the result must be assigned |
| `v[1:3]` | aynı belleği paylaşır‖shares the same memory |
| `make([]int, 0, 10)` | boy 0, yer 10‖length 0, room for 10 |
| `copy(b, a)` | kopyalar, sayı döner‖copies, returns the count |
| `x, ok := m[k]` | yoksa ok false‖ok is false when missing |
| `delete(m, k)` | siler; yoksa sorun yok‖removes; fine if missing |
| `for i, x := range v {}` | sıra ve kopya öğe‖index and a copy of the item |
| `for i, r := range "çay" {}` | harfler; i bayt yeri‖characters; i is the byte position |
| `[]rune(s)` | harflere böler; `len(s)` bayttır‖into characters; `len(s)` is bytes |
| `strings.Split(s, ",")` | böler; `Fields` boşluktan‖splits; `Fields` by space |
| `strconv.Atoi(s)` | sayı ve hata; tersi `Itoa`‖number and error; reverse `Itoa` |
`nil` eşleme yazmak çöker; `make(map[string]int)` ile kur‖Writing to a `nil` map panics; build it with `make(map[string]int)`

# Hata, arayüz, eşzamanlılık‖Errors, interfaces, concurrency
| kod‖code | ne yapar‖what it does |
|---|---|
| `if err != nil { return err }` | hatayı yukarı verir‖passes the error up |
| `fmt.Errorf("aç: %w", err)`‖`fmt.Errorf("open: %w", err)` | sarar; `%w` nedeni saklar‖wraps; `%w` keeps the cause |
| `errors.Is(err, io.EOF)` | zincirde bu hata var mı‖is this error in the chain |
| `errors.As(err, &e)` | zincirde bu tür var mı‖is this type in the chain |
| `defer f.Close()` | fonksiyon biterken, tersten‖at the end, in reverse order |
| `x, ok := i.(string)` | arayüzün içindeki tür‖the type inside an interface |
| `go f()` | goroutine başlatır‖starts a goroutine |
| `ch := make(chan int, 3)` | kanal, 3'lük tampon‖channel, buffer of 3 |
| `x, ok := <-ch` | kapandıysa ok false‖ok is false when closed |
| `select {}` | hazır olan kanal; `default` beklemez‖the ready channel; `default` never waits |
Kapalı kanala yazmak çöker; kanalı gönderen kapatır‖Sending on a closed channel panics; the sender closes it
Büyük harfle başlayan ad paketin dışından görünür‖A name starting with a capital is visible outside the package

# fmt
| biçim‖verb | yazar‖prints | biçim‖verb | yazar‖prints |
|---|---|---|---|
| `%v` | değer‖value | `%d` | tam sayı‖integer |
| `%+v` | alan adlarıyla‖with field names | `%x` | onaltılık‖hexadecimal |
| `%#v` | Go yazımıyla‖in Go syntax | `%.2f` | iki ondalık‖two decimals |
| `%T` | türü‖its type | `%s` | metin‖text |
| `%p` | adres‖address | `%q` | tırnaklı metin‖quoted text |
| `%t` | true/false | `%c` | harf‖character |
| `%8d` | sağa yaslı‖right-aligned | `%-8s` | sola yaslı‖left-aligned |

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `//go:embed a.txt` | dosyayı programa gömer‖embeds a file @1.16 |
| `func F[T any](v []T) {}` | genel tür‖generics @1.18 |
| `any` | `interface{}`'in adı‖name for `interface{}` @1.18 |
| `min(a, b)` | `max` ve `clear` da‖also `max` and `clear` @1.21 |
| `slices.Sort(v)` | `slices` ve `maps` paketleri‖`slices` and `maps` packages @1.21 |
| `slog.Info("a", "k", 1)` | yapılı günlük‖structured logging @1.21 |
| `for i := range 10 {}` | 0–9 @1.22 |
| `for i := 0; i < 3; i++ {}` | her turda yeni i‖a new i on every turn @1.22 |
| `mux.HandleFunc("GET /a/{id}", h)` | yolda yöntem ve ad‖method and names in the path @1.22 |
| `for x := range seq {}` | yineleyen fonksiyon‖iterator function @1.23 |
| `type A[T any] = []T` | genel tür takma adı‖generic type alias @1.24 |
| `for b.Loop() {}` | ölçüm döngüsü‖benchmark loop @1.24 |
| `wg.Go(f)` | Add ve Done gerekmez‖no Add and Done needed @1.25 |
| `new(42)` | değerden işaretçi‖pointer from a value @1.26 |
Sürüm `go.mod` içindeki `go 1.22` satırına göre işler‖The `go 1.22` line in `go.mod` decides what applies
