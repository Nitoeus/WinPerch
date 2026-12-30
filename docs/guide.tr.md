# WinPerch kılavuzu

[English](guide.md) · **Türkçe** · [README'ye dön](../README.tr.md)

## Dock

- **Uygulamalar:** Sol tık açar, öne getirir ya da küçültür. Orta tık yeni pencere açar.
- **Sağ tık menüsü:** Dock'un kendi camından; ok tuşları, Enter ve Esc ile de gezilir. Uygulamanın son dosyaları ve kendi kısayolları; altında yönetici olarak çalıştır, sabitle, kapat ve görevi sonlandır. Görevi sonlandırınca kaydedilmemiş çalışma kaybolur.
- **Boş yere sağ tık:** Görev Yöneticisi, WinPerch ayarları, ses çubukları ve başlat menüsünü özelleştirme.
- **Başlat düğmesine sağ tık:** Windows'un Win+X ile açtığı menü: Aygıt Yöneticisi, Disk Yönetimi, Terminal, Çalıştır, kapatma ve ötekiler.
- **Bildirim sayısı:** Okunmamış bildirimler simgenin üstünde yazar, uygulamayı öne getirince silinir.
- **Sıralama:** Sabit simgeler sürüklenerek dizilir. Dikkat isteyen uygulamada kırmızı nokta belirir.
- **Sürükleyip sabitleme:** Masaüstünden ya da Gezgin'den bir kısayolu, programı, klasörü ya da dosyayı dock'a sürükleyin; çizginin gösterdiği yere sabitlenir. Aslı yerinde kalır.
- **Klasör:** Sabit bir simgeyi ötekinin üstünde kısa süre bekletip bırakınca ya da sağ tıktaki **Klasöre ekle** ile oluşur. Tıklayınca içi açılır, üstteki ada tıklayınca ad değişir. Sağ tık klasörden çıkarır ya da klasörü dağıtır.
- **Önizleme:** İmleç açık bir uygulamada durunca pencerelerinin canlı görüntüsü çıkar.
- **Arka plan uygulamaları:** Ok düğmesi tepsi simgelerini gösterir; tek, çift ve sağ tık uygulamaya iletilir.
- **Her ekran:** Her monitörün kendi dock'u vardır. Arka plan uygulamaları yalnız ana ekrandadır.
- **Hızlı ayarlar:** Sağdaki ağ, ses, mikrofon ve pil işaretleri tek düğmedir. Panelinde Wi-Fi, Bluetooth, mikrofon, koyu tema, gece ışığı (Windows'un kendi ayarını açar), WinPerch ayarları, ses ve ekran izin veriyorsa o ekranın parlaklığı durur. Mikrofon işaretine sağ tık mikrofonu kapatır ya da açar; kapalıyken üstünde kırmızı nokta durur.
- **Ses:** Dock üstünde fare tekerleği sesi değiştirir, hoparlöre sağ tık sessize alır. Hızlı ayarlarda sesin yanındaki ok ses sayfasını açar: çıkış aygıtı (açılır liste) ve uygulamaların sesi.
- **Ağ:** Hızlı ayarlarda Wi-Fi düğmesindeki ok bağlantıyı, Wi-Fi anahtarını ve yakındaki ağları açar. Kayıtlı ağa tıklayınca bağlanır; yeni ağın parolası Windows'un kendi penceresinde yazılır.
- **Ses çubukları:** Kapalı gelir; açılınca ses çalarken dock'un üstünde sese göre oynar: ortada baslar, iki uçta tizler (istenirse baslar solda). Yalnızca hoparlörden çalanı ölçer, mikrofonu dinlemez, kayıt tutmaz; tam ekran oyunda durur. Ayarlar, **Ses çubukları** bölümünden açılır; yüksekliği, sıklığı, kalınlığı, hareketi, rengi, saydamlığı ve basların yeri önizlemeye bakarak seçilir; Renk satırındaki **Özel** renk seçiciyi açar. Dock'un boş yerine sağ tık da bu bölümü açar.
- **Bildirimler:** Zil, Windows'un bildirimlerini listeler. Tıklayınca uygulaması açılır, çarpı siler, **Temizle** hepsini siler.
- **Sanal masaüstleri:** Her nokta bir masaüstüdür, uzun olanı açık olandır. Tıklayınca geçiş, yeni masaüstü ve kapatma paneli açılır. Ayarlar, Dock bölümünden kapatılır.
- **WinPerch uygulamaları:** Hesap, Paint, Notlar, Resim, Saat ve Alıntı'yı açan düğme. Kapalı gelir; Ayarlar, Dock bölümünden açılır.
- **Takvim:** Saate tıklayınca açılır.
- **Güncelleme işareti:** Yalnızca yeni bir WinPerch sürümü çıkınca görünür, güncelleme sayfasını açar.
- **Masaüstü:** En sağdaki ince çizgi masaüstünü gösterir; bir daha tıklayınca pencereler geri gelir. Sürüklenen dosya ya da klasör üstünde kısa süre tutulunca da masaüstü açılır, oraya bırakılabilir.

## Başlangıç menüsü

Dock'un Başlat düğmesi açar. Yazınca uygulama, dosya ve Windows ayarı arar; yukarı ve aşağı ok seçer, Enter açar, Tab sayfa değiştirir.
Yazım hatası olsa da en yakın adlar bulunur. Yazının ortasına tıklayınca imleç oraya gider.
Windows'un kendi programları dosya adıyla, İngilizce ve Türkçe adıyla da bulunur: `cmd`, `taskmgr`, `regedit`.
Komutlar Windows'un Çalıştır kutusundaki gibi çalışır: `services.msc`, `ping 1.1.1.1`, `%appdata%`, `shell:startup`. Yalnızca yazı basan komutun penceresi işi bitince kapanır; `cmd /k ipconfig` pencereyi açık tutar.
Ctrl+Shift+Enter ya da Ctrl+Shift basılıyken tıklamak programı yönetici olarak çalıştırır. Perch'ün aramasında da böyledir.
İşlem yazınca (`125*8`, `(3,5+2)/4`, `2^10`, `200+%15`) sonuç en üstte çıkar, Enter panoya kopyalar. Perch'ün aramasında da böyledir.
Birim ve döviz de çevrilir: `20 dolar kaç tl`, `5 mil km`, `100 f c`, `2 bin euro dolar`.

- **Ana sayfa**: sabitlenenler, klasörler, son bir ayda eklenen programlar ve son dosyalar.
- **Tüm programlar**: sağ üstteki düğme açar; harflere göre dizilidir, sağdaki harf o bölüme götürür.
- **Klasör**: Yeni klasör düğmesiyle ya da bir programı ötekinin üstüne bırakarak oluşur. İçinde Program ekle düğmesi vardır,
  adına tıklayınca ad değişir. Programı geri okunun üstüne bırakmak klasörden çıkarır.
- **Sağ tık**: Başlat'a ya da dock'a sabitler, klasöre ekler, yönetici olarak çalıştırır, dosya konumunu açar, Windows'un program kaldırma sayfasını açar. Dosyanın yolunu kopyalar.
- **Özelleştirme**: arama kutusundaki fırça ya da dock'ta boş yere sağ tık açar. Simge boyutu, menünün eni ve boyu, açılış sayfası,
  simge adları, son eklenenler, son dosyalar ve klasör kısayolları seçilir.
- **Alt satır**: hesap, bu bilgisayar, belgeler, indirilenler, resimler, Geri Dönüşüm Kutusu, Windows ayarları ve güç düğmesi: kilitle, uyku, yeniden başlat, kapat.

Mağaza uygulamalarının kurulum tarihi bilinmez: WinPerch'un ilk çalışmasından sonra görünenler yeni sayılır.

Win tuşu ve Ctrl+Esc bu menüyü açar, Windows'unki açılmaz. Win+E gibi kısayollar değişmez. Ayarlar, Genel bölümünden kapatılır.
Bunun için bir klavye kancası kurulur: yalnız tek başına basılan Win tuşuna ve [ekran alıntısı tuşlarına](#ekran-görüntüsü) bakar, basılan tuşları kaydetmez. İki seçenek de kapalıyken kurulmaz.

## WinPerch uygulamaları

Perch'ün Uygulamalar sayfasında, başlangıç menüsünde ve aramada dururlar, dock'a da sabitlenirler. Dock'a hepsini açan bir düğme de konabilir (Ayarlar, Dock). Kendi pencerelerinde çalışırlar, kapalıyken bellek kullanmazlar.

- **WinPerch Hesap**: tuşlarla ya da klavyeyle dört işlem, yüzde, parantez, üs ve karekök. Enter sonucu yazar, Ctrl+C kopyalar, Esc temizler.
  Son 50 işlem sağda durur, tıklayınca o sonuçla devam edilir; pencere kapanınca silinir.
  Başlıktaki **Çevir** (Ctrl+Tab) döviz, uzunluk, ağırlık, sıcaklık, alan, hacim, hız ve veri boyutu çevirir. Kurlar TCMB'nin günlük
  satış kurlarıdır, anlık piyasa değildir; yanında tarihi yazar.
- **WinPerch Paint**: kalem, fosforlu kalem, silgi, çizgi, ok, kutu, daire, boya kovası, yazı, kırpma ve renk alma. Shift çizgiyi düzeltir,
  kutuyu kare yapar. Ctrl+tekerlek yakınlaştırır, boşluk tuşuyla sürüklemek resmi kaydırır. Yapıştırılan resim yerine sürüklenir,
  Enter bitirir. PNG ya da JPG kaydeder; açılan resmin üstüne sormadan yazmaz.
- **WinPerch Notlar**: yazılan kendiliğinden kaydedilir. İğne düğmesi notu masaüstüne tutturur; bilgisayar açılınca yerine gelir.
  Ctrl+N yeni not, Ctrl+F arama. Silinenler 30 gün saklanır. Perch'ün Uygulamalar sayfasındaki kutuya yazılan da buraya düşer.
  Notlar `%LOCALAPPDATA%\WinPerch\notes` klasöründe düz metin dosyalarıdır, şifrelenmez.
  - **Yapılacaklar:** satır başına `[] ` yazmak ya da kutu düğmesi tıklanan bir kutu koyar; Enter yeni kutulu satır açar.
  - **Hatırlatma:** zil düğmesinden hazır bir saat seçilir ya da "cuma 15:00" gibi yazılır. Zamanı gelince Perch söyler, tıklayınca not açılır.
    Notlar kapalı olabilir ama WinPerch açık olmalıdır; kaçan hatırlatma sonraki açılışta gösterilir.
  - **Metin dosyaları:** TXT, LOG ve MD kendi penceresinde açılır, not listesine karışmaz. Ctrl+S kaydeder, Ctrl+Shift+S farklı kaydeder, Ctrl+O başka dosya açar.
    Harf kodlaması ve satır sonları dosyadaki gibi kalır. 2 MB'tan büyük ya da metin olmayan dosya açılmaz.
- **WinPerch Resim**: klasördeki resimleri ok tuşlarıyla gezdirir. Tekerlek yakınlaştırır, sürüklemek kaydırır; R ve L döndürür, C kırpar,
  P resmi Paint'e gönderir. Kaydederken nereye yazılacağını sorar. Kaydedilen dosyada çekim yeri ve tarihi gibi fotoğraf bilgileri kalmaz;
  hareketli GIF'in yalnızca ilk karesi görünür.
- **WinPerch Saat**: alarm (üstte saat ve sıradaki alarm yazar), turlu kronometre ve dünya saatleri. Alarmı Perch çalar: Saat penceresi kapalı olabilir ama WinPerch açık olmalıdır.
  Tam ekran oyunda 20 saniye ses verir, balonu oyundan çıkınca gösterir. Bilgisayar kapalıyken ya da uykudayken çalmaz, kaçan alarm sonradan bildirilir.
- **WinPerch Alıntı**: alanı ya da pencereyi, tek ekranı ya da bütün ekranları hemen veya 3, 5, 10 saniye sonra alır. Ekran görüntüleri klasöründeki son altı resmi listeler:
  düzenle, kopyala, yazısını al, klasörde göster. Ekrandan renk de seçer. Ok tuşları resim seçer, Enter düzenler, Ctrl+C kopyalar, Esc geri sayımdan vazgeçer ya da pencereyi kapatır.

**Varsayılan yapmak:** Ayarlar, Varsayılanlar bölümünde uygulamanın yanındaki **Seç**, Windows Ayarları'nda o uygulamanın sayfasını açar;
seçim orada yapılır, çünkü Windows programların kendini varsayılan yapmasına izin vermez. Resim ve Paint resim türleri, Notlar TXT, LOG ve MD için, Hesap
ve Saat Windows'un `ms-calculator:` ve `ms-clock:` bağlantıları için seçilebilir. Kurulum onları "Birlikte aç" listesine de ekler ve kaldırılırken siler.
Kurulumsuz sürümde kayıt ilk **Seç** ile yapılır; klasörü silmeden önce `winperch.exe --withdraw-defaults` kayıtları temizler.

## Ses karıştırıcı

Her uygulamanın sesi ayrı ayarlanır, simgesine tıklayınca susar. Solda sesin çıkacağı aygıt seçilir.
Perch'te ya da dock'ta, hızlı ayarlardaki sesin yanındaki ok açar.

## Ayarlar

Perch'ün dişli sayfasında, tepsi menüsünde ya da dock'un boş yerine sağ tıklayınca açılır. Solda bölümler vardır:

- **Görünüm**: tema, vurgu rengi, cam saydamlığı; Perch, dock ve simge boyutları.
- **Perch**: gün, saniye ve müzik gösterimi, açılış hızı ya da yalnız tıklayınca açılma, ilk sayfa, büyütülmüş pencerede çizgi, Perch ya da gizli.
- **Balonlar**: ses, parça, bildirim, Caps Lock, bağlantı ve pil balonları ayrı ayrı; balon süresi.
- **Sekmeler**: Perch'ün üstünde hangi sayfaların görüneceği (tıkla) ve sırası (sürükle).
- **Dock**: biçim, otomatik gizlenme, simge büyümesi, önizleme, bildirim sayıları, uygulama adları ve üstündeki düğmeler.
- **Ses çubukları**: dock'un üstündeki çubukların görünümü ve hareketi, canlı önizlemeyle.
- **Ekranlar**: her monitör için Perch ve dock ayrı ayrı.
- **Genel**: Windows ile başlama, Win tuşu, ekran alıntısı tuşları, oyun modu, 12/24 saat, döviz kurları, animasyon hızı, dil (Sistem, English, Türkçe).

## Dil

İlk açılışta Windows'un dili Türkçeyse Türkçe, değilse İngilizce açılır. Ayarlar, Genel bölümündeki **Dil** seçimi
bunun önüne geçer ve saklanır; seçim değişince WinPerch kendini kapatıp yeniden açar.

## Oyun modu

Ana ekranda tam ekran bir oyun ya da video açılınca WinPerch balon göstermez ve arka planda daha az çalışır. Masaüstüne dönünce o sırada gelen
bildirimlerin sayısını ve biten dönüştürmeleri tek satırda söyler. Ayarlardan kapatılır.

## Temalar

Windows (kendi renkleri ve vurgusuyla, açık ya da koyu), siyah/beyaz, deniz, orman, gün batımı, gül ve menekşe hazır gelir; **Duvar kâğıdı** teması rengini masaüstü
resminden alır ve onunla değişir. Vurgu rengi ayrıca seçilebilir: sekiz renk, Windows'un kendi rengi ya da duvar kâğıdınınki.
Her temanın açık ve koyu hali vardır.

**Kendi renkleriniz:** son tema (**Özel**) ve son vurgu rengi, renk seçiciyi açar. Renk alanında ve altındaki şeritte sürükleyin ya da `#4CC2FF` gibi bir kod yazın.
Yazılar zor okunacaksa rengin yalnızca tonu ayarlanır. Son dokuz renk saklanır.

## Dosya dönüştürücü

Dosyayı ekranın üst ortasındaki Perch'e sürükleyip bırakın, biçimi seçin. Yeni dosya aslının yanına kaydedilir, aslı değişmez.

| Tür | Olabileceği biçimler |
|---|---|
| Resim | PNG, JPG, PDF (birden çok resim tek PDF olur), TIFF, BMP. TIFF dosyasının bütün sayfaları çevrilir: tek PDF'e ya da bir klasör dolusu resme |
| Ses | MP3, M4A, WAV, FLAC |
| Video | MP4, MP4 720p, MP3, M4A, WAV |
| PDF | JPG, PNG (her sayfa ayrı resim) |
| Word, Excel, PowerPoint | PDF (Microsoft Office ya da LibreOffice kuruluysa) |

Her şey bilgisayarda yapılır: belgeler kurulu Office ile, ötekiler Windows'un kendi çözücüleriyle. HEIC, AVIF ve bazı videolar için Microsoft Store'daki codec
uzantısı gerekebilir.

## Ekran görüntüsü

Print Screen, Win+Shift+S, WinPerch Alıntı ya da Perch'ün kamera sayfası açar. Sürükleyince alan, tıklayınca pencere alınır; Esc vazgeçer. Sayfadan
istenen tek ekran ya da bütün ekranlar da alınabilir. Görüntü panoya konur ve `Resimler\Ekran Görüntüleri` klasörüne PNG olarak kaydedilir;
Perch'ten açılabilir ya da dönüştürücüye gönderilebilir.

Bu tuşlar Windows'un aracı yerine bunu açar; hiçbir Windows ayarı değişmez. Ayarlar, Genel bölümünde **Ekran alıntısı tuşları** kapatılınca tuşlar Windows'a döner,
bizimki Ctrl+Print Screen ile açılır. Alt+Print Screen her zaman Windows'undur.

Win+Print Screen kullanılan ekranın tamamını hemen alır. Tam ekran oyun ve videoda Print Screen ile Win+Shift+S de böyle yapar; oyun simge durumuna küçülmez.

Alınan yerin kenarlarında parlayan beyaz ışık görüntünün kaydedildiğini gösterir. Görüntüde çıkmaz; ekranı tamamen kendine alan (exclusive) oyunlarda görünmeyebilir.

- **Düzenle**: ok ve kutu çizer, seçilen yeri bulanıklaştırır. Ctrl+Z geri alır, Enter kaydeder, Esc kapatır. Sonuç yeni dosya olarak kaydedilir ve panoya konur, asıl görüntü değişmez.
- **Yazı al**: görüntüdeki yazıyı panoya kopyalar. Windows'un kendi tanıyıcısını kullanır; dilin Windows'ta kurulu olması gerekir.
- **Renk seç**: sayfadan ya da Ctrl+Shift+Print Screen ile açılır. İmlecin yanındaki büyüteç noktayı gösterir, ok tuşları bir piksel kaydırır; tıklayınca `#1E88E5` gibi renk kodu panoya kopyalanır, Esc vazgeçer.

## Perch

| Ne | Nasıl |
|---|---|
| Aç | İmleci üst ortadaki hapa getir |
| Ara | Alt+Space (doluysa Ctrl+Alt+Space). Enter açar, Ctrl+Enter klasörde gösterir, Ctrl+Shift+Enter yönetici olarak çalıştırır, sağ tık ötekileri gösterir, Esc kapatır |
| Ses | Ses tuşları ya da Müzik sayfasının üstünde fare tekerleği |
| Pano | Kopyalanan son 30 yazı ve resim (en çok 8 resim). Tıklayınca öndeki uygulamaya yapışır. Raptiye kalıcı yapar, ötekiler yalnız bellekte tutulur |
| Yapılacaklar | "çay 5 dk", "yarın 9:30 dişçi", "kira cuma" yazınca zamanı gelince hatırlatır |
| Takvim | Günün altındaki noktalar yapılacaklardır. Güne tıkla, + ile o güne ekle. Tekerlek ayı değiştirir |

Tam ekran oyun ve videoda gizlenir, ekran alıntısı tuşları dışındaki kısayollarını bırakır. Büyütülmüş pencerede ince çizgiye iner.
Windows'un açık ya da koyu temasını izler.

Ayarlar, Ekranlar bölümünden her ekranda gösterilebilir. Yapılacaklar, pano ve zamanlayıcı bütün ekranlarda ortaktır; arama ve ayarlar
imlecin olduğu ekranda açılır.

Kapalıyken saati ve günü, müzik çalarken kapağı ve çalan sese göre oynayan çubukları gösterir.

## Bilinen sınırlar

- Word, Excel ve PowerPoint dosyaları için Microsoft Office ya da LibreOffice kurulu olmalıdır. Parolalı belgeler dönüştürülmez.
- Son dosyalar, Windows'un Kişiselleştirme > Başlat ayarında son kullanılan öğeler kapalıysa boş kalır.
- Bildirim sayısı yalnız Windows'a bildirim gönderen ya da sayıyı pencere başlığında yazan uygulamalarda çıkar.
- Tam ekran uygulamada Perch gizli olduğu için dosya bırakılamaz.
- Yönetici olarak çalışan bir pencere öndeyken Win tuşunu yalnız Windows duyar: önce onun menüsü görünür, WinPerch kendi menüsünü hemen ardından açar. O sırada ekran alıntısı tuşları Windows'un aracını açar.
- Yönetici olarak çalışan bazı uygulamaların arka plan simgesi görünür ama tıklamaya yanıt vermeyebilir.
