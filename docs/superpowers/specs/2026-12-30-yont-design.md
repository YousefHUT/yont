# yont tasarımı

Tarih: 2026-12-30 · Durum: **onaylandı** (2026-12-30, üç ekle)

Bu belgede üç tür karar var. **İstek:** kullanıcının söylediği. **Öneri:** onay bekleyen, sonucu belirgin değiştiren
karar. İşaretsiz ayrıntılar uygulayıcının kararıdır; itiraz edilirse değişir.

## Amaç

**İstek:** Terminalde çalışan, Ratatui ile yazılmış, kişisel bir VS Code alternatifi. Fareyle ve micro benzeri
kısayollarla kullanılır. Basit görünür ama günlük işin tamamını görür. Her dili ve metin biçimini açar, Markdown
yazımına özel destek verir, Git'i yönetir, proje dosyaları arasındaki bağları graf olarak çıkarır. Kodu yapay zekayla
yazan biri içindir ve her cihazda akıcı çalışır.

**Yorum:** Kodu çoğunlukla AI yazdığı için asıl iş okumak, takip etmek, düzeltmek ve AI'a doğru bağlamı vermektir.
Kararlarda bu öncelik kullanıldı.

### Başarısızlık sayılacak durumlar

- Kaydedilmemiş metnin kaybolması veya AI'ın yazdığının sessizce ezilmesi.
- Yazarken takılma; arka plandaki iş yüzünden arayüzün donması.
- Ayar dosyası yazmadan kullanılamaması.
- Başka cihaza kurmak için ek klasör, font veya çalışma ortamı gerekmesi.

### İlk sürümde yok

Eklenti sistemi, hata ayıklayıcı, uzak dosya sistemi (SSH ile bağlanıp yont'u orada çalıştırmak yeterli), makro kaydı,
rebase arayüzü, PDF/HTML dışa aktarma.

## Yaklaşımlar

### Temel

| Yol | Artı | Eksi |
|---|---|---|
| **Sıfırdan, hazır kütüphanelerle** (seçilen) | Temiz temel, taşınabilir | Editör davranışını baştan yazmak gerekir |
| Eski kodu düzeltmek | Bazı parçalar hazır | `../dok-lib` olmadan derlenmiyor; renklendirme ekrana bağlı değil |
| Helix veya micro çatallamak | Olgun editör | Helix kipli çalışır, micro Go ile yazılmıştır; ikisi de Ratatui değil |

Sıfırdan yazma izni kullanıcıdan geldi. Eski kod git geçmişinde kalır.

### AI'ın yeri — Öneri

| Yol | Artı | Eksi |
|---|---|---|
| **Yerleşik terminal** (önerilen) | `claude`, `opencode`, `gemini` olduğu gibi çalışır; anahtar gerekmez | yont, AI'ın ne düşündüğünü bilmez, dosya değişikliğini görür |
| yont'un kendi sohbeti | Daha bütünleşik | Anahtar, sağlayıcı ve model desteği sürekli bakım ister |

yont hiçbir AI servisine kendisi bağlanmaz ve ağ isteği yapmaz. Git ve terminaldeki programlar kendi bağlantılarını kurar.

## Görünüm

```
┌ Dosyalar  Git  Graf ┬ main.rs ● │ notlar.md ────────────┐
│ ▾ src               │  1  fn main() {                   │
│    main.rs        M │  2 ▎    yont::run();              │
│    graf.rs        + │  3  }                             │
│   notlar.md         ├ Terminal ─────────────────────────┤
│                     │ $ claude                          │
└ main ↑1 ────────────┴ Rust  2:18  Ctrl+E komutlar ──────┘
```

- Yazı tipi eki gerekmez; yalnızca yaygın Unicode çizgileri kullanılır.
- Varsayılan tema Catppuccin Macchiato'dur (kullanıcının micro teması). Açık tema da gelir. Gerçek renk desteklemeyen
  terminalde 256 renge düşer.
- Paneller fareyle sürüklenerek boyutlanır. Düğmelerin hepsinin klavye karşılığı vardır.
- En küçük ekran 40×12'dir. Daha küçükse uyarı gösterilir, veri korunur.
- Alt satır, odaklı bölümde o an işe yarayan 2–3 kısayolu gösterir.

### Pencere boyutuna göre yerleşim — İstek

Düzen her boyut değişiminde yeniden hesaplanır; açık dosya, imleç ve odak korunur. Terminal hücresi yaklaşık 1:2
oranında olduğu için sütun sayısı satır sayısının 1,8 katından azsa pencere dikey sayılır.

| Düzen | Koşul | Görünüm |
|---|---|---|
| Geniş | 100 sütun ve üstü, yatay | Kenar paneli, yan yana iki bölme, altta terminal |
| Kompakt | 60–99 sütun, yatay | Dar kenar paneli, tek bölme; önizleme editörün altına iner |
| Mobil | 60 sütundan dar veya dikey | Altta gezinme çubuğu, üstte tek dosya başlığı |

```
┌ main.rs ● ▾        ≡ ┐
│ 1 fn main() {        │
│ 2     yont::run();   │
│ 3 }                  │
├──────────────────────┤
│ Dosyalar             │
│  ▾ src               │
│     main.rs        M │
├──────────────────────┤
│ Kod Dosya Ara Git Trm│
└──────────────────────┘
```

Mobil düzende dosya başlığına dokunmak sekme listesini, `≡` komut paletini açar. Panel, yükseklik 30 satır ve
üstündeyse ekranın alt yarısında, daha kısaysa tam ekran açılır. Gezinme düğmeleri dokunmaya uygun genişliktedir.

## Kısayollar

micro düzeni esastır. Terminallerin çoğu `Ctrl+Shift+harf` ile `Ctrl+harf`i ayıramadığı için böyle kısayol kullanılmaz.

| Tuş | İş |
|---|---|
| `Ctrl+S` / `Ctrl+Q` / `Ctrl+O` / `Ctrl+T` | Kaydet / sekmeyi kapat, sonuncuysa çık / dosya aç / yeni sekme |
| `Ctrl+Z` `Ctrl+Y` `Ctrl+X` `Ctrl+C` `Ctrl+V` `Ctrl+A` | Alışıldık düzenleme işleri |
| `Ctrl+D` / `Ctrl+K` / `Alt+↑↓` | Satırı çoğalt / kes / taşı |
| `Ctrl+←→` / `Ctrl+Shift+←→` | Kelime atla / kelime kelime seç |
| `Delete` / `Ctrl+Delete` / `Ctrl+Backspace` | Sağdaki karakteri / sağdaki kelimeyi / soldaki kelimeyi sil |
| `Tab` / `Shift+Tab` | Girintiyi artır / azalt; seçim varsa bütün satırlarda |
| `Alt+I` / `Alt+Z` | Yapıyı düzelt (yeniden girintile) / satır kaydırmayı aç-kapat |
| `Ctrl+F` / `Ctrl+N` / `Shift+F3` / `Ctrl+R` | Bul / sonraki / önceki / değiştir |
| `Ctrl+L` / `Ctrl+W` / `Alt+,` `Alt+.` | Satıra git / bölmeler arası geç / sekmeler arası geç |
| `Alt+N` / `Alt+Shift+↑↓` / `Alt+tık` | Çoklu imleç: sonraki eş / üst-alt / fareyle |
| `Ctrl+P` / `Ctrl+E` | Dosya bul / komut paleti |
| `Alt+F` / `Ctrl+B` / `Alt+T` / `F6` | Projede ara / kenar paneli / terminal / odağı değiştir |
| `Ctrl+Space` / `F12` veya `Ctrl+tık` / `F1` | Tamamla / tanıma veya bağlantıya git / yardım |

micro'dan bilinçli farklar: `Ctrl+P` önceki sonuç yerine dosya bulur; `Ctrl+B` kabuk komutu yerine paneli açar;
`Ctrl+R` cetvel yerine değiştirmeyi açar; `Ctrl+tık` imleç eklemek yerine tanıma gider. Tüm tuşlar
ayar dosyasından değiştirilebilir. Çoğu terminal `Ctrl+Backspace`'i `Ctrl+H` olarak gönderir; yont ikisini de kelime silme
sayar. Düz Backspace'i `Ctrl+H` gönderen eski terminaller için ayar vardır. Terminal odaktayken yalnızca `Alt+T`, `F6` ve fare yont'undur; kalan her tuş,
`Ctrl+C` ve `Esc` dahil, içerideki programa gider.

## Davranış

### 1. Çekirdek editör

- `yont`, `yont klasör`, `yont dosya` ve `yont dosya:satır:sütun` çalışır. Klasör açılınca önceki sekmeler geri gelir.
- Geri alma işlem tabanlıdır; hızlı yazılan harfler tek adımda geri alınır. İmleç de eski yerine döner.
- Türkçe karakter, emoji ve geniş karakterde imleç, seçim ve fare aynı yeri gösterir. Hareket birimi grafemdir.
- Girinti türü ve genişliği dosyadan algılanır. Durum satırındaki `Boşluk: 4` alanından dosya bazında değiştirilir;
  seçim o dosya için hatırlanır. Dil bazında varsayılan ayar dosyasında verilir. İstenirse mevcut girintiler de dönüştürülür.
- **Otomatik yapı — İstek:** `Enter` doğru girintiyle yeni satır açar, `{|}` arasında bloğu üç satıra böler, kapanış
  parantezi kendi seviyesine çekilir, parantezler otomatik kapanır. Çok satırlı yapıştırma, iç yapısı bozulmadan imlecin
  seviyesine kaydırılır. Girinti kılavuz çizgileri görünür.
- "Yapıyı düzelt" seçimi veya dosyayı yeniden girintiler. Dil sunucusu biçimlendirme veriyorsa o kullanılır; yoksa
  parantezli dillerde parantez derinliğinden hesaplanır. Python gibi girintinin anlam taşıdığı dillerde yapı değiştirilmez,
  yalnızca girinti birimi eşitlenir. Kaydederken otomatik düzeltme ayardır ve kapalı gelir; aksi halde AI'ın yazdığı
  dosyalarda gereksiz Git farkı oluşur.
- Kaydetme geçici dosya ve yeniden adlandırma ile yapılır; izinler, sembolik bağ ve satır sonu türü korunur.
- UTF-8 dışındaki metinde kodlama algılanır (Windows-1254 dahil), dosya aynı kodlamayla kaydedilir. O kodlamada
  yazılamayan karakter varsa kaydetmeden önce UTF-8'e geçiş sorulur. İkili dosya düzenlemeye açılmaz.
- Kaydedilmemiş metin 2 saniyede bir kurtarma dosyasına yazılır. Çökme sonrası açılışta geri yükleme sorulur.
- Dosya ağacı `.gitignore` kurallarına uyar, gizlenenler tek tuşla görünür. Oluşturma, yeniden adlandırma ve silme vardır;
  silme onay ister ve çöp kutusunu kullanır. Çöp kutusu olmayan yerde (Termux) onay metni silmenin kalıcı olduğunu söyler.
- Projede arama düz metin ve düzenli ifade destekler. Toplu değiştirme önce liste gösterir, onaydan sonra uygular.
- Pano sistem panosudur. Yoksa (SSH, Termux) kopyalama OSC 52 ile yapılır, yapıştırma terminalden gelir.

### 2. Diller ve Markdown

- Renklendirme 221 sözdiziminden gelir. `.ino` C++'a, `.shader` ve `.hlsl` en yakın hazır
  sözdizimi olan GLSL'e eşlenir; bu ikisinde renkler yaklaşıktır. Bilinmeyen biçim düz metindir.
- 5 MB'tan büyük dosyada veya 10.000 karakterden uzun satırda renklendirme kapanır, düzenleme sürer.
- Markdown yazılırken başlık, kalın, liste ve kod biçimli görünür; işaretler silikleşir ama gizlenmez. Böylece imleç kaymaz.
- Uzun satırlar Markdown'da kelime sınırından kaydırılır; diğer dosyalarda `Alt+Z` ile açılır.
- `F5` yan önizlemeyi açar; önizleme editörle birlikte kayar.
- Görev kutusu tıklanınca `[ ]` ile `[x]` arasında değişir. `Enter` listeyi sürdürür, tablo hizalama komutu vardır.
- `[[Dosya]]`, `[[Dosya#Başlık]]` ve normal bağlantılar açılır. `[[` yazınca dosya önerilir. Web adresi tarayıcıda açılır.

### 3. Git, terminal ve AI takibi

- Git işlemleri sistemdeki `git` ile yapılır; kullanıcının ayarı, kancaları ve imzası geçerli kalır. `git` yoksa panel bunu söyler.
- Panelde durum, diff, dosya veya parça bazında hazırlama, commit, dal değiştirme/oluşturma, fetch, pull, push ve son
  commit'ler bulunur. Değişikliği atma onay ister. Zorla push yoktur.
- Parola gerekirse yont parola istemez; komutu terminal panelinde açmayı önerir.
- Terminal gerçek bir PTY'dir. Birden çok terminal sekmesi, kaydırma geçmişi (5.000 satır), seçip kopyalama vardır.
- Açık dosya diskte değişirse: kaydedilmemiş değişiklik yoksa içerik yenilenir, imleç yerinde kalır, yeni satırlar
  işaretlenir. Yenileme `Ctrl+Z` ile geri alınabilir.
- Kaydedilmemiş değişiklik varsa hiçbir şey ezilmez; üstte **Karşılaştır / Benimki / Diskteki** çubuğu çıkar.
  Kaydetme anında disk sürümü farklıysa aynı çubuk gelir.
- "Son değişiklikler" listesi, yont açıldığından beri dışarıdan değişen dosyaları gösterir. Her parça tek tek geri alınabilir.
  Açık olmayan dosyada karşılaştırma tabanı Git'teki son sürümdür; Git dışındaysa yalnızca "değişti" yazar.

### 4. Bağlam grafı

- Düğümler: dosya, fonksiyon/tür, Markdown başlığı. Bağlar: içe aktarır, içerir, bağlantı verir, adını kullanır, birlikte değişir.
- Son iki bağ tahmindir: ad eşleşmesi yalnızca projede tek tanımı olan adlarda kurulur; birlikte değişme son 500
  commit'ten gelir. Tahmini bağlar ekranda kesikli çizgiyle ayrılır.
- İçe aktarma ve sembol çıkarma ilk sürümde şu diller içindir: Rust, Python, JavaScript/TypeScript, C/C++, C#, Go,
  Java/Kotlin, Dart, GDScript. Diğer dosyalar bağlantı ve birlikte değişme ile grafa girer.
- Görünüm bir düğüm etrafındadır: solda onu kullananlar, ortada kendisi, sağda kullandıkları. Tıklamak merkezi taşır,
  çift tık dosyayı açar. Bütün projeyi tek ekrana yığan görünüm yerine "en bağlantılı dosyalar" listesi vardır.
- **Bağlamı kopyala:** dosya yolu, içindeki tanımlar, komşular, bağ nedeni ve ilgili imzalar Markdown olarak hazırlanır.
  Boyut sınırı ve yaklaşık token sayısı gösterilir (varsayılan 4.000). Panoya kopyalanır veya terminale yapıştırılır;
  `Enter`'a yont basmaz. `.gitignore` ile dışlanan dosyalar ve `.env*` hiçbir zaman eklenmez.
- Graf arka planda kurulur, dosya değişince yalnızca o dosya yeniden işlenir. Önbellek proje içinde değil, sistemin önbellek klasöründedir.
- `graphify-out/graph.json` varsa düğümleri ve bağları ek katman olarak okunur, güven etiketi korunur. Kayıtlı commit
  güncel değilse "eski" yazar. yont bu dosyayı değiştirmez ve `graphify`'ı kendisi çalıştırmaz.

### 5. Dil sunucuları

- Hazır eşlemeler: rust-analyzer, clangd, pyright, typescript-language-server, gopls, lua-language-server. Başkası ayara eklenir.
- Tamamlama, hatalar, açıklama, tanıma gitme, kullanımları bulma, yeniden adlandırma ve biçimlendirme desteklenir.
- Yalnızca kurulu sunucu kullanılır; yont indirme yapmaz. Kurulu değilse tamamlama açık dosyalardaki kelimelerden gelir.
- Dil sunucusu projedeki derleme betiklerini çalıştırabilir. Bu yüzden klasör başına bir kez güven sorulur;
  "hayır" denirse editörün geri kalanı çalışır.
- Sunucu çökerse en fazla 3 kez yeniden başlatılır, sonra durum satırında bildirilir.

## Teknik yapı

Tek süreç, tek ikili dosya. Durumun tek sahibi ana iş parçacığıdır; ağır işler ayrı iş parçacıklarında yapılıp sonuç
kanaldan mesaj olarak döner. Her sonuç belge sürümü taşır, eskimiş sonuç atılır. Ekran yalnızca olay gelince çizilir.

| Modül | Sorumluluk |
|---|---|
| `text` | Metin, imleçler, seçim, geri alma; arayüzü bilmez |
| `document` | Dosya okuma/yazma, kodlama, kurtarma, dış değişiklik |
| `input` | Tuş ve fare olayını komuta çevirme, ayarlanabilir tuşlar |
| `ui` | Yerleşim, paneller, palet, tema, tıklama alanları |
| `syntax`, `markdown` | Artımlı renklendirme, önizleme, bağlantılar |
| `project` | Dosya ağacı, dosya bulma, arama, izleme |
| `git`, `terminal`, `graph`, `lsp` | Birbirinden bağımsız özellikler; yalnızca mesajla haberleşir |
| `config` | `config.toml`, oturum, güvenilen klasörler |

Kütüphaneler: `ratatui` 0.30, `crossterm` 0.29, `ropey` 1.6 (2.0 henüz beta), `syntect` + `two-face` (saf Rust düzenli
ifade motoru), `portable-pty` + `vt100`, `ignore`, `notify`, `similar`, `nucleo-matcher`, `pulldown-cmark`, `encoding_rs` +
`chardetng`, `arboard` ve `trash` (son ikisi Android dışında). Tree-sitter kullanılmaz: dil başına C derlemesi ister ve ikiliyi büyütür.

Bu seçimler 2026-12-30'da küçük bir denemeyle sınandı: Linux'ta derlenip çalıştı; Windows ve Android (aarch64) için
`cargo check` geçti. Sözdizimi kümesi 1,6 ms'de yüklendi,
Windows-1254 Türkçe metin doğru algılandı. macOS denenmedi.

Eski `src/`, `dummy.txt` ve `.vscode/` kaldırılır, `dok-lib` bağımlılığı çıkar. `../dok-lib` klasörüne dokunulmaz.

## Hedefler

| Ölçü | Hedef (geliştirme makinesinde, release) |
|---|---|
| 1.000 satırlık dosyayla ilk ekran | 50 ms altı |
| Tuşa basınca çizim | %99'u 16 ms altı, 50.000 satırlık dosyada |
| Boşta işlemci | Ölçülebilir kullanım yok; düzenli yenileme döngüsü yok |
| Bellek | 5.000 dosyalık projede 100 MB altı (dil sunucuları hariç) |
| İkili boyutu | 15 MB altı |

## Aşamalar

Her aşama çalışan bir `yont` bırakır; testleri geçmeden sonrakine geçilmez.

1. **Çekirdek:** editör, sekmeler, bölme, dosya ağacı, palet, arama, renklendirme, kurtarma, dış değişiklik koruması.
   *Bitti:* Bir projede fareyle ve klavyeyle dosya bulunup düzenlenip kaydedilir.
2. **Markdown.** *Bitti:* Önizleme, görev kutusu ve `[[bağlantı]]` çalışır.
3. **Git, terminal, AI takibi.** *Bitti:* Terminalde çalışan bir program dosya değiştirir; değişiklik görülür, incelenir, commit edilir.
4. **Graf.** *Bitti:* Örnek projede beklenen bağlar çıkar, bağlam terminale yapıştırılır, gerçek bir `graphify` çıktısı açılır.
5. **Dil sunucuları.** *Bitti:* rust-analyzer ile tamamlama, hata ve tanıma gitme çalışır.

## Doğrulama

- `text` modülü rastgele düzenleme dizileriyle sınanır: geri al + yinele aynı metni ve imleci vermelidir.
- Ekranlar sabit boyutlu sahte terminalde denetlenir: 40×12, 45×40 (mobil), 80×24 (kompakt),
  100×70 (dikey), 200×50 (geniş). Boyut değişiminde imleç ve odağın korunduğu ayrıca sınanır.
- Uçtan uca testler gerçek ikiliyi PTY içinde açar, tuş ve fare olayı gönderir, diskteki sonucu denetler.
- Git testleri geçici depolarda çalışır; kullanıcının depolarına dokunmaz.
- Windows ve Android için derleme denetimi yapılır. Windows, macOS ve Termux'ta gerçek çalıştırma bu makinede
  yapılamaz; o cihazlarda elle denenene kadar "doğrulanmadı" sayılır.

## Uygulayıcıya bırakılanlar

Renk tonları, simge seçimi, iç veri yapıları, ayar anahtarlarının adları, gecikme süreleri ve hata metinleri.
Yayınlama, lisans seçimi ve paketleme bu tasarımın dışındadır.

## Arayüz güncellemesi (2026-12-30) — İstek

- **Üst satır tektir:** panel düğmesi (`«`/`»`), Dosya, Düzen, Görünüm ve sekmeler aynı satırdadır. Açık menüdeyken fare
  komşu ada geçince o menü açılır. Telefon düzeninde menüler `≡` altındadır.
- **Parlama:** farenin altındaki basılabilir alan hafifçe aydınlanır. Alan değişmedikçe ekran yeniden çizilmez.
- **Tema:** 14 tema. Listede gezinirken anında uygulanır, `Esc` eskisine döner.
- **Dil:** Türkçe, İngilizce veya sistem dili. Her metin iki diliyle yan yana yazılır, derleyici ikisini de denetler.
- **Minimap:** kaydırma çubuğunun solunda, Braille noktalarıyla. Bölme 64 sütundan darsa gizlenir.
- **Önizleme:** Markdown, HTML (basit CSS renkleri), CSV/TSV, JSON ve görseller. Önizleme hatası editörü kapatmaz.
- **"AI" paneli "Değişim" oldu;** bir programın değiştirdiği dosyaları gösterir.
- **Çalışma alanları:** her alanın sekmeleri, terminalleri, Git ve graf durumu ayrıdır; arkadaki alan çalışmayı sürdürür.
  Kapatma ve çıkış, bütün alanlardaki kaydedilmemiş dosyaları sorar. Son alan kapanınca klasörsüz başlangıç ekranı kalır.
