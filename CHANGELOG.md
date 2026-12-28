# Changelog · Sürüm geçmişi

## WinPerch 1.3.2

### English

- **Look:** the Perch, the dock, its panels, right click menus and cards have a very faint line around them, so they stand out from what is behind

### Türkçe

- **Görünüm:** Perch, dock, panelleri, sağ tık menüleri ve kartların çevresinde çok hafif bir çizgi var; böylece arkalarındakinden ayrılıyorlar

## WinPerch 1.3.1

### English

- **Fixed:** Steam games and other web shortcuts had a blank page instead of their icon in the start menu and in search
- **Fixed:** store app packages such as `.msix` had a blank page when no program opens them. They now have a package icon
- **Dock:** right click on the Start button has the Control Panel

### Türkçe

- **Düzeltildi:** Steam oyunları ve öteki web kısayolları, başlat menüsünde ve aramada simgeleri yerine boş kağıt gösteriyordu
- **Düzeltildi:** `.msix` gibi mağaza uygulaması paketleri, onları açan bir program yoksa boş kağıt gösteriyordu. Artık paket simgesi gösteriyor
- **Dock:** Başlat düğmesine sağ tıkta Denetim Masası var

## WinPerch 1.3.0

### English

- **Search finds Windows programs by file name:** `cmd`, `taskmgr`, `regedit` and others, in English and Turkish, in the start menu and in the Perch
- **Commands:** the search runs what Windows' Run box does, such as `services.msc`, `ping 1.1.1.1` or `%appdata%`
- **Right click in the Perch search:** run as administrator, open file location, copy path, pin to dock, uninstall
- **Ctrl+Shift+Enter** runs a search result as administrator
- **Dock:** right click on an empty part has Task Manager, on the Start button the Win+X menu, on an app run as administrator and end task
- **Start menu:** the bottom row has the Recycle Bin

### Türkçe

- **Arama, Windows programlarını dosya adıyla bulur:** `cmd`, `taskmgr`, `regedit` ve ötekiler; İngilizce ve Türkçe, hem başlat menüsünde hem Perch'te
- **Komutlar:** arama, Windows'un Çalıştır kutusunun yaptığını yapar: `services.msc`, `ping 1.1.1.1`, `%appdata%`
- **Perch aramasında sağ tık:** yönetici olarak çalıştır, dosya konumunu aç, yolu kopyala, dock'a sabitle, kaldır
- **Ctrl+Shift+Enter** arama sonucunu yönetici olarak çalıştırır
- **Dock:** boş yere sağ tıkta Görev Yöneticisi, Başlat düğmesinde Win+X menüsü, uygulamalarda yönetici olarak çalıştır ve görevi sonlandır
- **Başlat menüsü:** alt satırda Geri Dönüşüm Kutusu var

## WinPerch 1.2.4

### English

- **Fixed:** the update page opened from Settings closed at once. A page opened by a button in the Perch now waits about 10 seconds for the cursor
- **Fixed:** at some dock sizes a line one pixel high stayed open between a maximised window and a full or docked dock
- **Fixed:** Alt+F4 while a Perch page was in use closed all of WinPerch. It now closes only the page
- **Fixed:** deleting the last row of a list in the Perch could close the page, because the list became shorter than where the cursor was

### Türkçe

- **Düzeltildi:** Ayarlar'dan açılan güncelleme ekranı hemen kapanıyordu. Perch'te bir düğmeyle açılan sayfa artık fareyi yaklaşık 10 saniye bekler
- **Düzeltildi:** bazı dock boyutlarında büyütülmüş pencereyle tam ya da yapışık dock arasında bir piksellik açıklık kalıyordu
- **Düzeltildi:** bir Perch sayfası kullanılırken Alt+F4 WinPerch'in tamamını kapatıyordu. Artık yalnızca sayfayı kapatır
- **Düzeltildi:** Perch'te bir listenin son satırı silinince sayfa kapanabiliyordu, çünkü liste kısalıp farenin üstünde kalıyordu

## WinPerch 1.2.3

### English

- **Fixed:** at some dock sizes a line one pixel high stayed open under a full or docked dock

### Türkçe

- **Düzeltildi:** bazı dock boyutlarında tam ve yapışık dock'un altında bir piksellik açıklık kalıyordu

## WinPerch 1.2.2

### English

- **Screenshot light:** a soft white light shines in from the edges of the screen, window or area that was taken, so you can see the picture is saved. It does not appear in the picture
- **Fixed:** after changing the dock from floating to full or making it smaller, a gap stayed between maximised windows and the dock
- **Fixed:** Alt+F4 or another program could close the dock and it stayed away. It now stays open, and comes back within seconds if it closes unexpectedly

### Türkçe

- **Ekran görüntüsü ışığı:** alınan ekranın, pencerenin ya da alanın kenarlarından yumuşak beyaz bir ışık parlar; görüntünün kaydedildiği belli olur. Işık görüntüde çıkmaz
- **Düzeltildi:** dock yüzerden tama geçirilince ya da küçültülünce büyütülmüş pencerelerle dock arasında boşluk kalıyordu
- **Düzeltildi:** Alt+F4 ya da başka bir program dock'u kapatabiliyor, dock geri gelmiyordu. Artık açık kalır; beklenmedik biçimde kapanırsa birkaç saniye içinde geri gelir

## WinPerch 1.2.1

### English

- **Drag to the desktop:** hold a dragged file or folder on the show desktop line at the end of the dock and the desktop opens, so it can be dropped there
- **Win+Print Screen:** takes the whole screen in use with WinPerch instead of Windows
- **Fixed:** Print Screen in a full-screen game minimised it. The whole screen is now taken at once, without leaving the game

### Türkçe

- **Masaüstüne sürükleme:** sürüklenen dosya ya da klasör dock'un ucundaki masaüstünü göster çizgisinde kısa süre tutulunca masaüstü açılır, oraya bırakılabilir
- **Win+Print Screen:** kullanılan ekranın tamamını artık Windows değil WinPerch alır
- **Düzeltildi:** tam ekran oyunda Print Screen oyunu simge durumuna küçültüyordu. Artık oyundan çıkmadan ekranın tamamı hemen alınır

## WinPerch 1.2.0

### English

- **WinPerch Snip:** a new app for screenshots. Takes an area, a window, one display or all of them, now or after 3, 5 or 10 seconds, and lists the last ones to edit, copy or read
- **Screenshot keys:** Print Screen and Win+Shift+S now open WinPerch's own tool. Turn it off in Settings, General to give them back to Windows
- **Perch pages:** the icons at the top light up and grow when pointed at. Follows the icon growth setting
- **Fixed:** while the Perch was moving, clicks well below or beside it could open it again and again instead of reaching the window behind

### Türkçe

- **WinPerch Alıntı:** ekran görüntüsü için yeni uygulama. Alanı, pencereyi, tek ekranı ya da bütün ekranları hemen veya 3, 5, 10 saniye sonra alır; son görüntüleri düzenlemek, kopyalamak ya da yazısını almak için listeler
- **Ekran alıntısı tuşları:** Print Screen ve Win+Shift+S artık WinPerch'in kendi aracını açar. Ayarlar, Genel bölümünden kapatılınca tuşlar Windows'a döner
- **Perch sayfaları:** üstteki simgeler, üstlerine gelince aydınlanır ve büyür. Simge büyümesi ayarına uyar
- **Düzeltildi:** Perch hareket ederken epey altına ya da yanına yapılan tıklamalar arkadaki pencereye gitmek yerine onu tekrar tekrar açabiliyordu

## WinPerch 1.1.0
### English

- **Your own colours:** a colour picker for the accent and the background, with a `#RRGGBB` box and recent colours. The shade is adjusted when text would be hard to read
- **Sound bars:** can have a colour of their own, and the bass now starts in the middle
- **Themes:** larger, tidier previews, and a **Your own** theme with a background you choose
- **Pointing at apps:** icons on the Perch and in the start menu light up and grow, like on the dock. Follows the icon growth setting
- **Fixed:** a pinned program could stop opening and get a second dock icon after it updated itself (Discord, for example). The pin now follows the program

### Türkçe

- **Kendi renkleriniz:** vurgu ve arka plan için renk seçici, `#RRGGBB` kutusu ve son renkler. Yazılar zor okunacaksa rengin tonu ayarlanır
- **Ses çubukları:** kendi renkleri olabilir; baslar artık başta ortada gelir
- **Temalar:** daha büyük ve düzenli önizlemeler, arka planını sizin seçtiğiniz **Özel** tema
- **Uygulamaların üstüne gelince:** Perch'teki ve başlangıç menüsündeki simgeler dock'taki gibi aydınlanır ve büyür. Simge büyümesi ayarına uyar
- **Düzeltildi:** kendini güncelleyen bir programın (örneğin Discord) sabitlenmiş simgesi çalışmaz olup dock'ta ikinci bir simge çıkabiliyordu. Sabitlenen simge artık programı izler

## WinPerch 1.0.0

### English

- First public release
- **Updates:** tells you when a newer version is on GitHub; downloads only when you press Update, checks the file and reopens the program
- **Update mark on the dock:** shown only while there is a newer version

### Türkçe

- Herkese açık ilk sürüm
- **Güncelleme:** GitHub'da yeni sürüm çıkınca haber verir; yalnızca siz Güncelle deyince indirir, dosyayı doğrular ve programı yeniden açar
- **Dock'ta güncelleme işareti:** yalnızca yeni sürüm varken görünür

`Setup`: installer / kurulum · `Portable`: no installation / kurulumsuz · `SHA256SUMS.txt`: checksums / doğrulama değerleri
