<div align="center">
  <img src="assets/logo.png" alt="" width="88" height="88" />
  <h1>WinPerch</h1>
  <p>Windows 11 için hafif cam dock, başlangıç menüsü ve ekranın üstünde açılan Perch paneli.</p>
  <p>
    <a href="https://github.com/Nitoeus/WinPerch/releases/latest"><strong>İndir</strong></a> ·
    <a href="CHANGELOG.md">Sürüm geçmişi</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><a href="README.md">English</a> · <strong>Türkçe</strong></p>
  <img src="docs/images/tr.png" alt="WinPerch" width="900" />
</div>

## Özellikler

- **Dock**, Windows görev çubuğunun yerine: klasörler, canlı pencere önizlemesi, bildirim sayıları; ses, ağ ve bildirim panelleri; her ekranda.
- **Başlangıç menüsü:** klasörler, son dosyalar; yazım hatasını bağışlayan, hesap yapan ve birim çeviren arama.
- **Perch:** müzik, arama, hızlı ayarlar, pano geçmişi, hatırlatmalı liste, takvim ve sistem durumu bir fare hareketi uzakta.
- **Araçlar:** dosya dönüştürücü, düzenleyicili ve yazı tanıyan ekran görüntüsü, renk seçici, ses karıştırıcı.
- **WinPerch uygulamaları:** Hesap, Paint, Notlar, Resim ve Saat.
- **Temalar:** açık, koyu ya da duvar kâğıdınızın renginde. Türkçe ve İngilizce.
- **Ayak altında dolaşmaz:** tam ekran oyunda sessizdir. Kapanır ya da çökerse Windows'un görev çubuğu kendiliğinden geri gelir.

Hepsi **[kılavuzda](docs/guide.tr.md)** anlatılır.

## İndirme

Windows 11 (64 bit) gerekir. [Son sürüm](https://github.com/Nitoeus/WinPerch/releases/latest) sayfasından birini indirin:

| Dosya | |
| --- | --- |
| `WinPerch-*-Setup.exe` | Kurulum, yönetici izni istemez |
| `WinPerch-*-Portable.zip` | Taşınabilir, kurulum gerektirmez |

Dosyalar imzalı değildir, bu yüzden Windows SmartScreen uyarı gösterebilir. İndirdiğiniz dosyayı aynı sürümdeki `SHA256SUMS.txt` ile karşılaştırabilirsiniz:

```powershell
Get-FileHash .\WinPerch-*-Setup.exe
```

## Kullanım

İlk açılışta dock, Windows'un görev çubuğunun yerine geçer. Kapatmak için tepsideki WinPerch simgesine sağ tıklayıp **Dock** seçimini kaldırın.
Perch'ü açmak için imleci ekranın üst ortasına götürün. Ayarlar, dişli sayfasındadır.

## Güncelleme

WinPerch açılışta ve günde bir kez GitHub'da yeni sürüm olup olmadığına bakar ve yalnızca haber verir. Siz **Güncelle** düğmesine basmadan hiçbir şey indirilmez; kurulum dosyası çalıştırılmadan önce SHA-256 değeriyle doğrulanır. Taşınabilir sürüm bunun yerine indirme sayfasını açar.

<p align="center"><img src="docs/images/update-tr.png" alt="Güncelleme paneli" width="900" /></p>

Yeni sürüm varken dock'ta da bir işaret görünür.

## Güvenlik ve gizlilik

- Hesap ve izleme yoktur. WinPerch internete iki iş için bağlanır: GitHub'da güncelleme aramak ve döviz çevrilince TCMB'nin günlük kurlarını indirmek. Yazdığınız hiçbir şey gönderilmez. Kurlar Ayarlar, Genel bölümünden kapatılabilir.
- Win tuşu seçeneği bir klavye kancası kullanır; yalnızca Win tuşunun tek başına basılıp basılmadığına bakar. Tuşlar kaydedilmez.
- Bildirimlerin metni yalnızca paneli açıkken okunur ve hiçbir yere yazılmaz.
- Ayarlar, liste, notlar, arama geçmişi ve panoda sabitlenenler `%LOCALAPPDATA%\WinPerch` klasöründe kalır; **şifrelenmez**.
- Resimdeki yazı bilgisayarınızda okunur.

## Derleme

MSVC derleme araçlarıyla [Rust](https://rustup.rs) ve [Inno Setup 6](https://jrsoftware.org/isinfo.php) gerekir.

```powershell
cargo test
powershell -ExecutionPolicy Bypass -File scripts/package.ps1
```

Paketler `releases/` klasörüne yazılır. Kodun yapısı [WinPerch geliştirme](docs/development.tr.md) sayfasındadır.

## Teşekkür

Fikir ve görünüm [PixelPerch](https://github.com/Rover1218/PixelPerch)'ten esinlendi; kod ayrı yazıldı.

## Lisans

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.
