# yont tasarımı: her dilde programlama (assembly, C#, JavaScript/TypeScript, sonra ötekiler)

Tarih: 2026-12-31 · Durum: **onay bekliyor**

**İstek:** Kullanıcı bu editörle her şeyi programlayabilmek istiyor. Assembly'yi x86 ve RISC-V'de 32 ve 64 bit yazıyor; başka işlemciler de olsun. .NET/C# tam çalışsın; Windows Forms gibi Windows'a özel şeyler kapsam dışı.

**"Tam destek" ne demek:** renklendirme, özet, tamamlama ve açıklama (dil sunucusu), F5 ile çalıştırma, Ctrl+F5 ile hata ayıklama. Bir dil bu beşinin hepsine sahipse tamdır.

## Aşamalar

| Aşama | İçerik | Sürüm |
|---|---|---|
| A | JavaScript/TypeScript ve C# hata ayıklama; C#'ın eksikleri | 0.7 |
| B | Assembly: x86 (32/64), 13 başka işlemci türü ve iki kart ailesi | 0.7 |
| C | Öteki dillerin eksik halkaları: dil sunucuları, özet, Go ve Java hata ayıklama | 0.8 |

Yayın her aşamada değil, kullanıcı isteyince toplu yapılır.

## Yaklaşımlar

| Yol | Artı | Eksi |
|---|---|---|
| **İşlemci tablosu + gdb + qemu** (seçilen) | Tek arayüz bütün işlemcilerde aynı; yeni işlemci bir tablo satırı; araçlar yaygın paketlerde | Araçlar kurulu olmalı; başka işlemcinin Linux programı yalnızca Linux'ta öykünülür |
| Yont'un içine kendi öykünücümüzü yazmak | Kurulum istemez | Her işlemci için aylar; sonuç gerçek işlemciyle aynı olmaz |
| Her işlemciyi dil paketine bırakmak | Kod azalır | Adım adım yürütme ve yazmaç paneli kurulmadan gelmez |

Tablo gömülü bir veri dosyasıdır; kullanıcı dil paketi klasörüne aynı biçimde kendi işlemcisini ekleyebilir (çevirici, bağlayıcı, öykünücü, yazmaç adları). Z80, 6502, 68000, MSP430 gibi işlemciler böyle eklenir. Kod çalıştıran eklenti yoktur.

## A. JavaScript/TypeScript ve C#

- **JavaScript/TypeScript:** Microsoft'un `js-debug` programı (MIT, 1,3 MB). `node dosya`, `package.json` betikleri ve TypeScript kaynak satırları. TypeScript çalıştırma sırası: projedeki `tsx`, `bun`, sonra yeterince yeni `node`. Tarayıcıda çalışan sayfanın kodu bu aşamada yok.
- **C#:** Samsung'un `netcoredbg` programı (MIT, 3,5 MB). Tek `.cs` dosyası, konsol, ASP.NET ve öteki proje türleri. Birden çok projeli çözümde hangisinin çalışacağı listeden seçilir. `dotnet test` listeye eklenir.
- **C# dil sunucusu:** kurulu olan `roslyn-language-server` ya da `csharp-ls` kendiliğinden kullanılır; yoksa durum çubuğundan kurmayı önerir.
- İki hata ayıklayıcı da ilk kullanımda sorulup yont'un önbelleğine iner. Sürüm ve SHA-256 yont'ta sabittir, tutmayan dosya açılmaz.

## B. Assembly

### İşlemciler (hepsi bu tasarım için denendi)

Her birinde küçük bir program derlendi, breakpoint'te durdu ve yazmaçları okundu. Tek komut ilerleme de 32 bit x86 dışında hepsinde denendi. WebAssembly yalnızca çalıştırıldı.

| Aile | Türler | Nasıl çalışır |
|---|---|---|
| x86 | 32, 64 | Doğrudan |
| RISC-V | 32, 64 | qemu |
| ARM | 32, Thumb, 64 | qemu |
| MIPS | 32 (iki bayt sırası), 64 | qemu |
| PowerPC | 32, 64 | qemu |
| LoongArch, s390x, SPARC64 | 64 | qemu |
| Arduino (AVR) | Uno | qemu kart öykünücüsü |
| ARM Cortex-M | M3 kartı | qemu kart öykünücüsü |
| WebAssembly metni | `.wat` | `node`/`wasmtime`; yalnızca çalıştırma |

Bilgisayarın kendi işlemcisi neyse o doğrudan çalışır, ötekiler öykünülür (ör. ARM bilgisayarda x86).

### Yazım ve işlemci tanıma

- Uzantılar: `.asm .nasm .fasm .inc .s .S .wat`.
- Yazım: `format …` FASM; `section`/`global`/`%macro` NASM; `.text`/`.globl` GNU.
- İşlemci: yazmaç adları, sistem çağrısı komutu (`ecall`, `svc`, `syscall`, `int 0x80`) ve `bits 32`, `.cpu`, `.arch` gibi satırlar. 32/64 bit RISC-V gibi dosyadan anlaşılamayan durumda bir kez sorulur ve proje için hatırlanır.
- Seçim durum çubuğunda yazar (ör. `RISC-V 64`), tıklayınca değişir.
- Makefile/CMake projesinde derlemeyi proje yapar; işlemci, çıkan ELF dosyasının başlığından okunur.

### Renk ve özet

- x86'da var olan sözdizimi kalır. Ötekiler için tek bir ortak sözdizimi: etiket, yönerge, komut, yazmaç, sayı, metin, yorum. Komut "satırın ilk sözcüğü" olarak tanındığı için yeni işlemci komut listesi istemez; yazmaç adları tablodan gelir.
- Özet ve Tanıma git: etiketler, makrolar, sabitler. Yerel etiketler (`.L1`, `1:`) listede görünmez.
- Yorum tuşu işlemcinin işaretini koyar (`;`, `#`, `//`, `@`).

### F5

- NASM/FASM kendi çeviricisiyle. GNU yazımı önce işlemcinin kendi `gcc`/`as`'ı, yoksa `clang` + `lld` ile. `_start` varsa yalın bağlanır, `main` varsa C kütüphanesiyle.
- Eksik araçta hangi programın gerektiği yazılır; yont kendiliğinden paket kurmaz.

### Ctrl+F5

- Panelde iki yeni bölüm:
  - **Yazmaçlar:** işlemcinin genel yazmaçları, son adımda değişenler renkli, bayraklar adlarıyla. ARM'ın yüzlerce sistem yazmacı kapalı ayrı bir satırdadır.
  - **Yığın:** yığın göstergesinden başlayan 16 sözcük.
- Assembly dosyasında F10/F11 tek komut ilerletir; F10 çağrıların içine girmez.
- Yazmaç değeri panelden değiştirilebilir. "Belleğe bak" bir adresi hex görünümünde salt okunur açar.
- **Makine kodu görünümü:** panelden açılır, C, C++ ve Rust'ta da çalışır. Adres satırına breakpoint konur; bu görünüm odaktayken F10/F11 komut komut ilerler.
- Kartlarda program sonsuz döngüde kalabilir; `F5` duraklatır, `■` kapatır.

### Bilinen sınırlar

- FASM satır bilgisi üretmez: durma ve ilerleme makine kodu görünümündedir.
- Başka işlemcinin Linux programı yalnızca Linux'ta öykünülür. Windows ve macOS'ta kendi işlemcisi ve kart öykünücüsü vardır.
- Apple bilgisayarda hata ayıklama `lldb-dap` iledir; bu bilgisayarda denenemez.
- RARS/Venus'ün kendine özgü sistem çağrıları qemu'da çalışmaz.
- Gerçek karta yükleme bugünkü PlatformIO yolundan yapılır; kart üstünde adımlama bu aşamada yok.
- Assembly tamamlama ve komut açıklaması `asm-lsp` kuruluysa gelir; x86, ARM ve RISC-V ile sınırlıdır.

## C. Öteki diller (0.8, ayrıntısı o zaman ayrıca onaylanır)

- Dil sunucusu listesi bugün 8 dil: Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua. Eklenecekler: Java, Kotlin, PHP, Ruby, Swift, Zig, Dart, Bash, HTML/CSS/JSON, GDScript.
- Eksik sunucuyu tek tıkla kurma önerisi.
- Go (`dlv`), Java ve PHP hata ayıklama. PHP, Ruby, Swift, Zig ve Lua özeti.

## Kapsam dışı

Windows Forms, WPF, görsel form tasarımcısı, kod çalıştıran eklentiler, gerçek kart üstünde hata ayıklama.

## Güvenlik

İndirme her zaman sorulur, kaynağı ve boyutu yazılır, SHA-256 ile denetlenir. Program yalnızca kullanıcı başlatınca çalışır. Öykünücünün hata ayıklama kapısı yalnızca bu bilgisayara açıktır. gdb projedeki `.gdbinit` dosyasını okumaz.

## Yapı

`asm.rs` işlemci tablosu, tanıma, derleme tarifleri (arayüzü bilmez) · `asm.toml` tablo · `debug.rs` yeni başlatma tarifleri · `app/debug.rs` yazmaç, yığın ve makine kodu · `fetch.rs` sorulan indirmeler ve denetimi.

## Bitti sayılması için

- x86 32/64 ve öteki 13 türün her biri, iki kart, NASM/FASM/GNU ve TypeScript/C# için gerçek araçla çalışan test. Araç yoksa test atlanır ve bunu yazar.
- Dar ve geniş pencerede ekran denemesi, 9 dilde metin ve README, üç sistemde temiz denetim.
- Makine kodu görünümü bir C ve bir Rust programında elle denenir.

## Daha denenmemiş olanlar

`js-debug` ve `netcoredbg` indirilmedi; `netcoredbg`'nin .NET 11 ile çalıştığı ilk iş olarak denenir. Çalışmazsa C# hata ayıklama durur ve kullanıcıya seçenekler sunulur.
