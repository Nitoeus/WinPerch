# WinPerch geliştirme

[English](development.md) · **Türkçe** · [README'ye dön](../README.tr.md)

`cargo test screens -- --ignored` bütün görünümleri pencere açmadan `target/screens` içine çizer.
`WINPERCH_TEST_LANG=en` Türkçe yerine İngilizce çizer, `WINPERCH_TEST_ONLY=home,controls` yalnızca adı böyle başlayanları çizer.

## Yapı

```
src/
  base/
    runtime/   günlük, ayarlar, dil, bekçi süreç, servis iskeleti, Windows yardımcıları
    ui/        pencere, çizim, cam, gölge, hareket, tema, açılır menüler
  services/    Windows ile konuşan servisler; ekrana çizmez, `News` yollar
    system/    ses, parlaklık, medya, karıştırıcı, ağ, kablosuz, istatistik, güncelleme
    shell/     uygulamalar, alarmlar, rozetler, sabitlemeler, atlama listeleri, arama, birimler ve kurlar, hatırlatmalar, görev çubuğu, tepsi
    files/     pano, dönüştürücü, bırakma, notlar, Office, ekran görüntüsü, renk seçici, çizim, yazı tanıma
  dock/        çubuk, önizleme, diğer ekranlar
    mod.rs     dock penceresi, yerleşim, mesajlar
    panel.rs, menus.rs, drag.rs, naming.rs   panel, sağ tık menüleri, sürükle-bırak, klasör adı
    modules/   dock özellikleri: arka plan, takvim, bildirim, masaüstleri, uygulamalar; quick/ içinde hızlı ayarlar düğmesi ve sayfaları: ağ, ses, mikrofon, pil
    start/     başlangıç menüsü
  editor/      ekran görüntüsü düzenleyicisi
  tools/       WinPerch uygulamaları: hesap, çizim, notlar, resim, saat, alıntı; ortak pencere
  perch/       Perch: ekranın üstündeki panel
    mod.rs     Perch penceresi, yerleşim, mesajlar
    alarm.rs, news.rs, input.rs, timers.rs, rest.rs, tray_icon.rs   alarm, haberler, girdi, zamanlayıcılar, dinlenme, tepsi simgesi
    pages/     Perch sayfaları: müzik, arama, uygulamalar, hızlı ayarlar, pano, liste, takvim, görüntü, dönüştürücü, ayarlar
```

Servisler ekrana çizmez, `News` haberleri yollar. Biri hata verirse yalnız o yeniden başlar.
Dock ve Perch aynı süreçte, ayrı iş parçacıklarında çalışır: ekran kartı sürücüsü süreç başına ~50 MB tuttuğu için
aynı aygıtı paylaşırlar.

**Dock'a özellik ekleme:** `dock/modules/` içine `Module` yazan bir dosya koy, `modules/mod.rs` içindeki `all` listesine
bir satır ekle. Düğmenin eni, çizimi, paneli ve tıklaması o dosyadadır; yerleşimi ve animasyonu dock yapar.
Çıkarmak için o satırı sil.

**Perch'e sayfa ekleme:** `View` ve gerekiyorsa `Act` içine adını yaz, `perch/pages/` içine `Page` yazan bir dosya koy,
`ALL` listesine bir satır ekle. Çıkarmak için o satırı sil: sekmesi kalkar, başka sayfalardan ona giden düğmeler bir şey yapmaz.

**Seçenek ekleme:** `base/runtime/options.rs` içindeki tabloya bir satır, `perch/pages/settings/rows.rs` içinde grubuna bir satır ekle.

**Metin ekleme:** Arayüz metinleri `locales/en.json` ve `locales/tr.json` içindedir ve programın içine gömülür. Kodda
`i18n::t("anahtar")` ya da yer tutuculu `i18n::tf("anahtar", &[("n", &sayi)])` kullanılır; anahtarı iki dosyaya da ekle.
`cargo test` iki dosyanın aynı anahtarlara sahip olduğunu ve koddaki her anahtarın var olduğunu denetler.

Özellik yeni bir Windows bilgisi istiyorsa `services/` altındaki uygun gruba servisi, `News` içine haberi eklenir.

## Sürüm çıkarma

`Cargo.toml` içindeki sürümü yükselt, `CHANGELOG.md` dosyasının başına bölümünü ekle ve `v1.2.0` gibi bir etiket gönder.
GitHub Actions testleri çalıştırır, paketleri derler ve o bölümü sürüm notu yaparak yayımlar.
