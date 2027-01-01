<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · **Türkçe** · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Terminalde çalışan, klavyenin yanında fareyle de kullanılan kod editörü. Sekmeleri, Git'i, önizlemeyi, hata ayıklayıcıyı, dil sunucularını ve yerleşik terminali bağımlılığı olmayan tek dosyada toplar.

*Yontmak: taşı, ağacı keserek biçim vermek.*

![Yont: dosya ağacı, minimap ve yerleşik terminal](../../assets/screenshots/tr-main.png)

## Kurulum

| Sistem | İndir | Adımlar |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Arşivi aç, `install -Dm755 yont ~/.local/bin/yont` çalıştır |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Klasöre çıkar, Windows Terminal'de `.\yont.exe` çalıştır |
| **macOS** (deneysel) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Arşivi aç, `xattr -d com.apple.quarantine yont` çalıştır, `yont`'u PATH'teki bir klasöre koy |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | Termux'ta arşivi aç, `install -m755 yont $PREFIX/bin/yont` çalıştır |

**Arch Linux:** Paket tarifi bu depodadır; pacman ile kurulur ve kaldırılır.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Güncellemek için klasörde `git pull` ve `makepkg -si`, kaldırmak için `sudo pacman -R yont-bin` yeterlidir.

**Masaüstü (Linux):** pacman paketi başlat kısayolunu, KDE sağ tık menüsünü ve Tab tamamlamasını ekler. Diğer kurulumlarda bunları Yont, `~/.local/bin` veya `~/.cargo/bin` içinden ilk açılışında ekler; `yont --setup` yeniler, `yont --setup-remove` kaldırır. zsh için `~/.local/share/zsh/site-functions` klasörünü `fpath`'e ekle. Dosya yöneticisinden açılan dosya, açık tek dosya penceresine sekme olarak eklenir.

**Kaynaktan:** Rust 1.92 veya üstüyle `cargo install --git https://github.com/YousefHUT/yont`.

**Windows ve macOS:** Paketler imzalı değildir, sistem uyarabilir. İndirdiğin dosyanın özetini [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt) ile karşılaştır. Bu iki sistemde sürümler yalnızca otomatik derleme ve testlerle denetlenir; Android, Termux'ta elle de denendi.

## Kullanım

```bash
yont                    # başlangıç ekranı: oturumlar ve son klasörler
yont .                  # bulunduğun klasörü aç
yont project1 project2  # klasörleri çalışma alanı olarak aç
yont src/main.rs:42     # dosyayı 42. satırda aç
yont -c                 # son pencereyi yeniden aç
yont -s work            # "work" adlı oturumu aç
```

| Tuş | İş |
|---|---|
| `Alt+M` | Menü |
| `Ctrl+E` | Bütün komutlar |
| `Ctrl+P` | Dosya bul |
| `Alt+F` | Projede ara |
| `Alt+T` | Terminal |
| `F4` | Önizleme: yarım, tam, kapalı |
| `F5` | Çalıştır / durdur |
| `Ctrl+F5` | Hata ayıklamayı başlat |
| `F9` | Breakpoint koy / kaldır |
| `F6` | Bölümler arasında geç |
| `Ctrl+B` | Kenar panelini aç / kapat |
| `Alt+Y` | Ayarlar |
| `F1` | Bütün kısayollar |
| `Shift+F1` | Bu dosyanın hatırlatma notu |

Kısayollar micro düzenindedir ve ayarlardan değişir (**Dosya → Ayarlar → Kısayollar**, `Alt+Y`).

## Ekran görüntüleri

![Hata ayıklama: değişkenler, çağrı yığını ve breakpoint'ler](../../assets/screenshots/tr-debug.png)

![Assembly: RISC-V programında yazmaçlar, yığın ve adım adım ilerleme](../../assets/screenshots/tr-asm.png)

![Hatırlatma notu: işlemcinin yazmaçları tek ekranda](../../assets/screenshots/tr-notes.png)

| Commit ve farklar | Markdown önizleme |
|---|---|
| ![Commit ve farklar](../../assets/screenshots/tr-git.png) | ![Markdown önizleme](../../assets/screenshots/tr-markdown.png) |
| **Çalıştırma seçenekleri** | **Program bilgisi** |
| ![Çalıştırma seçenekleri](../../assets/screenshots/tr-run.png) | ![Program bilgisi](../../assets/screenshots/tr-hex.png) |
| **Temalar** | **Dikey pencere** |
| ![Temalar](../../assets/screenshots/tr-theme.png) | ![Dikey pencere](../../assets/screenshots/tr-tall.png) |

## Özellikler

- **Editör:** 221 sözdizimi, çoklu imleç, otomatik girinti ve parantez, bul/değiştir, projede arama, dosya bazında girinti, minimap. Kaydedilmemiş metin çökme sonrası geri yüklenir.
- **Vim tuşları:** **Görünüm → Vim tuşları** Normal, Insert ve Visual kiplerini açar: işlemler, metin nesneleri, yazmaçlar, `.`, `/` ve `:w`, `:%s` gibi komutlar. Varsayılan olarak kapalıdır; makro ve blok seçim yoktur.
- **Git:** durum, fark, parça hazırlama, commit, dal, pull ve push.
- **Oturumlar:** **Dosya → Oturumu kaydet** çalışma alanlarını, bölmeleri ve sekmeleri bir adla saklar, sen çalıştıkça günceller. **Dosya → Oturum aç** (`Alt+L`) aralarında geçiş yapar. Listeden oturum oluşturabilir, adını değiştirebilir (`F2`) ve silebilirsin. **Dosya → Boş oturum aç** açık oturumu olduğu gibi bırakır, sonra kaydedebileceğin adsız bir pencere başlatır.
- **SSH:** **Dosya → SSH'ye bağlan** `~/.ssh/config` içindeki sunucuları listeler; `kullanıcı@sunucu` da yazabilirsin. Her sunucu için nasıl çalışacağını seçersin. **Klasörü bağla** (`sshfs` ister) uzağa bir şey kurmaz: dosyalar, arama, Git, terminal ve `F5` sunucuda çalışır. **Uzakta yont çalıştır** sunucuya tek dosya kopyalar; tamamlama ve hata ayıklama da orada çalışır, bağlantı koparsa açık kalır. Oturumu sistemin `ssh` programı açar, yont parolanı görmez. Sunucu listesinde `F2` yolu değiştirir, `Delete` sunucunun kaydını siler.
- **Docker:** **Araçlar → Docker** kapsayıcıları, imajları, hacimleri, ağları ve compose projelerini kapıları, işlemci ve bellek kullanımıyla listeler. Düğmeler başlatır, durdurur, yeniden derler, günlüğü gösterir ya da kabuk açar; yazmak süzer. Compose dosyasında ve Dockerfile'da satırın yanında **▶** düğmesi durur. Podman'la da, SSH alanında sunucudaki Docker'la da çalışır. **Araçlar → Portlar** hangi programın hangi kapıyı kullandığını gösterir, istersen kapatır.
- **Proje paneli:** dosyaları sürükleyerek taşırsın, `Ctrl` basılıyken kopyalarsın; `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+D` ve `F2` de çalışır. `Ctrl+tık` ve `Shift+↑↓` birden çok dosya seçer, `Ctrl+Z` son taşıma ya da kopyayı geri alır, `/` süzer. Kaydedilmemiş dosyalar, hatalar ve Git durumu adın yanında görünür.
- **Ayarlar ve araçlar:** `Alt+Y` kısayolları da içeren, aranabilen ayarlar penceresini açar; her değişiklik hemen uygulanır. **Araçlar → Metin araçları** seçimdeki JSON'u düzenler; Base64, URL, özet, harf büyüklüğü, sayı ve tarih çevirir.
- **Çalıştır:** `F5` ya da **▶** açık dosyanın projesini bulur, çalıştırılabilecekleri listeler: Cargo, Godot, npm, .NET, Gradle, Flutter, PlatformIO, ESP-IDF, ROS, CMake, Make, Docker ya da dosyanın kendisi. Seçimin proje başına hatırlanır; kendi komutunu veya aracın yolunu da yazabilirsin. Yanındaki ok (`Shift+F5`) diğer seçenekleri açar.
- **Hata ayıklama:** Satır numarasına tıklayarak ya da `F9` ile breakpoint koy, `Ctrl+F5` ile başlat. Program durunca değişkenleri ve çağrı yığınını görürsün; `F5` sürdürür, `F10` sonraki satıra geçer, `F11` fonksiyonun içine girer. Python (debugpy), Go, C, C++ ve Rust (gdb 14 ya da lldb-dap), JavaScript ve TypeScript (js-debug), C# (netcoredbg), PHP (Xdebug), Ruby (rdbg), Zig (gdb), Java (java-debug) ve Godot'un GDScript'iyle çalışır.
- **Hatırlatma notları:** `Shift+F1` açık dosyanın dili, işlemcisi ya da kütüphanesi için tek ekranlık not açar: yazmaçlar ve çağrı kuralları, biçimler, sık fonksiyonlar, hangi özelliğin hangi sürümde geldiği. İmleçteki sözcük seçili gelir, yazınca süzülür, `Enter` kopyalar. Projenin sürümünde olmayan satırlar soluk görünür. Notlar değiştirip ekleyebileceğin Markdown dosyalarıdır; dokuz arayüz dilinin hepsinde vardır. **Dosya → Temalar, diller ve notlar** seninkileri listeler; değiştirdiğin notu silince ilk hâli geri gelir.
- **Assembly:** x86, ARM, RISC-V, MIPS, PowerPC, LoongArch, s390x ve SPARC için NASM, FASM ve GNU yazımı. `F5` derleyip çalıştırır; başka işlemcilerin, Arduino Uno'nun ve ARM Cortex-M kartlarının programları QEMU'da açılır (Linux). Hata ayıklarken komut komut ilerler; yazmaçları, bayrakları, yığını ve makine kodunu görürsün. İşlemci dosyadan tanınır; durum satırında tıklayınca değişir.
- **Kartlar:** PlatformIO projelerinde `Shift+F5` her kart için derleme, yükleme, yükleyip izleme ve test seçeneklerini listeler. Komut listesindeki **Seri monitör** ile proje olmadan da kapı ve hız seçersin.
- **Python:** Durum satırı açık dosyanın sürümünü ve sanal ortamını gösterir. Tıklayınca kurulu bir sürümü ya da projedeki bir ortamı seçer, yeni ortam oluşturursun. Çalıştır, yeni terminaller ve dil sunucusu seçimini kullanır.
- **Dil paketleri:** **Dosya → Temalar, diller ve notlar** küçük bir TOML dosyası oluşturur. Bu dosya herhangi bir dile, kendi yazdığın dile de, renklendirme, yorum, girinti, dil sunucusu, özet kuralı ve çalıştırma komutu ekler.
- **Özet ve commit'ler:** `Alt+2` açık dosyanın tanımlarını veya başlıklarını listeler. Commit'e tıklayınca mesajı ve değişen dosyalar görünür; her dosya renkli fark olarak açılır.
- **Binary dosyalar:** programlar ve metin olmayan dosyalar, arayabildiğin ve üzerine yazabildiğin baytlar olarak açılır. **Metinler** içindeki yazıları listeler; **Bilgi** ELF, PE ve Mach-O dosyalarının mimarisini, kütüphanelerini, bölümlerini ve sembollerini gösterir. **Görünüm → Hex olarak aç** aynısını metin dosyası için yapar.
- **Önizleme:** Markdown, HTML, CSV ve JSON; PNG, JPEG, GIF, WebP ve BMP görseller. `F4` sekmenin kendisini ikiye böler, sonra tamamını kaplar, sonra metne döner.
- **Markdown:** yazarken biçim, tıklanan görev kutuları, `[[bağlantılar]]`, tablo hizalama.
- **Dil sunucuları:** Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua, C#, assembly, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig, Java ve GDScript için tamamlama ve hata gösterme. Durum satırında dilin adına tıklayınca kurar, yeniden başlatır ya da kaldırırsın. Python, TypeScript, JavaScript, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig ve Java sunucularını yont kurar, ötekilerin nasıl kurulacağını gösterir. Önce projedeki, sonra sistemdeki kopya kullanılır. Üç dakika boyunca dosyası açık olmayan sunucu kapanır; yont'a on dakika dokunmazsan hepsi kapanır, ilk tuşta geri gelir (`server_sleep`). GDScript tamamlaması açık Godot düzenleyicinden, yoksa yont'un penceresiz açtığından gelir.
- **Java ve Minecraft modları:** Fabric, NeoForge ve Forge projelerinde her yükleyicinin kendi çalıştırma seçeneği vardır. Kaydettiğin yöntem oyun kapanmadan işler. Hata ayıklarken Minecraft'ın kendi kodunda da adım atabilir, breakpoint koyabilirsin. `F12`, `fabric.mod.json`, mixin listesi ve erişim dosyalarındaki sınıf adlarını açar. yont, projenin Gradle'ının çalışabildiği JDK'yı seçer ve listede unutulan mixin'leri söyler.
- **AI uyumluluğu:** `claude` ve `opencode` gibi komut satırı araçları yerleşik terminalde çalışır. Başka bir programın değiştirdiği satırlar işaretlenir ve parça parça geri alınabilir. Kaydetmediğin metnin üzerine yazılmaz.
- **Bağlam grafı:** dosyaların birbirine neden bağlı olduğunu gösterir. `Alt+B` açık dosyanın ve komşularının özetini kopyalar. Varsa [graphify](https://github.com/Graphify-Labs/graphify) çıktısı da okunur.
- **Görünüm:** 28 tema, küçük TOML dosyalarıyla kendi temaların (**Dosya → Temalar, diller ve notlar**) ve 9 arayüz dili (**Görünüm → Dil**). Dikey pencerede iki menü tipi vardır: alttaki **Menü** düğmesi panelleri editörün altında açar; **Görünüm → Tam ekran menü** seçilirse sol üstteki düğme tam ekran açar. İkisi de sekme açınca veya değiştirince kapanır.

## Güvenlik ve gizlilik

- Yont'ta telemetri yoktur; ağa yalnızca bir hata ayıklayıcıyı ya da tamamlama sunucusunu indirmeyi onaylarsan ya da JSON ve YAML şemalarını internetten almayı açarsan bağlanır. İndirilenlerin sürümü sabittir, özetleri denetlenir. Git ve terminaldeki programlar kendi bağlantılarını kurar.
- Dil sunucuları projedeki derleme betiklerini çalıştırabilir; bu yüzden her klasör için bir kez izin istenir.
- `.env` ve anahtar dosyaları kopyalanan bağlama hiçbir zaman eklenmez.
- Kaydedilmemiş metnin kurtarma kopyası bu bilgisayarda kalır ve yalnızca sen okuyabilirsin.
- **Dosya → Anonim kullanım** ya da `yont --private` geçmiş, oturum, düzen ve kurtarma kopyası yazmaz. Kaydettiğin dosyalar, indirilen araçlar ve kabuğun kendi geçmişi bunun dışındadır. **Ayarlar → Gizlilik** önbelleği, geçmişi, SSH kayıtlarını, ayarları ya da her şeyi siler.

## Sınırlar

- HTML önizlemesi sadedir: temel renkler ve düzen gösterilir, JavaScript ve gelişmiş CSS çalışmaz. Tam sayfa için **Tarayıcıda aç** düğmesi vardır.
- Graftaki kesikli çizgiler ad benzerliğine dayanan tahminlerdir.
- Çalışan Java programına yalnızca var olan yöntemlerin içindeki değişiklik geçer. Yeni yöntem ya da alan ve mixin değişikliği yeniden başlatma ister.
- Backspace kelime siliyorsa terminalin eski tuş kodu gönderiyordur; ayara `eski_backspace = true` yaz.
- Türkçe ve İngilizce dışındaki çeviriler ana dili o dil olan biri tarafından gözden geçirilmedi; [`src/translations.tsv`](../../src/translations.tsv) için düzeltmeler memnuniyetle karşılanır.

## Geliştirme

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` programı gerçek bir terminalde açar, tuş ve fare olayı gönderir, diskteki sonucu denetler. Metin motoru `src/text`, arayüz `src/app` altındadır; Git, terminal, graf ve dil sunucusu bağımsız modüllerdir.

Yeni bir arayüz dili için `src/translations.tsv` dosyasına bir sütun, `src/lang.rs` içindeki `ALL` listesine bir satır eklenir. Eksik metinleri test bildirir.

## Lisans

[MIT](../../LICENSE). Kod renkleri [two-face](https://codeberg.org/CosmicHarper/two-face) üzerinden bat projesinin sözdizimi ve tema dosyalarını kullanır.
