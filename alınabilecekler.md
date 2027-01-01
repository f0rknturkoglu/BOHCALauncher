# Alınabilecekler

Başka oyun kitaplıklarında olup BOHCA'da olmayan fikirler. Son bakış: 1 Ocak 2027, 73 proje.

Buradakilerin hiçbiri kararlaştırılmış iş değil; neyin yapılacağını sahibi seçer. Seçilen fikir
[yol haritasına](ROADMAP.md) adım olarak geçer, buradan silinir. Rakiplerle karşılaştırma da orada,
[Rivals](ROADMAP.md#rivals) bölümünde duruyor.

**Nasıl okunur**

- **No** fikri kısaca söylemek içindir: "C5'i yap" ya da "1. grubu yap" yeter.
- **★** benim önerim: işe yarar, riski az. Hepsi [Önce bunlar](#önce-bunlar) bölümünde gruplu.
- **⚠** hukuk, hesap ya da oyunun bozulması yönünden önce karar ister.
- **Boy:** S küçük, M orta, L büyük iş. Tahmindir.
- **BOHCA'da bugün** boşsa kodda ve kılavuzda karşılığını bulamadım.
- Davranış alınır, kod alınmaz. Çoğu proje GPL lisanslı.

**Ne kadar güvenilir:** Projelerin tanıtım sayfaları ve sürüm notları okundu, hiçbiri kurulup
denenmedi. Bir fikrin yanında adı geçen proje onu yaptığını söylüyor; iyi yapıp yapmadığı bilinmiyor.

[Önce bunlar](#önce-bunlar) ·
[A Kitaplık](#a-kitaplık-ve-arama) ·
[B Oyun sayfası](#b-oyun-sayfası) ·
[C Başlatma](#c-oyunu-başlatma-ve-kapatma) ·
[D Panel](#d-oyun-sırasında-panel) ·
[E Klip](#e-klip-ve-ekran-görüntüsü) ·
[F Başarımlar](#f-başarımlar) ·
[G İstatistik](#g-süre-ve-istatistik) ·
[H Koltuk modu](#h-koltuk-modu-ve-el-konsolu) ·
[I Kurulum](#i-kurulum-indirme-ve-disk) ·
[J Kayıtlar](#j-kayıtlar-ve-eşitleme) ·
[K Fiyat](#k-fiyat-istek-listesi-ve-keşif) ·
[L Arkadaşlar](#l-arkadaşlar-ve-paylaşma) ·
[M Emülatörler](#m-emülatörler-ve-eski-oyunlar) ·
[N Görüntü](#n-kare-hızı-ve-görüntü) ·
[O Modlar](#o-modlar) ·
[P Görünüm](#p-görünüm) ·
[Q Windows ve güven](#q-windows-ve-güven) ·
[R Yeni kaynaklar](#r-yeni-kaynaklar) ·
[Almayalım](#almayalım) ·
[Gezilen projeler](#gezilen-projeler)

## Önce bunlar

25 yıldızlı fikir, beşerli beş grupta. Küçük işler önde, büyükler sonda; her grup kendi başına bitebilir.
Hiçbiri ⚠ taşımıyor. Ayrıntılar aşağıda, kendi bölümlerinde.

**1. Oyuna girerken ve çıkarken** (hepsi S)

| No | Fikir | Neden şimdi |
| --- | --- | --- |
| C5 | Oyunla birlikte program açmak | Discord, OBS ya da mod yöneticisi; N5 de bununla çözülür |
| C10 | Profillere ortam değişkeni | Başlatma profillerinde eksik kalan parça |
| C12 | Oyun kapanınca kısa özet | Süre, açılan başarımlar ve kare hızı artık elimizde |
| G7 | Sayımı elle duraklatmak | Süre, en çok güvenilen sayımız |
| I14 | "Disk takılı değil" demek | Oyun silinmiş sanılmasın |

**2. Panel ve kumanda** (hepsi S)

| No | Fikir | Neden şimdi |
| --- | --- | --- |
| D2 | Çalan şarkı; sonraki, duraklat | Oyundan çıkmadan |
| D9 | Panelde ne görüneceğini seçmek | Panel kalabalıklaştı |
| D10 | Paneli kumandadan açmak | Kısayol yalnız klavyede |
| E13 | Kumandayla klip ve ekran görüntüsü | D10 ile aynı altyapı |
| H4 | Pil, Wi-Fi ve kumandanın pili | Koltukta saatten başka bir şey görünmüyor |

**3. Başarım ve süre** (hepsi S)

| No | Fikir | Neden şimdi |
| --- | --- | --- |
| F4 | Üç başarımı sabitlemek | Panelde de görünür |
| F8 | Başarımı elle işaretlemek | Epic ve GOG'da gelmeyenlere çare |
| F12 | Nadir başarıma yaldızlı çerçeve | Nadirlik oranı zaten var |
| G3 | Haftanın günü, günün saati | Oturumlar kayıtlı, yalnız çizilecek |
| G5 | Yıllık hedef | Durumların üstüne kurulur |

**4. Haber ve güven** (hepsi S)

| No | Fikir | Neden şimdi |
| --- | --- | --- |
| K4 | İndirim bitmeden haber vermek | İstek listesi ve bildirimler hazır |
| K5 | Amazon Prime ve GOG'un bedava oyunları | Epic'inkiler var. Önce açık bir kaynak bulunmalı |
| Q16 | Bildirimleri türüne göre seçmek | Oyun sırasında susturmak da burada |
| J5 | Geri yüklemeden önce ne değişecek | Yanlış yedeği geri yüklemeyi önler |
| Q9 | Tanı paketi | Bir şey bozulunca tek dosya göndermek yeter |

**5. Daha büyük işler** (hepsi M)

| No | Fikir | Neden şimdi |
| --- | --- | --- |
| A4 | Listeyi gruplara bölmek | Kitaplığın en görünür eksiği |
| C4 | Eksik Visual C++, DirectX ve .NET'i bulmak | "Neden açılmadı" bölümünü tamamlar |
| C8 | Oyuna özel çözünürlük, yenileme hızı, HDR | Ekran her durumda eski hâline dönmeli |
| J11 | Yeni PC'ye tek dosyayla taşınmak | Girişler hariç |
| R2 | Steam Aile paylaşımındaki oyunlar | "Paylaşılan" diye, sahip olunandan ayrı |

## A Kitaplık ve arama

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| A4 ★ | Listeyi gruplara bölmek: duruma, mağazaya, türe, yıla göre | [Heronite], [Arkor], [SquareDeck] | M | Sıralama var, grup başlığı yok |
| A7 | Oyunu fareyle koleksiyona sürüklemek | [Kuro] | S | Sağ tık ve toplu düzenleme var |
| A8 | Koleksiyonlara kapak; en sevilenleri üste sabitlemek | [efxlve], [Arnav Games] | S | |
| A10 | Akıllı koleksiyonu dosya olarak paylaşmak | [Kanso] | S | Kurallar hazır, yalnız dışa aktarma eksik |
| A11 | Örnekten kural çıkarmak: birkaç oyun seç, benzerlerini önersin | [Repressurizer] | M | |
| A12 | Kitaplığı tablo olarak dışa aktarmak (CSV, Markdown) | [Kanso], [Playroom], [KoiPage] | S | JSON var |
| A13 | Gizli oyunları PIN ile korumak | [Arkor] | S | Gizleme var, kilit yok |
| A14 | Çevrim içi sürekli oyunları tek kişiliklerden ayrı tutmak | [Playroom] | S | Hazır akıllı koleksiyon olabilir |
| A15 | Yarım yıldız ya da 100 üzerinden puan | [Heronite], [Playroom] | S | Yıldız var |
| A16 | Oyunları S'den D'ye sıralama tablosu | [Playroom] | M | Paylaşmalık resim de çıkar |
| A17 | "Son eklenen" ve satın alma tarihi | [Heronite] | M | Her mağaza bu tarihi vermiyor |
| A19 | Eski demoları ve hediye edilen kopyaları topluca temizlemek | [Irori] | S | Sağlık sayfasına uyar |
| A20 | Paketlerle gelen oyunları ayrı süzmek (itch.io, Humble) | [Heroic] | S | itch.io paketleri kitaplığı şişiriyor |

## B Oyun sayfası

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| B3 | Kaldığın bölümü ve görevi kayıt dosyasından okumak | [Continue?] | L | Oyun başına ayrı iş; ancak çok sevilen birkaç oyun için |
| B4 | Ek içerikleri (DLC) ve hangilerine sahip olduğunu göstermek | [Heronite], [Heroic] | M | GOG kurulumunda adları geçiyor, sayfada yok |
| B5 | Şu an kaç kişi oynuyor | [OpenPlay] | S | Steam açıkça veriyor |
| B6 | OpenCritic puanı | [OpenPlay] | S | Steam değerlendirmeleri var |
| B7 | PCGamingWiki, SteamDB ve rehber bağlantıları | [efxlve] | S | |
| B8 | Kılavuz kitapçığını okumak (eski oyunlar) | [Boxshelf] | M | ⚠ Taranmış kitapçıkların hakları belirsiz |
| B9 | Notlara resim ve yapılacaklar listesi | [efxlve], [SquareDeck] | M | Düz metin not var |
| B11 | Yeniden yapımları asıl oyunla bağlamak, sürelerini toplamak | [Hearth] | M | Kopyalar birleşiyor, farklı sürümler bilerek ayrı |
| B12 | Kapağın üstünde durunca fragman oynasın | [VEXA] | M | Koltuk modunda var, masaüstünde yok |
| B13 | Steam Deck uygunluğu | [LiftOff], [Playroom] | S | El konsolu kullanan için |

## C Oyunu başlatma ve kapatma

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| C4 ★ | Eksik Visual C++, DirectX ve .NET paketlerini bulmak | [VEXA] | M | Söyleyip Microsoft sayfasını açmalı, sessizce kurmamalı |
| C5 ★ | Oyunla birlikte program açmak, bitince kapatmak (OBS, Discord, mod yöneticisi) | [Vitra], [Heronite], [Raspberry X] | S | |
| C6 | Öncesinde ve sonrasında betik çalıştırmak | [Heronite], [Vitra], [SquareDeck] | S | Yalnız kişinin kendi yazdığı |
| C7 | Oyun bitince boşta kalan mağaza programlarını kapatmak | [Hurbex] | S | İndirme ya da kayıt eşitlemesi sürüyorsa dokunmamalı |
| C8 ★ | Oyuna özel ekran: çözünürlük, yenileme hızı, HDR; sonra eskisine dönmek | [Hex], [SquareDeck] | M | BOHCA çökse de ekran geri dönmeli |
| C9 | Oyuna özel ses çıkışı (kulaklık, televizyon) | [Hex], [SquareDeck] | M | Windows'un açık bir yolu yok, önce araştırılmalı |
| C10 ★ | Başlatma profillerine ortam değişkeni | [Kanso] | S | Parametre ve klasör var |
| C11 | Oyun gerçekten görünene kadar mağaza pencerelerini örten açılış ekranı | [SquareDeck], [Selene], [Hurbex] | M | Hata penceresi altında kalmamalı |
| C12 ★ | Oyun kapanınca öne dönmek ve kısa bir özet göstermek | [Hurbex], [SquareDeck], [Kanso] | S | |
| C13 | İki mağazadaki aynı oyunda "yalnız bu kez şu kopya" | [Irori], [efxlve] | S | Kopya seçimi var, bir seferlik yok |
| C14 | Oyun için hazır ayar kümeleri: bir kez hazırla, çok oyuna uygula | [Heronite], [Arkor] | M | |

## D Oyun sırasında: panel

Bugün: süre, başarımlar, not, her programın sesi, ekran görüntüsü, klip, kare hızı ve ekran kartının
sıcaklığı, oyunu kapatma.

| No | Fikir | Kimde var | Boy | Not |
| --- | --- | --- | :-: | --- |
| D2 ★ | Çalan şarkı; sonraki, duraklat | [PS5 Launcher], [CouchDesk], [EmberDeck] | S | Windows her müzik programı için ortak yol veriyor |
| D4 | Saat, pil ve "iki saattir oynuyorsun" hatırlatması | [OmniMeter] | S | Hatırlatma kapalı gelmeli |
| D5 | Panelin bir parçasını ekrana sabitlemek | [efxlve] | M | Örneğin yalnız not ya da kare hızı |
| D6 | Rehber videosunu oyunun yanında küçük pencerede açmak | [efxlve] | L | WebView ister; ana pencere kuralını bozmaz ama ağırdır |
| D7 | Panel açıkken oyunu durdurmak | [PS5 Launcher], [Omakade] | M | ⚠ Çevrim içi oyunda bağlantı kopar. Omakade bu yüzden geri adım attı |
| D8 | Oyunu askıya alıp başka oyuna geçmek, sonra kaldığı yerden sürdürmek | [SquareDeck] | L | ⚠ Hile korumalı oyunlarda olmaz; her oyun uyanmaz |
| D9 ★ | Panelde hangi parçaların görüneceğini seçmek | [PS5 Launcher], [Irori] | S | |
| D10 ★ | Paneli koldan açmak için düğme seçmek | [Heronite], [Irori] | S | Kısayol yalnız klavyeden; değiştirilebiliyor |
| D11 | İkinci ekranda ya da telefonda canlı panel | [EmberDeck], [Hex] | L | Ev ağında küçük bir sunucu açmak demek |

## E Klip ve ekran görüntüsü

Bugün: Shift+F7 ile son 15 saniyeden 5 dakikaya kadar, kırpma, başarım açılınca kendiliğinden klip;
yalnız iki ekran kartlı bilgisayarlarda.

| No | Fikir | Kimde var | Boy | Not |
| --- | --- | --- | :-: | --- |
| E1 | Tek ekran kartlı bilgisayarlar | [Cut], [Haymaker], [RunItBack] | M | Bekliyor: ölçüm için böyle bir PC gerek. Denemek için `BOHCA_TRY_CLIPS_ON_ONE_CARD` ortam değişkeni yeter |
| E4 | Discord'a sığacak küçük kopya çıkarmak | [Cut] | M | Cut 20 MB altına indiriyor |
| E5 | Mikrofonu ve sohbeti ayrı ses kanalına almak | [Haymaker], [Glint], [RunItBack], [Cut] | M | Bugün yalnız oyunun sesi |
| E6 | Tuşa ikinci basışta aynı klibi uzatmak | [Glint] | S | Art arda anlar tek dosyada kalır |
| E7 | Tuşu basılı tutunca daha uzun parça | [Haymaker] | S | |
| E8 | Kayda nokta koymak, sonra o ana atlamak | [Kuro] | M | |
| E9 | Elle başlatılan uzun kayıt | [RunItBack], [Cut], [VEXA] | M | Çökmede en çok son saniye kaybolmalı |
| E10 | Maç olaylarından kendiliğinden klip: CS2, Dota, LoL | [Kuro], [Haymaker] | L | Oyunların verdiği resmî olay kanalıyla; ekran okumadan |
| E11 | Yüksek ses anlarını bulup önermek | [Haymaker] | M | Her oyunda çalışır, yanılabilir |
| E12 | Oyunların kendi ekran görüntüsü klasörleri | [Cove] | S | Steam, Game Bar ve kendi görüntülerimiz var |
| E13 ★ | Kol düğmesiyle klip ve ekran görüntüsü | [PS5 Launcher], [Haymaker], [Hydra] | S | |
| E14 | Kaydın oyunu ne kadar yavaşlattığını ölçen küçük deneme | [Haymaker], [Kuro] | M | "Sende %2" demek güven verir |

## F Başarımlar

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| F3 | Başarım başına not ve rehber bağlantısı | [efxlve], [SquareDeck] | S | Oyun başına not var |
| F4 ★ | Peşinde olduğun üç başarımı sabitlemek; panelde de görünsün | [efxlve] | S | "Bitmesine az kalanlar" var |
| F5 | Açma serisi ve aylık sayı | [efxlve] | S | |
| F6 | %100 bitince küçük tören ve paylaşmalık kart | [Arnav Games], [SquareDeck] | S | Az hareket ayarına uymalı |
| F7 | Arkadaşınla başarım karşılaştırmak | [Playnite Achievements], [Hydra] | M | Arkadaşlar var, başarımları yok |
| F8 ★ | Başarımları elle işaretlemek | [Playnite Achievements], [efxlve] | S | Epic'te açık olduğu hâlde gelmeyenler için çare; "elle" diye görünmeli |
| F9 | PlayStation kupaları | [Playnite Achievements], [Playroom], [Heronite] | M | ⚠ Resmî yolu yok; Sony'nin koşullarına bakılmalı |
| F10 | RPCS3, shadPS4, Vita3K ve Xenia kupaları | [Taiga], [Hydra], [Irori], [Playnite Achievements] | M | Yerel dosyadan okunur, hesap istemez |
| F11 | Battle.net, Riot ve tek oyunlar (FFXIV, Guild Wars 2) | [Playnite Achievements] | M | Battle.net'in başarımları BOHCA'da yok |
| F12 ★ | Nadir başarımı yaldızlı çerçeveyle göstermek | [Playnite Achievements] | S | En nadirler ayrı listeleniyor |
| F13 | Kupa puanı ve seviye | [Playnite Achievements], [PS5 Launcher] | S | Oyunlaştırma; herkes sevmez, kapatılabilmeli |

## G Süre ve istatistik

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| G3 ★ | Haftanın hangi günü, günün hangi saati | [Kuro], [Cove], [VEXA] | S | |
| G4 | Geçen yılla karşılaştırma | [Kanso] | S | |
| G5 ★ | Yıllık hedef: "bu yıl 12 oyun bitir" | [Heronite], [Arkor] | S | Durumlar ve bitiş tarihi üstüne kurulur |
| G6 | Oynadığın günlere günlük notu | [Heronite], [Arkor], [SquareDeck] | M | Oyuna not var, güne yok |
| G7 ★ | Sayımı elle duraklatmak | [Hearth] | S | |
| G8 | Oyun başına "boşta geçeni de say" | [Hearth] | S | Boşta geçen süre ayrı gösteriliyor |
| G9 | Saat başı maliyet: ödediğin para bölü süre | | S | Özel alana fiyat yazılabiliyor; kimsede görmedim, benim fikrim |
| G11 | Süreyi Epic'e geri yazmak | [Heroic] | S | ⚠ Hesaba yazmak demek; varsayılan kapalı |
| G12 | itch.io'nun kendi süresini okumak | [Heroic] | S | |
| G13 | Tek oyunluk istatistik kartını resim olarak paylaşmak | [Kanso], [LunaBox], [Hurbex] | S | Yıl için var |

## H Koltuk modu ve el konsolu

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| H2 | Windows'un Xbox modunda ana uygulama olmak | [Mantel], [AnyFSE], [PS5 Launcher] | M | Bekliyor: büyük ihtimalle paketli kurulum, yani ertelenen Faz 8 gerek. BOHCA'yı AnyFSE ile denemek bugün mümkün |
| H4 ★ | Pil, Wi-Fi ve kolun pili | [Mantel], [Cove], [Hurbex] | S | Pil biliniyor ama gösterilmiyor |
| H5 | Ekran parlaklığı | [LiftOff], [Mantel], [PS5 Launcher] | S | Dizüstünde kolay, dış monitörde her zaman çalışmaz |
| H6 | Bluetooth ile kol eşlemek | [PS5 Launcher], [Arkor] | M | |
| H7 | Wi-Fi'ye koltuktan bağlanmak | [PS5 Launcher], [CouchDesk], [Arkor] | M | El konsolunda şart, masaüstünde gereksiz |
| H8 | Ekran koruyucu: kitaplıktan resimler ve saat | [Backlog], [Heronite], [Kanso], [CouchDesk] | M | OLED ekranları da korur |
| H9 | Birden çok ana ekran düzeni | [Heronite], [VEXA], [OpenPlay] | L | |
| H10 | Kapaklar 3B kutu olsun; çevir, aç, diski çıkar | [Boxshelf], [VEXA], [Kame] | L | Çok güzel ama pahalı |
| H11 | Telefon kumanda ya da klavye olsun | [CouchDesk], [Hex] | L | QR ile bağlanıyor; ev ağında sunucu ister |
| H12 | Sunshine ve Moonlight: oyunları televizyona yayın listesine eklemek | [Irori], [Cove], [Omakade], [Arkor] | M | Yayını BOHCA yapmaz, yalnız listeyi yazar |
| H13 | Netflix, YouTube, Spotify kutucukları | [CouchDesk], [Mantel], [LiftOff] | M | BOHCA'yı oyun dışına taşır |
| H14 | Koleksiyona ya da menüye müzik | [Irori], [VEXA] | S | Oyun başına müzik var |
| H15 | Menü ses temaları | [PS5 Launcher] | S | Kısa sesler var, değişmiyor |
| H16 | Açılış videosu | [OpenPlay], [AnyFSE] | S | |
| H17 | Aile için profil: seçili oyunlar, günlük süre, PIN | [Hex], [PS5 Launcher], [Gavilya] | L | Gerçek bir ebeveyn kilidi değildir; öyle sunulmamalı |
| H18 | Televizyonda ve el konsolunda boyut kendiliğinden uysun | [Cove] | S | Arayüz boyutu elle seçiliyor |
| H19 | DualSense tetik ve ışık ayarı | [VEXA], [PS5 Launcher] | L | Kol sürücüsü ister; oyunlarla çakışabilir |
| H20 | Koldaki düğme yerleşimini çevirmek (A/B), titreşimi kapatmak | [efxlve] | S | Nintendo kolu kullanan için |
| H21 | Aynı ekranda iki kişi: oyunu iki kez açıp bölmek | [Couchlink], [PartyDeck] | L | ⚠ Steam taklidi gerekebiliyor; bizim işimiz değil gibi |

## I Kurulum, indirme ve disk

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| I3 | Kuyruğu sürükleyerek sıralamak | [Heroic] | S | |
| I6 | Kaldırınca geride kalan dosyaları göstermek | [Heronite] | M | Yalnız göstermeli, kendiliğinden silmemeli |
| I7 | Az oynananı sıkıştırılmış arşive almak | [efxlve] | L | Onarım verisiyle birlikte. Yeniden indirmek çoğu kez daha kolay |
| I8 | Ölçülü bağlantıda indirmemek | [Arkor] | S | Windows söylüyor |
| I9 | Sığmayacak Steam güncellemesini önceden söylemek | [Arnav Games] | S | Depolama haritasına uyar |
| I10 | Kurulumun ne kadar süreceğini tahmin etmek | [SquareDeck] | S | |
| I11 | Game Pass oyununu BOHCA'dan kurmak | [LiftOff], [Mantel] | M | Windows'un kendi kurucusuyla; hangi yolla olduğu araştırılmalı |
| I12 | Epic oyununu BOHCA'dan kurmak | [Heroic], [Rare], [Hydra], [Taiga] | L | ⚠ Hepsi Legendary kullanıyor; bilinen bir yol ama Epic'in izniyle değil |
| I13 | Amazon oyununu BOHCA'dan kurmak | [Heroic] | L | ⚠ Aynı durum |
| I14 ★ | Takılı olmayan diskteki oyunu "disk takılı değil" diye göstermek | [Arnav Games] | S | Silinmiş sanılmasın; bugün ne yaptığı denenmeli |

## J Kayıtlar ve eşitleme

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| J3 | Aynı dosyayı iki kez saklamamak | [Hoard] | M | Büyük kayıtlarda çok yer kazandırır |
| J5 ★ | Geri yüklemeden önce ne değişecek göstermek | [Repressurizer], [efxlve] | S | |
| J6 | Google Drive, OneDrive, Dropbox ya da WebDAV'a doğrudan | [Cove], [SaveState], [KoiPage], [LunaBox] | L | Bugün seçilen klasörü bulut programı eşitliyor; çoğu kişiye yeter |
| J7 | Epic ve GOG bulut kayıtları | [Heroic], [Arkor], [Legendary] | L | ⚠ Yanlış yönde eşitleme kayıt siler |
| J9 | Kısayolu pencereye bırak, kayıt klasörünü bulsun | [SaveState] | S | |
| J11 ★ | Yeni PC'ye taşınma: her şey tek dosyada, girişler hariç | [OpenPlay], [Vitra], [Hex] | M | Hex girişleri de bir kodla taşıyor; o kısım riskli |

## K Fiyat, istek listesi ve keşif

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| K2 | Daha çok resmî mağaza: Humble, Fanatical, GMG | [Irori], [Cove] | M | Aynı kaynakla gelir |
| K4 ★ | İndirim bitmeden haber vermek | [Kanso] | S | |
| K5 ★ | Amazon Prime ve GOG'un bedava oyunları | [BAKLOG], [Hex] | S | Epic'inkiler var |
| K6 | Kitaplığa göre yeni oyun önermek, sebebini söyleyerek | [Cove], [Arnav Games] | M | Kendi PC'nde hesaplanmalı |
| K7 | Game Pass'e giren ve çıkacak oyunlar | [Arnav Games], [Mantel] | M | Abonelik biliniyor, "yakında gidiyor" yok |
| K8 | Toplam bütçe ve alışveriş süzgeci | [Irori] | S | Oyun başına hedef fiyat var |
| K9 | "Ne oynasam?" için üç kapalı kart | [Kanso] | S | Öneri var; bu yalnız daha eğlenceli bir görünüş |
| K10 | Ruh hâline göre öneri: kısa, sakin, eşli | [SquareDeck] | S | Süreye göre süzme var; sakin ve eşli yok. Yapay zekâsız olur |

## L Arkadaşlar ve paylaşma

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| L2 | Arkadaşın oyununa katılmak | [Hurbex] planında | M | Steam'de bağlantıyla olur, ötekiler ayrı iş |
| L3 | Panelden Discord sesli sohbeti: kim var, sustur | [PS5 Launcher], [EmberDeck] | M | Discord numarası zaten sahibini bekliyor |
| L4 | Discord'da görünmesin diye oyun başına gizleme | [efxlve] | S | Discord açılınca birlikte yapılmalı |
| L5 | Başarımları Discord'a ya da ntfy'a göndermek | [Playroom] | S | Kullanıcının kendi adresiyle, sunucusuz |
| L6 | Arkadaşlarla sohbet | [Hydra], [SteamInRust] | L | ⚠ Kendi sunucusu ya da mağazaların kapalı yolları gerekir |

## M Emülatörler ve eski oyunlar

Bugün: RetroArch, Dolphin, PCSX2, DuckStation, PPSSPP; kurma, güncelleme, geri alma.

| No | Fikir | Kimde var | Boy | Not |
| --- | --- | --- | :-: | --- |
| M2 | Daha çok sistem: RPCS3, Cemu, xemu, Xenia, Azahar, melonDS, Flycast | [SquareDeck], [Arkor], [Hydra] | L | Her biri ayrı ayrı denenmeli |
| M3 | Çok diskli oyunu tek oyun saymak | [SquareDeck] | S | `.m3u` listesi varsa oluyor; listeyi BOHCA kendisi yapabilir |
| M4 | Oyunu dosya adından değil içeriğinden tanımak | [Taiga], [Boxshelf] | M | Redump ve No-Intro listeleriyle |
| M5 | Geniş ekran ve 60 kare yamaları, hile kodları | [Irori] | M | Emülatörün kendi yama listesinden |
| M6 | HD doku paketleri | [Irori] | L | ⚠ Kaynağı belirsiz olanlar var |
| M7 | ScreenScraper'dan kapak ve kartuş resmi | [Irori], [SquareDeck] | M | Hesap ister |
| M8 | Konsol görüntüsü: tüplü ekran efekti ve çerçeveler | [SquareDeck] | M | RetroArch ayarını yazmak demek |
| M9 | Anlık kayıtları (save state) resimli listelemek | [SquareDeck] | M | |
| M10 | Oyun başına farklı emülatör | [Arkor] | S | Bugün sistem başına seçiliyor |
| M11 | RomM sunucusuna bağlanmak | [Irori], [SaveState], [Playroom] | M | Kendi sunucusu olanlar için |
| M12 | Topluluğun PC'ye taşıdığı konsol oyunları | [Heronite], [Irori], [Hydra], [SquareDeck] | L | ⚠ Hukuk yönü belirsiz; sahibi karar verir |

## N Kare hızı ve görüntü

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| N2 | Sürücü güncellemesinden önce ve sonra karşılaştırmak | [Arnav Games] | M | Oturum başına ölçüm artık var |
| N3 | Oyundaki DLSS sürümünü göstermek ve yenilemek | [Kanso], [Irori], [Arkor] | M | ⚠ Oyunun dosyası değişir. Yalnız NVIDIA imzalı dosya, eskisi saklanarak; hile koruması varsa asla |
| N4 | Oyun başına kare sınırı | [Irori], [SquareDeck], [ButterCap] | M | Oyunun içine girmeden zor; RTSS varsa ona yazılabilir |
| N5 | Lossless Scaling'i oyunla açmak | [VEXA], [Vitra] | S | Ayrı, ücretli program; C5 bunu da karşılar |
| N6 | Ekran kartı sürücüsü eski mi? | [VEXA] | S | Yalnız haber vermeli |
| N7 | Özel tema rengini oyunun kapağından almak | [Arnav Games], [Irori] | S | Oyun sayfasında var, bütün arayüzde yok |
| N8 | Küçük kapakları yapay zekâyla büyütmek | [Hex] | L | Daha iyi kapak bulmak çoğu kez yeter |

## O Modlar

Nexus Mods kararı sahibini bekliyor; o karar çıkmadan buraya dokunulmaz.

| No | Fikir | Kimde var | Boy | Not |
| --- | --- | --- | :-: | --- |
| O1 | Nexus Mods | [Irori], [Heronite], [Arkor] | L | ⚠ Nexus'a program olarak kayıt şart |
| O2 | Mod sırasını sürükleyerek değiştirmek, LOOT ile önermek | [Irori], [Arkor] | M | Bethesda oyunları için |
| O3 | FOMOD kurulum soruları | [Arkor] | M | Nexus olmadan da `.zip` ile gelebilir |
| O4 | r2modman profillerini içe aktarmak | [Kuro] | S | Kod ile paylaşım var |
| O5 | Steam Atölyesi ve GameBanana | [Irori] | L | Atölyede yalnız kurulu öğeleri göstermek küçük bir ilk adım olur |

## P Görünüm

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| P1 | Kendi temanı iki ya da beş renkten yapmak; kodla paylaşmak | [VEXA], [efxlve], [Kanso] | M | Okunurluk kendiliğinden denetlenmeli |
| P2 | Düzeni de değiştiren temalar ve eklentiler | [Heronite], [Irori], [Kanso], [Pegasus] | L | İlk sürümden sonra diye yazılı |
| P3 | Ana sayfadaki kartları sürükleyip gizlemek | [KoiPage], [EmberDeck] | M | |
| P4 | Açılışta hangi sayfa gelsin | [Arnav Games] | S | |
| P5 | Saydamlığı azaltmak; Windows ayarına uymak | [Cove], [Glint] | S | Az hareket ve kontrast var |
| P6 | Mevsime ya da günün saatine göre arka plan | [Kanso], [SquareDeck] | S | Süs |
| P7 | Kapak biçimleri: disk, kartuş, çerçeve | [Irori], [SquareDeck] | S | |
| P9 | Seçenekleri canlı önizlemek: uygulamadan önce gör | [VEXA], [Cove] | S | |
| P11 | Kapak ve resimleri kırpmak | [KoiPage] | S | |

## Q Windows ve güven

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| Q3 | `bohca://` bağlantıları | [Irori], [Heronite] | S | `bohca.exe --play` var; H12 bağlantıyla kolaylaşır. Dışarıdan gelen bağlantı oyunu sormadan açmamalı |
| Q4 | Nereden olursa olsun küçük arama penceresi | [Raspberry X] | S | Ctrl+K yalnız BOHCA açıkken |
| Q7 | Yayınlanmış ölçümler: açılış, bellek | [Irori], [SteamInRust], [Playnite Fullscreen GPUI] | S | Yol haritasında var, README'de yok. En güçlü yanımız |
| Q8 | Örnek kitaplıkla deneme (`--demo`) | [Omakade], [SteamInRust], [Hurbex] | S | Ekran görüntüsü çekmek için de gerek |
| Q9 ★ | Tanı paketi: adları ve anahtarları silinmiş günlükler, tek dosya | [PS5 Launcher], [SteamInRust], [Repressurizer] | S | Çökme günlüğü var. Göndermeden önce içi görülmeli |
| Q10 | Güvenli açılış: bozuk ayarla da açılsın | [Heronite] | S | |
| Q11 | WinGet ve Scoop | [Heronite], [Heroic], [Rare] | S | Yayın kararından sonra |
| Q12 | ARM64 sürümü | [Heronite], [SimpleLauncher] | M | Deneyecek bir cihaz gerek |
| Q13 | Kurulumsuz (taşınabilir) sürüm | [Chez Haruo], [PS5 Launcher], [Repressurizer] | S | Yayın kararından sonra |
| Q14 | Komut satırı: listele, başlat, yedekle | [LunaBox], [Hoard], [Repressurizer] | M | |
| Q15 | BOHCA çökse de süre sayılsın diye ayrı küçük yardımcı | [Arnav Games] | M | Açık oturum on saniyede bir yazılıyor; kazanç az |
| Q16 ★ | Bildirimleri türüne göre seçmek, oyun sırasında susturmak | [PS5 Launcher] | S | Bildirim merkezi var, tür seçimi yok |

## R Yeni kaynaklar

| No | Fikir | Kimde var | Boy | BOHCA'da bugün ve not |
| --- | --- | --- | :-: | --- |
| R2 ★ | Steam Aile paylaşımındaki oyunlar | [Irori], [Kanso], [Repressurizer] | M | "Sahip" değil "paylaşılan" diye görünmeli |
| R3 | Steam'e QR ile giriş; anahtar istemeden tüm oyunlar | [LiftOff], [Mantel] | M | ⚠ Kendi anahtarını istemek bugün en zor kurulum adımımız. Yolun Steam kurallarına uyup uymadığına bakılmalı |
| R4 | Humble Bundle | [Heroic], [Lutris], [Hex] | M | |
| R5 | PlayStation'da oynananlar, salt okunur | [Irori], [Heronite], [Playroom], [BAKLOG] | M | ⚠ F9 ile aynı soru |
| R6 | Nintendo Switch oyunları, Exophase üzerinden | [Heronite] | M | Herkese açık profil ister |
| R7 | GOG Galaxy'den etiketler ve durumlar | [Cove], [Raspberry X] | S | Galaxy'nin dosyasını zaten okuyoruz |
| R8 | LaunchBox, Heroic ve başka kitaplıklardan geçiş | [Cove], [LunaBox] | M | Playnite var. Cove Heroic'i, LunaBox Playnite'ı ve görsel roman programlarını okuyor |
| R9 | Diskleri tarayıp mağazasız oyunları motorundan tanımak | [Kuro], [Hydra], [Hoard] | M | Bugün tek tek `.exe` ekleniyor |
| R10 | Bulut oyun: GeForce NOW, Xbox Cloud | [Hex], [CouchDesk], [LiftOff], [Arnav Games] | M | "Kurmadan oyna" düğmesi; tarayıcıda açılır |
| R11 | Abonelikler: EA Play, Ubisoft+ | [Arnav Games], [Playnite] istekleri | M | PC Game Pass var |
| R12 | Görsel romanlar için VNDB | [KoiPage], [LunaBox] | M | Dar kitle, ama sadık |
| R13 | Oyun olmayan programlar için ayrı raf | [efxlve], [Mantel], [Vitra], [Heronite] | S | Blender, OBS gibi; istatistiğe karışmamalı |
| R14 | Aynı mağazada iki hesap | [efxlve], [Hex] | L | Eşlerin ya da kardeşlerin ortak PC'si |
| R15 | Aynı bilgiyi birkaç kaynaktan alan başına seçmek | [Playnite] istekleri, [Irori] | M | Kaynaklar görünüyor; sıralarını kişinin seçmesi yok |

## Almayalım

| Ne | Kimde gördük | Neden |
| --- | --- | --- |
| Korsan kaynaklar, torrent, debrid | [Hydra], [VEXA], [Arachnel] | Hukuk. Yol haritası da hayır diyor |
| Oynamadan süre kasmak | [SteamInRust] | Steam kurallarını çiğner, hesabı yakar |
| Steam taklidiyle çok oyunculu oynatmak | [PartyDeck], [Couchlink] | Korsanla aynı araçlar |
| Oyunun içine kod sokan kaplama | [RunItBack], [SteamInRust] | Hile korumaları yasak sanar. BOHCA'nın "oyuna dokunmaz" sözü değerli |
| Hazır hile programları indirmek | [VEXA] | Bilinmeyen `.exe`, virüs riski |
| "PC'ni hızlandır": öncelik, güç planı, bellek boşaltma | [Kuro], [SquareDeck], [Raspberry X] | Kazancı az, kanıtı zor. Yol haritasında "planlanmadı" |
| DLSS 5'i desteklemeyen oyuna zorla eklemek | [DLSS5 Autopilot] | Oyunu değiştirir, sürekli destek ister |
| Anahtar satan gri siteler | [Hex] | Çalıntı anahtar riski |
| Kendi sunucumuz, hesap, sosyal akış, satılan süsler | [Hydra], [Chez Haruo], [KoiPage] | "Sunucu yok" kuralı |
| Her şeye yapay zekâ | [SquareDeck], [CouchDesk], [LunaBox] | Ücretli anahtar ya da ağır model. Cümleyle arama onsuz yapıldı, K10 da yapılabilir |
| Steam'in içine girip sayfalarını değiştirmek | [Taiga], [Continue?] | Her Steam güncellemesinde bozulur |
| Ana pencerede tarayıcı | [PS5 Launcher] | Kuralımız: arayüz baştan sona yerli |

## Gezilen projeler

**Yakın rakipler:**
[Irori], [Heronite], [Hex], [efxlve], [Kuro], [OpenPlay], [Cove], [Kanso], [Hearth], [Arnav Games],
[Vitra], [CouchDesk], [Hurbex], [Chez Haruo], [VEXA], [Raspberry X], [Playnite].

**Koltuk modu ve el konsolu:**
[PS5 Launcher], [LiftOff], [Mantel], [SquareDeck], [AnyFSE], [Boxshelf], [Kame], [SILO],
[Playnite Fullscreen GPUI], [Selene], [ControlUp], [OpenGamepadUI], [Backlog], [Couchlink], [PartyDeck].

**Mağaza programları ve Linux:**
[Heroic], [Rare], [Legendary], [Lutris], [Arkor], [Omakade], [Cartridges], [SteamInRust], [Taiga],
[Hydra], [Arachnel], [Anime Games Launcher].

**Emülatör ve kendi sunucusu:**
[SimpleLauncher], [Steam ROM Manager], [Pegasus], [Retrom], [Gameyfin], [Playroom].

**Klip, ölçüm, görüntü:**
[RunItBack], [Cut], [Haymaker], [Glint], [EmberDeck], [OmniMeter], [ButterCap], [DLSS5 Autopilot].

**Kayıt, süre, başarım, düzen:**
[Hoard], [SaveState], [Gameplay Time Tracker], [Playnite Achievements], [Continue?], [BAKLOG],
[Repressurizer], [vglist], [LunaBox], [KoiPage], [Atlas], [Gavilya], [Clear].

**Bakıldı, oyunla ilgisi çıkmadı:** [AI Cubby] (açılan dosyaların geçmişi), [Crumpet Market] (uygulama
mağazası).

Şunlardan yeni bir fikir çıkmadı; yaptıkları ya BOHCA'da var ya da başka bir projede daha iyisi
yazılı: [OpenGamepadUI], [Cartridges], [Anime Games Launcher], [Steam ROM Manager], [Retrom],
[Gameyfin], [vglist], [Gameplay Time Tracker], [Clear].

Aramalarda çıkan, adını bilinen programlardan alan ve bir anda çok yıldız toplamış birkaç depo yem
gibi durduğu için açılmadı.

[Irori]: https://github.com/irori-app/irori
[Heronite]: https://github.com/RafaelGoulartB/Heronite
[Hex]: https://github.com/HexArchy/hex-launcher
[efxlve]: https://github.com/efxlve/efxlve_launcher
[Kuro]: https://github.com/kurolauncher/kuro-launcher
[OpenPlay]: https://github.com/Screamycat/OpenPlay
[Cove]: https://github.com/bjoernhar10/Cove-Launcher
[Kanso]: https://github.com/SpheralComa441/Kanso
[Hearth]: https://github.com/koubayashi/Hearth
[Arnav Games]: https://github.com/Arnav-Dugad/arnav-games
[Vitra]: https://github.com/MindlZ/Vitra
[CouchDesk]: https://github.com/pablonolascoo/couchdesk
[Hurbex]: https://github.com/edyxem/Hurbex_Launcher
[Chez Haruo]: https://github.com/Haruo4204/chez-haruo
[VEXA]: https://github.com/CyberRetr0/VEXA-releases
[Raspberry X]: https://github.com/mih7ael/raspberry-x-launcher
[Playnite]: https://github.com/JosefNemec/Playnite
[PS5 Launcher]: https://github.com/arisqz/PS5-GameLauncher
[LiftOff]: https://github.com/PixelateWizard/LiftOff
[Mantel]: https://github.com/jarto666/mantel
[SquareDeck]: https://github.com/tetraguy/SquareDeck
[AnyFSE]: https://github.com/ashpynov/AnyFSE
[Boxshelf]: https://github.com/sassiestrhihno/boxshelf-source
[Kame]: https://github.com/atzski/Kame
[SILO]: https://github.com/antnjhn/SILO
[Playnite Fullscreen GPUI]: https://github.com/Skarian/playnite-fullscreen-gpui
[Selene]: https://github.com/mattxslv/Selene
[ControlUp]: https://github.com/aHuddini/ControlUp
[OpenGamepadUI]: https://github.com/ShadowBlip/OpenGamepadUI
[Backlog]: https://github.com/glidiandev/backlog
[Couchlink]: https://github.com/cranebeaker/couchlink
[PartyDeck]: https://github.com/partydeck/partydeck
[Heroic]: https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher
[Rare]: https://github.com/RareDevs/Rare
[Legendary]: https://github.com/legendary-gl/legendary
[Lutris]: https://github.com/lutris/lutris
[Arkor]: https://github.com/WinTone01/arkor
[Omakade]: https://github.com/btsouth/omakade
[Cartridges]: https://github.com/kra-mo/cartridges
[SteamInRust]: https://github.com/madonchik123/SteamInRust
[Taiga]: https://github.com/GabrielTaiga/Taiga-Launcher-for-Steam
[Hydra]: https://github.com/hydralauncher/hydra
[Arachnel]: https://github.com/BadKiko/Arachnel
[Anime Games Launcher]: https://github.com/an-anime-team/anime-games-launcher
[SimpleLauncher]: https://github.com/purelogiccode/SimpleLauncher
[Steam ROM Manager]: https://github.com/SteamGridDB/steam-rom-manager
[Pegasus]: https://github.com/mmatyas/pegasus-frontend
[Retrom]: https://github.com/JMBeresford/retrom
[Gameyfin]: https://github.com/gameyfin/gameyfin
[Playroom]: https://github.com/HexGuardSec/playroom-selfhosted
[RunItBack]: https://github.com/skidium/runitback
[Cut]: https://github.com/00faithlss/Cut
[Haymaker]: https://github.com/crckndev/haymaker
[Glint]: https://github.com/bps2414/glint
[EmberDeck]: https://github.com/morty8170/EmberDeck
[OmniMeter]: https://github.com/rahulpxl6/OmniMeter
[ButterCap]: https://github.com/soyjxck/buttercap
[DLSS5 Autopilot]: https://github.com/Kizzuwatnaa/DLSS5-Autopilot
[Hoard]: https://github.com/rleeon/hoard
[SaveState]: https://github.com/Matteo842/SaveState
[Gameplay Time Tracker]: https://github.com/GameplayTimeTracker/gtt-desktop
[Playnite Achievements]: https://github.com/justin-delano/PlayniteAchievements
[Continue?]: https://github.com/Alexsander720/continue
[BAKLOG]: https://github.com/Ogrods/BAKLOG
[Repressurizer]: https://github.com/Crimsab/Repressurizer
[vglist]: https://github.com/connorshea/vglist
[LunaBox]: https://github.com/Saramanda9988/LunaBox
[KoiPage]: https://github.com/morilove37/KoiPage
[Atlas]: https://github.com/gab8mar/Atlas-Launcher
[Gavilya]: https://github.com/Leo-Corporation/Gavilya
[Clear]: https://github.com/adithyasource/clear
[AI Cubby]: https://github.com/miragecoa/AI-Cubby
[Crumpet Market]: https://github.com/OnCrumpet/Crumpet-Market
