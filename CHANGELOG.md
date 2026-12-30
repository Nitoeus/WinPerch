# Changelog · Sürüm geçmişi

## WinPerch 1.4.0

### English

- **New look:** what is selected looks the same everywhere, the open page of the Perch shows its name, small print is larger, and cards inside panels no longer have a line around them
- **One button for quick settings:** the network, sound, microphone and battery signs on the dock open one panel with Wi-Fi, Bluetooth, microphone, dark mode, night light, volume and brightness. Its arrows lead to nearby networks and to the volume of each app
- **Buttons on the dock:** Settings, Dock chooses whether the virtual desktops and the WinPerch apps are shown. The button of the WinPerch apps is off at first
- **Perch:** new music and quick settings pages
- **Start menu:** a calmer layout. All programs is a button at the top right, new programs and recent files stand side by side, and one power button has lock, sleep, restart and shut down
- **WinPerch Clock:** the time and the next alarm are written above the alarms
- **Tasks** understand times such as "5:30 pm", "6 pm" and "tomorrow 15.30"
- **File converter:** every page of a TIFF is converted, into one PDF or into a folder of pictures
- **Brightness:** the slider sets the display it is on
- **Ctrl+V** works in the start menu search and in the names of folders and alarms

#### Fixed

- **Your data:** settings, tasks, alarms, reminders, the list of notes and dock pins could be lost when their file could not be read for a moment, or when two parts of WinPerch wrote at the same time
- **Dock:** clicking an app sometimes did not bring its window to the front, such as when another window came in between, the hand slipped a little or the app showed a splash screen first
- **Dock:** many classic programs pinned from the start menu got a second icon when they were opened
- **Dock:** it came over a full-screen video on another display, a panel closed when the pointer left it while a slider was being dragged, and VPN and mobile data were shown as a cable
- **Perch:** an alarm nobody answered kept the later ones from ringing. Timer, battery and update messages that came while a page was open were never shown, and clicking some messages opened the wrong page
- **Perch:** one minute less on the timer could add time, and the wheel over notifications and settings changed the volume
- **Search:** Enter did nothing while the list was being prepared, and Esc closed the start menu together with the search
- **Screenshots:** clicking a window could take an empty part of the dock instead. A picture that cannot be saved is now at least on the clipboard, and the editor asks before unsaved drawings are lost
- **WinPerch Paint:** Ctrl+Z while drawing could close the program, a picture pasted onto an opened one replaced it, and Ctrl with + did not zoom on every keyboard
- **WinPerch Pictures:** transparency and the colours of phone photos are kept, and pictures added to the folder later show up
- **WinPerch Notes:** letters typed with AltGr ran shortcuts, and a very long line could close the window. A deleted note that is brought back has its reminder and its place on the desktop again
- **WinPerch Calc:** negative, very small and very large numbers in the converter, and "5 =" or "50% ="
- **File converter:** a full disk is reported as such, and presentations with a password are refused at once
- **Touchpads:** one small scroll no longer jumps many steps in the calendar, in lists and when zooming
- **12-hour clock:** the calendar, tasks, notifications and note reminders follow it too
- **Updates:** WinPerch apps with unsaved work ask before an update begins, and the update mark is on the docks of the other displays as well

### Türkçe

- **Yeni görünüm:** seçili olan her yerde aynı görünür, Perch'te açık sayfanın adı yazar, küçük yazılar büyüdü, panellerin içindeki kartların çevresinde artık çizgi yok
- **Hızlı ayarlar tek düğmede:** dock'taki ağ, ses, mikrofon ve pil işaretleri tek paneli açar: Wi-Fi, Bluetooth, mikrofon, koyu tema, gece ışığı, ses ve parlaklık. Oklar yakındaki ağlara ve her uygulamanın kendi sesine götürür
- **Dock düğmeleri:** sanal masaüstleri ve WinPerch uygulamaları düğmelerinin görünüp görünmeyeceği Ayarlar, Dock bölümünden seçilir. WinPerch uygulamaları düğmesi kapalı gelir
- **Perch:** müzik ve hızlı ayarlar sayfaları yenilendi
- **Başlat menüsü:** daha sade. Tüm programlar sağ üstte bir düğme, yeni programlarla son dosyalar yan yana, tek güç düğmesinde kilitle, uyku, yeniden başlat ve kapat var
- **WinPerch Saat:** alarmların üstünde saat ve sıradaki alarm yazar
- **Yapılacaklar** "yarın 15.30", "5:30 pm" ve "6 pm" gibi saatleri anlar
- **Dosya dönüştürücü:** TIFF dosyasının bütün sayfaları çevrilir; tek PDF'e ya da bir klasör dolusu resme
- **Parlaklık:** kaydırıcı, üstünde durduğu ekranı ayarlar
- **Ctrl+V** başlat menüsünün aramasında, klasör ve alarm adlarında da çalışır

#### Düzeltilenler

- **Verileriniz:** ayarlar, yapılacaklar, alarmlar, hatırlatmalar, not listesi ve dock'a sabitlenenler, dosyaları o an okunamazsa ya da WinPerch'ün iki parçası aynı anda yazarsa silinebiliyordu
- **Dock:** bir uygulamaya tıklayınca penceresi bazen öne gelmiyordu; örneğin araya başka bir pencere girdiğinde, el biraz kaydığında ya da uygulama önce açılış ekranı gösterdiğinde
- **Dock:** başlat menüsünden sabitlenen birçok klasik program açılınca ikinci bir simge çıkıyordu
- **Dock:** öteki ekrandaki tam ekran videonun üstüne çıkıyordu, kaydırıcı sürüklenirken imleç dışarı taşınca panel kapanıyordu, VPN ve mobil veri kablolu görünüyordu
- **Perch:** cevaplanmayan bir alarm sonrakileri susturuyordu. Bir sayfa açıkken gelen zamanlayıcı, pil ve güncelleme haberleri hiç gösterilmiyordu, bazı balonlara tıklayınca yanlış sayfa açılıyordu
- **Perch:** zamanlayıcıda bir dakika azaltmak süreyi uzatabiliyordu, bildirimlerin ve ayarların üstünde tekerlek sesi değiştiriyordu
- **Arama:** liste hazırlanırken Enter bir şey yapmıyordu, Esc aramayla birlikte başlat menüsünü de kapatıyordu
- **Ekran görüntüsü:** pencereye tıklayınca onun yerine dock'un boş alanı alınabiliyordu. Kaydedilemeyen görüntü artık en azından panoda, düzenleyici de kaydedilmemiş çizimleri kapatmadan önce sorar
- **WinPerch Paint:** çizerken Ctrl+Z programı kapatabiliyordu, açılan resmin üstüne yapıştırılan resim onun yerine geçiyordu, Ctrl ile + her klavyede yakınlaştırmıyordu
- **WinPerch Resim:** saydamlık ve telefon fotoğraflarının renkleri korunur, klasöre sonradan eklenen resimler de görünür
- **WinPerch Notlar:** AltGr ile yazılan harfler kısayolları çalıştırıyordu, çok uzun bir satır pencereyi kapatabiliyordu. Geri alınan not, hatırlatmasını ve masaüstündeki yerini de geri alır
- **WinPerch Hesap:** çeviricide eksi, çok küçük ve çok büyük sayılar; "5 =" ve "50% ="
- **Dosya dönüştürücü:** disk doluysa öyle yazar, parolalı sunumlar baştan reddedilir
- **Dokunmatik yüzey:** küçük bir kaydırma takvimde, listelerde ve yakınlaştırırken artık onlarca adım atlamaz
- **12 saat biçimi:** takvim, yapılacaklar, bildirimler ve not hatırlatmaları da buna uyar
- **Güncelleme:** kaydedilmemiş işi olan WinPerch uygulamaları güncelleme başlamadan önce sorar, güncelleme işareti öteki ekranların dock'unda da çıkar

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
