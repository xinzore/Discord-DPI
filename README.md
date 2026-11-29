# Discord DPI
![Discord-DPI](https://github.com/xinzore/Discord-DPI/blob/main/Ekran%20g%C3%B6r%C3%BCnt%C3%BCs%C3%BC%202026-11-29%20110758.png)
## 59 MB ram kullanımı
![Discord-DPI](https://github.com/xinzore/Discord-DPI/blob/main/Ekran%20g%C3%B6r%C3%BCnt%C3%BCs%C3%BC%202026-11-29%20160105.png)
Windows 10/11 **x64** için küçük, Türkçe bir Rust masaüstü arayüzü. [ByeDPI](https://github.com/hufrea/byedpi) ile [ProxiFyre](https://github.com/wiresock/proxifyre) bileşenlerini yönetir. Discord'un kurulu uygulama ve güncelleyici süreçlerini TCP/UDP üzerinden yerel SOCKS5 proxy'ye yönlendirir.

**0.2.0:** Sistem tepsisi, kalıcı ayarlar, sadeleştirilmiş Başlangıç / Ayarlar / Tanılama ekranları ve Windows kurulum paketi eklendi. Varsayılan **Uyumluluk (Split 5)** profili ve çalışan ağ parametreleri korunur. Kullanıcı, 0.1.3 sürümünde Superonline bağlantısında Discord erişimini ve sesli görüşmeyi doğruladı. Yeni tepsi ve kurulum davranışlarının Windows kabul kontrolü aşağıdadır.

## Kurulum ve kullanım

1. Ana dağıtım **`discord-dpi-0.2.0-windows-x64-setup.exe`** dosyasıdır. Windows izniyle varsayılan olarak `Program Files\Discord DPI` altına kurulur; Başlat menüsü kısayolu ve Windows Uygulamalar listesinde kaldırma seçeneği oluşturulur. Masaüstü kısayolu isteğe bağlıdır. Kurucu uygulamayı yönetici olarak başlatmaz; kurulum bitince Başlat menüsünden aç.
2. ZIP seçeneğinde arşivi bir klasöre açıp `discord-dpi.exe` dosyasını normal kullanıcı olarak çalıştır. ZIP kullanımı da ilk kullanımda sürücü kurulumu gerektirir. Başlangıçta açılmayı etkinleştirdiysen bu klasörü sabit tut.
3. Yeni bilgisayarda **İlk kurulum → Bileşenleri hazırla** ile ByeDPI 0.17.3 ve ProxiFyre 2.7.0 resmi arşivleri indirilir ve sabit SHA-256 değerleri doğrulanır. **Sürücüyü kur** ile resmi ProxiFyre x64 kurucusunu tamamla. Kurucu Windows Packet Filter ve gerekli Visual C++ çalışma zamanını gerektiğinde yükler; .NET Framework 4.7.2+ gerekir. Yeniden başlatma istenirse tamamla. ProxiFyre'nin ayrı arayüzünde yönlendirme başlatma.
4. Discord'dan sistem tepsisi üzerinden tamamen çık. Ana ekranda **Başlat** düğmesine bas. Varsayılan profil **Uyumluluk (Split 5)**; kanal ve özel kurulum klasörü **Ayarlar** bölümündedir. Ağ bileşenleri ve sürücü zaten kuruluysa ilk kurulum adımları ana ekranda görünmez.
5. Yerel TCP/UDP, Discord API, gerçek güncelleme manifesti ve CDN testleri çalışır. API ve en az bir TLS denemesi geçerse, **Başlatınca Discord'u da aç** tercihi açıksa Discord açılır. Güncelleme denemelerinin ikisi de başarısızsa motorlar açık kalır; Tanılama ayrıntıları gösterir ve Discord otomatik açılmaz. **Yönlendirme açık** ile **Son bağlantı testi** ayrı durumlardır.
6. **X** varsayılan olarak pencereyi sistem tepsisine gizler; bağlantı devam eder. Simgeye sol tıklayarak pencereyi açabilirsin. Sağ tık menüsünde Aç, Başlat/Durdur, Discord'u aç ve **Çıkış ve bağlantıyı kes** bulunur. Uygulamayı ikinci kez çalıştırmak mevcut pencereyi açar. Tepsi oluşturulamazsa X normal çıkış yapar.
7. **Durdur** yönlendirmeyi bitirir ve uygulamayı açık tutar. **Çıkış** bu uygulamanın başlattığı ağ süreçlerini kapatır; sürücü kurulu kalır. X davranışı Ayarlar'dan değiştirilebilir.

### Ayarlar ve dosyalar

Profil, Discord sürümü/klasörü, pencere boyutu/konumu ve kullanım tercihleri `%LOCALAPPDATA%\DiscordDPI\settings.json` içinde saklanır. Dosya geçersizse eski içerik ayrı bir `.invalid-…json` dosyasında korunur ve hata gösterilir. Ayarlar geçici dosya üzerinden değiştirilir.

**Windows ile aç** ve **Uygulama açılınca yönlendirmeyi başlat** varsayılan olarak kapalıdır. Windows ile açılma, mevcut kullanıcının `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\DiscordDPI` girdisini kullanır; yönetici izni gerekmez. **Windows ile açılırken tepside başlat** ayrıca seçilebilir. Otomatik yönlendirme için Discord kapalı olmalıdır; uygulama açık Discord'u zorla kapatmaz.

Program Files içindeki ana uygulama günlük kullanımda yazılmaz. Motorlar, yapılandırmaları, günlükler ve ayarlar kullanıcıya ait AppData altındadır. Pencere gizliyken sürekli arayüz yenilemesi yapılmaz; arka plan motorlarının durumu izlenmeye devam eder.

### Güncelleme ve kaldırma

0.1.x'ten geçerken eski uygulamayı **Durdur** ile kapat ve Discord'dan tamamen çık. Yeni Setup veya ZIP sürümünü aç. Aynı ağ bileşenleri kullanıldığı için çalışan sürücüyü tekrar kurmak gerekmez. 0.2.x sürümlerinde tam çıkış için tepsi menüsünü veya pencerenin altındaki **Çıkış** düğmesini kullan.

Kurulumlu uygulama Windows Ayarları → Uygulamalar → Discord DPI üzerinden kaldırılır. Kurucu/kaldırıcı açık uygulama varken devam etmez. Kaldırma kullanıcı ayarlarını ve paylaşılan ProxiFyre / Windows Packet Filter kurulumlarını korur; bu kurulumun otomatik başlangıç girdisi mevcut kullanıcıdan ve yüklü kullanıcı kayıt kovanlarından temizlenir. Başka hesapların oturumu kapalıysa o hesaptaki başlangıç tercihini kaldırmadan önce kapat. ZIP sürümünü silmeden önce **Windows ile aç** tercihini kapat.

## Strateji seçimi

Superonline denemesinde **Uyumluluk (Split 5)** ile başla. Strateji değiştirmeden önce **Durdur** → Discord'dan tamamen çık adımlarını uygula. Türk Telekom mobil bağlantısında önceki **Dengeli** seçeneği de kullanılabilir. Aynı konum 1 ayarının Android ve Windows'ta aynı sonucu vermesi beklenmemelidir; TLS istemcisi, işletim sistemi ve ağ davranışı farklı olabilir.

| Seçenek | ByeDPI parametreleri | Ek TLS kaydı bölmesi |
| --- | --- | --- |
| Uyumluluk (Split 5), varsayılan | `--split 5 --wait-send --await-int 3` | Kapalı |
| Split (1) | `--split 1` | Kapalı |
| Out-of-band (1) | `--oob 1 --oob-data a` | Kapalı |
| Dengeli | `--split 1 --disorder 3+s --mod-http=h,d --auto=torst --tlsrec 1+s` | Açık |
| Split + TLS kaydı | `--split 1 --tlsrec 1+s` | Açık |
| Alternatif sıralama | `--disorder 1 --auto=torst --tlsrec 1+s` | Açık |

İki operatörü karşılaştırırken yalnızca test edilen bağlantı etkin olsun: Superonline testinde USB internet paylaşımını kapat; mobil testte bilgisayarın diğer internet bağlantısını ayır. İki bağdaştırıcı da bağlıyken Windows farklı bağlantılar için farklı yollar seçebilir.

## Kapsam

```text
Discord\Update.exe ─┐
Discord\app-*\*.exe ┴─ ProxiFyre / Windows Packet Filter ─ Rust SOCKS5 köprüsü ─ ByeDPI ─ İnternet
                          yalnızca Discord klasörü             TCP + UDP
Diğer uygulamalar ───────────────── normal ağ yolu
```

Yalnızca seçilen Discord kurulum klasörü için bir ProxiFyre kuralı üretilir. Klasörün sonundaki `\`, `DiscordBackup` gibi komşu klasörlerin yanlış eşleşmesini önler. Yeni `app-*` sürümleri ve kurulu `Update.exe` aynı kuralda kalır. Windows sistem proxy'si, adaptör DNS ayarı, hosts dosyası, Discord kısayolları değiştirilmez. Uygulamanın kendi otomatik başlangıç kaydı yalnızca Ayarlar'daki tercih ile yönetilir. Ortak `Update.exe` süreç adı için genel bir kural eklenmez.

Bu uygulama başka bir ProxiFyre motoru çalışıyorsa başlatmayı reddeder. Başka yazılımların servislerini durdurmaz veya kaldırmaz. İlk kurulumdaki resmi ProxiFyre kurucusu kendi servisini kaydeder; uygulamamız bunu kullanmaz. Kendi Windows başlangıcı varsayılan olarak kapalıdır.

Rust SOCKS5 köprüsü UDP hedef değişikliklerini destekler: ByeDPI 0.17.3 bir UDP oturumunu ilk hedefe bağladığı için, aynı ProxiFyre oturumundaki farklı hedeflere ayrı ByeDPI UDP oturumları açılır. Bu, örneğin ses bağlantısı kurulurken farklı sunucu adaylarına gönderilen paketlerin yanlış hedefe gitmesini önler. TCP bağlantıları aynı köprüden ByeDPI'ye iletilir. Her iki yerel dinleyici yalnızca `127.0.0.1` üzerinde açılır.

Discord'a ait SOCKS alan adı istekleri, Cloudflare'ın sabit IP'li HTTPS uçlarından (`1.1.1.1`, gerektiğinde `1.0.0.1`) çözülür; böylece çözümleyicinin kendisi için sistem DNS'ine ihtiyaç duyulmaz. IP hedefli 443 bağlantılarında köprü önce yerel tüneli kabul eder, TLS ClientHello içindeki açık SNI alanını okur ve yalnızca bilinen Discord alan adları için hedefi DoH sonucu ile değiştirir. TLS ClientHello baytları aynen iletilir; sertifika yüklenmez ve TLS şifrelemesi açılmaz. Alan adı bilgisi önbellekte DNS TTL'sini aşmadan en fazla 300 saniye tutulur.

## Bilinen sınırlar ve doğrulama

- **DNS:** ProxiFyre'nin sistem genelindeki DNS proxy politikası kapalıdır (`dns.mode = Direct`). DoH düzeltmesi yalnızca bu köprüye gelen Discord bağlantıları için uygulanır. Windows DNS'i NXDOMAIN döndürür ve istemci hiç bağlantı açmazsa, açık SNI bulunmazsa (ör. ECH) veya trafik TLS dışındaysa bu yöntem yeterli olmayabilir. UDP paketlerindeki sayısal hedefler SNI taşımaz ve DNS düzeltmesi uygulanmaz. DoH uçlarına erişim de gereklidir. [ProxiFyre DNS açıklaması](https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/configuration.md#dns-routing).
- **Süreç kapsamı:** ProxiFyre `--allow-not-admin` ile standart kullanıcı modunda çalışır. Yönetici olarak çalıştırılmış, korumalı veya sahibi bulunamayan süreçler doğrudan gidebilir. Discord'u normal kullanıcı olarak çalıştır. İndirilen ilk Discord kurucusu veya kurulum klasörü dışından çalışan bir yardımcı süreç kapsama girmez. [Resmi açıklama](https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/configuration.md#optional-unelevated-console-mode).
- **UDP ve engel türü:** UDP paketlerini SOCKS5 üzerinden taşımak, her operatörde ses/görüntü engelinin aşılacağını garanti etmez. ByeDPI yerel bir DPI aracıdır; çıkış IP'sini değiştiren uzak VPN değildir. ProxiFyre'nin parçalanmış IPv6 UDP paketleri gibi [ek sınırlamaları](https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/configuration.md#protocols-and-address-families) vardır. Bu bir sızıntı önleme aracı değildir.
- **Testlerin anlamı:** Yerel TCP/UDP yankı testi gerçek ByeDPI SOCKS5 bağlantıları ve UDP hedef değişikliklerini denetler. Güncelleme testi seçilen Discord kanalının gerçek `distributions/app/manifests/latest` JSON'unu ve belirtilen CDN'den 64 KiB veriyi normal TLS ve TLS 1.2 ile okur; büyük paketin tamamı indirilmez veya çalıştırılmaz. API + iki güncelleme denemesi geçerse "Son bağlantı testi başarılı"; API + tek güncelleme denemesi geçerse "Son bağlantı testi kısmen başarılı" gösterilir. Bunlar gerçek Discord güncellemesinin/sesli görüşmesinin tamamlandığını kanıtlamaz. Günlükte "Uygulama TLS isteği köprüde görüldü (IP/SNI)" satırları gerçek IP hedefli akışları ayırt etmeye yardım eder; bir akışın görülmesi güncellemenin tamamlandığı anlamına gelmez.
- **Platform:** Linux'ta arayüz incelenebilir ve testler çalıştırılabilir. Windows yönlendirme işlevleri devre dışıdır. ARM64 ve 32 bit paket yoktur. Gerçek Windows üzerinde sürücü, Discord güncellemesi, ses/görüntü ve diğer uygulamalardaki trafik ayrıca doğrulanmalıdır. Anti-cheat uyumluluğu için garanti verilmez.

## Derleme

Windows'ta Rust stable (1.88+), Visual Studio C++ Build Tools ve [NSIS 3.11+](https://nsis.sourceforge.io/) ile:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-windows.ps1
```

Çıktılar: `dist\discord-dpi-0.2.0-windows-x64-setup.exe`, `dist\discord-dpi-0.2.0-windows-x64.zip` ve `dist\discord-dpi-0.2.0-SHA256SUMS.txt`. Ayrıca sürümsüz Setup/ZIP kopyaları oluşturulur. Yalnızca ZIP üretmek için `-SkipInstaller`, farklı NSIS konumu için `-NsisCompiler C:\…\makensis.exe` kullanılabilir. Son kullanıcıda Rust veya WebView2 gerekmez. Ağ bileşenleri ilk kullanımda ayrıca indirilir.

Linux'ta MinGW-w64 araç zinciriyle çapraz derleme ve yerel NSIS ile paketleme:

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu
python3 scripts/package-windows.py --exe target/x86_64-pc-windows-gnu/release/discord-dpi.exe
```

Bu yardımcı Python 3.11+ gerektirir. Windows CI biçim, test, Clippy, MSVC derlemesi ve Setup/ZIP paketlemesini çalıştırır.

Geliştirme ve test:

```sh
cargo run --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Resmi Windows arşivlerini indirip SHA-256 değerlerini doğrulayan isteğe bağlı test:

```sh
cargo test --locked official_windows_payloads -- --ignored
```

Yerel işletim sistemine ait ByeDPI ikilisiyle altı stratejide gerçek TCP/UDP yankı testi:

```sh
DISCORD_DPI_TEST_BYEDPI=/absolute/path/to/ciadpi cargo test --locked real_byedpi -- --ignored
```

Canlı Discord API/manifest/CDN testi; hem SOCKS alan adı hem de kasıtlı yanlış IP ile başlatılan TLS/SNI bağlantılarını normal TLS ve TLS 1.2 ile denetler. Varsayılan canlı test Uyumluluk (Split 5) kullanır; `DISCORD_DPI_TEST_PROFILE=header`, `split`, `oob`, `balanced`, `split-tls` veya `disorder` ile yöntem seçilebilir. `DISCORD_DPI_REQUIRE_FULL_TLS=1`, kısmi sonucu test başarısı olarak kabul etmez:

```sh
DISCORD_DPI_TEST_BYEDPI=/absolute/path/to/ciadpi DISCORD_DPI_REQUIRE_FULL_TLS=1 cargo test --locked real_discord_https -- --ignored
```

Canlı test sonuçları mevcut ağdaki erişime bağlıdır. TLS 1.2 veya CDN erişimi kısmen başarısız olabilir; bu yüzden kısmi sonuç tam başarı olarak gösterilmez. 0.1.3 sürümünde kullanıcı Superonline üzerinde Windows Discord erişimini ve sesli görüşmeyi doğruladı; bu sonuç diğer ağlar için otomatik doğrulama sayılmaz.

**Tanılama → Günlük → Kopyala** seçilen stratejiyi, TLS/CDN test sonuçlarını ve çalışma sırasında köprüye gelen yeni hedefleri içerir. **Dosyaları aç** ile `%LOCALAPPDATA%\DiscordDPI\bridge.log` dosyasına ulaşılır. Günlük hedef alan adlarını/IP'leri ve bağlantı hatalarını içerir; TLS içerikleri ve mesajlar kaydedilmez. Her bağlantı oturumunda yenilenir ve dosyaya yazma 2 MiB ile sınırlıdır.

## Windows kabul kontrolü (0.2.0)

1. Eski sürümden tamamen çıkıp Setup'ı çalıştır; Program Files konumunu, Başlat menüsünü ve Uygulamalar listesini kontrol et. Mevcut sürücüyle Başlat ve Discord ses görüşmesini dene.
2. Görüşme sırasında X'e bas: pencere kaybolmalı, görüşme sürmeli. Tepsi simgesinden Aç, Durdur ve tekrar Başlat işlemlerini dene. EXE'yi ikinci kez çalıştırınca mevcut pencere açılmalı.
3. Tepsi menüsünden Çıkış seç: GUI, ByeDPI ve yönettiği ProxiFyre kapanmalı. Devam eden test sırasında çıkış da temizlenmeli.
4. Profil ve pencere boyutunu değiştirip kapat/aç; tercihler korunmalı. Windows ile aç, otomatik yönlendirme ve tepside açılma seçeneklerini ayrı ayrı dene; başlangıçta kapalı olduklarını kontrol et.
5. Uygulama açıkken Setup/kaldırma engellenmeli. Tam çıkıştan sonra yeniden kurulum ve kaldırma çalışmalı; kullanıcı ayarları ile paylaşılan sürücü korunmalı. Sonra ZIP sürümü aynı ayarlarla açılabilmeli.

## Lisans

Rust arayüzü MIT. ByeDPI MIT, ProxiFyre AGPL-3.0 lisanslı ayrı programlardır. Sürüm ve kaynak bağlantıları [THIRD_PARTY.md](THIRD_PARTY.md) dosyasındadır.
