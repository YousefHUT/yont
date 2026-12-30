# yont

Terminalde çalışan, fareyle de kullanılan kod editörü. Kodu yapay zekayla yazan biri için tasarlandı: AI aracın alt
panelde çalışır, değiştirdiği satırlar anında işaretlenir, beğenmediğin parçayı tek tek geri alırsın.

*Yontmak: taşı, ağacı keserek biçim vermek.*

## Kurulum

Rust 1.92 veya üstü gerekir.

```bash
cargo install --path .
```

Sonra bir proje klasöründe `yont` yaz. `yont dosya.rs:12` doğrudan satıra gider.

## Neler var

- **Editör:** 221 sözdizimi, çoklu imleç, otomatik girinti ve parantez, bul/değiştir, projede arama, dosya bazında girinti ayarı
- **Markdown:** yazarken biçim, tıklanan görev kutuları, `[[bağlantılar]]`, tablo hizalama
- **Önizleme (`F5`):** Markdown, HTML, CSV ve JSON; PNG, JPEG, GIF, WebP ve BMP görseller doğrudan açılır. HTML terminalde sade gösterilir, tam hali için "Tarayıcıda aç" düğmesi vardır
- **Çalışma alanları:** birden çok klasör aynı anda açık durur (`Dosya` → Çalışma alanı ekle, `Alt+E` ile geçiş)
- **Görünüm:** 14 tema, Türkçe ve İngilizce arayüz, minimap, açılıp kapanan kenar paneli
- **AI takibi:** yerleşik terminal (`Alt+T`), dışarıdan değişen satırlar, parça parça geri alma
- **Git:** durum, fark, parça hazırlama, commit, dal, pull ve push
- **Bağlam grafı:** dosyaların birbirine neden bağlı olduğunu gösterir, AI'a verilecek özeti kopyalar (`Alt+B`). Varsa `graphify` çıktısını da okur
- **Dil sunucuları:** kuruluysa rust-analyzer, clangd, pyright, gopls ve benzerleriyle tamamlama ve hata gösterme

Pencere daraldığında veya dikey olduğunda düzen telefon uygulaması gibi alt çubuklu hale gelir.

## İlk bilinecek tuşlar

| Tuş | İş |
|---|---|
| `Ctrl+E` | Bütün komutlar |
| `Ctrl+P` | Dosya bul |
| `Alt+M` | Menü |
| `Ctrl+B` | Kenar panelini aç / kapat |
| `Alt+T` | Terminal |
| `F6` | Bölümler arasında geç |
| `F1` | Bütün kısayollar |

Kısayollar micro düzenindedir ve ayar dosyasından değişir (`Dosya` → Ayar dosyasını aç).

Backspace kelime siliyorsa terminalin eski tuş kodu gönderiyordur; ayara `eski_backspace = true` yaz.

## Platformlar

Linux'ta sınandı. Windows ve Android (Termux) için derleme denetiminden geçiyor, cihazda henüz denenmedi. macOS denenmedi.

yont ağa bağlanmaz ve kullanım verisi toplamaz.
