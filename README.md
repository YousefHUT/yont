<p align="center"><img src="assets/yont.svg" alt="Yont logosu" width="120"></p>

# Yont

Terminalde çalışan, fareyle de kullanılan kod editörü. Kodu yapay zekayla yazanlar için tasarlandı: AI aracın alt
panelde çalışır, değiştirdiği satırlar anında işaretlenir, beğenmediğin parçayı tek tek geri alırsın.

*Yontmak: taşı, ağacı keserek biçim vermek.*

> **English:** Yont is a terminal code editor written in Rust with full mouse support, micro-style shortcuts, Git, an
> embedded terminal, Markdown/HTML/CSV/JSON/image previews, language servers and a graph of how your files relate. Files
> changed by AI tools are marked line by line and can be reverted hunk by hunk. The interface is available in English
> (View → Language). A single file with no dependencies.

![Yont: dosya ağacı, minimap ve yerleşik terminal](assets/ekran.png)

## Kurulum

| Sistem | İndir | Adımlar |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Arşivi aç, `install -Dm755 yont ~/.local/bin/yont` çalıştır |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Klasöre çıkar, Windows Terminal'de `.\yont.exe` çalıştır |
| **macOS** (deneysel) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Arşivi aç, `xattr -d com.apple.quarantine yont` çalıştır, `yont`'u PATH'teki bir klasöre koy |
| **Android / Termux** (deneysel) | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | Termux'ta arşivi aç, `install -m755 yont $PREFIX/bin/yont` çalıştır |

**Arch Linux:** Paket tarifi depodadır; pacman ile kurulur ve kaldırılır.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Güncellemek için klasörde `git pull` ve `makepkg -si`, kaldırmak için `sudo pacman -R yont-bin` yeterlidir.

**Kaynaktan:** Rust 1.92 veya üstüyle `cargo install --git https://github.com/YousefHUT/yont`.

**Windows ve macOS:** Paketler imzalı değildir, sistem uyarabilir. İndirdiğin dosyanın özetini
[SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt) ile karşılaştır. Bu iki
sistemde ve Android'de sürüm yalnızca otomatik testlerle denendi.

## Kullanım

```bash
yont                    # bulunduğun klasörü aç
yont proje1 proje2      # klasörleri çalışma alanı olarak aç
yont src/main.rs:42     # dosyayı 42. satırda aç
```

| Tuş | İş |
|---|---|
| `Alt+M` | Menü |
| `Ctrl+E` | Bütün komutlar |
| `Ctrl+P` | Dosya bul |
| `Alt+F` | Projede ara |
| `Alt+T` | Terminal |
| `F5` | Önizleme |
| `F6` | Bölümler arasında geç |
| `Ctrl+B` | Kenar panelini aç / kapat |
| `F1` | Bütün kısayollar |

Kısayollar micro düzenindedir ve ayar dosyasından değişir (**Dosya → Ayar dosyasını aç**).

## Özellikler

- **Editör:** 221 sözdizimi, çoklu imleç, otomatik girinti ve parantez, bul/değiştir, projede arama, dosya bazında
  girinti ayarı, minimap. Kaydedilmemiş metin çökme sonrası geri yüklenir.
- **AI takibi:** `claude`, `opencode` gibi araçlar yerleşik terminalde çalışır. Dışarıdan değişen satırlar işaretlenir,
  **Değişim** panelinden parça parça geri alınır. Kaydetmediğin metnin üzerine yazılmaz.
- **Bağlam grafı:** dosyaların birbirine neden bağlı olduğunu gösterir. `Alt+B` seçili dosyanın özetini AI'a verilecek
  biçimde kopyalar. Varsa [graphify](https://github.com/Graphify-Labs/graphify) çıktısını da okur.
- **Git:** durum, fark, parça hazırlama, commit, dal, pull ve push.
- **Markdown:** yazarken biçim, tıklanan görev kutuları, `[[bağlantılar]]`, tablo hizalama.
- **Önizleme:** Markdown, HTML, CSV, JSON; PNG, JPEG, GIF, WebP ve BMP görseller.
- **Dil sunucuları:** kuruluysa rust-analyzer, clangd, pyright, typescript-language-server, gopls ve
  lua-language-server ile tamamlama ve hata gösterme.
- **Görünüm:** 14 tema, Türkçe ve İngilizce arayüz. Pencere daraldığında veya dikey olduğunda düzen telefon uygulaması
  gibi alt çubuklu hale gelir.

## Güvenlik ve gizlilik

- Yont ağa bağlanmaz, telemetri yoktur. Git ve terminaldeki programlar kendi bağlantılarını kurar.
- Dil sunucuları projedeki derleme betiklerini çalıştırabilir; bu yüzden her klasör için bir kez izin istenir.
- `.env` ve anahtar dosyaları AI bağlamına hiçbir zaman eklenmez.
- Kaydedilmemiş metnin kurtarma kopyası yalnızca senin okuyabileceğin izinle, bu bilgisayarda tutulur.

## Sınırlar

- HTML önizlemesi sadedir: temel renkler ve düzen gösterilir, JavaScript ve gelişmiş CSS çalışmaz. Tam görünüm için
  **Tarayıcıda aç** düğmesi vardır.
- Graftaki kesikli çizgiler ad benzerliğine dayanan tahminlerdir.
- Hata ayıklayıcı ve eklenti sistemi yoktur.
- Backspace kelime siliyorsa terminalin eski tuş kodu gönderiyordur; ayara `eski_backspace = true` yaz.

## Geliştirme

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` derlenen programı gerçek bir terminalde açar, tuş ve fare olayı gönderir, diskteki sonucu denetler.
Metin motoru `src/text`, arayüz `src/app` altındadır; Git, terminal, graf ve dil sunucusu birbirinden bağımsız modüllerdir.

Arayüz metinleri iki diliyle yan yana yazılır: `s!("Kaydet", "Save")`.

## Lisans

[MIT](LICENSE). Kod renkleri [two-face](https://codeberg.org/CosmicHarper/two-face) üzerinden bat projesinin
sözdizimi ve tema dosyalarını kullanır.
