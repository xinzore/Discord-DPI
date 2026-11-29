# Discord DPI

Windows 10/11 **x64** için küçük, Türkçe bir Rust masaüstü arayüzü. [ByeDPI](https://github.com/hufrea/byedpi) ile [ProxiFyre](https://github.com/wiresock/proxifyre) bileşenlerini yönetir. Discord'un kurulu uygulama ve güncelleyici süreçlerini TCP/UDP üzerinden yerel SOCKS5 proxy'ye yönlendirir.

**0.1.3:** Varsayılan **Uyumluluk (Split 5)** profili, TLS başlığının 5. baytından TCP bölmesi ve 3 ms gönderim bekleme aralığı kullanır. Konum 1 ile TLS 1.2 manifest isteğinin takıldığı geliştirme ortamında, yeni profille hem normal TLS hem TLS 1.2 üzerinden manifest ve CDN'den 64 KiB indirme testleri geçti. ProxiFyre'nin IP hedefli bağlantı biçimi de iki TLS türünde sınandı. Bu sonuçlar gerçek Windows Discord güncellemesinin tamamlandığı anlamına gelmez; Windows üzerindeki son doğrulama ayrıca yapılmalıdır.

Önceki **Split (1)** ve **Out-of-band (1)** seçenekleri korunur. "Split + TLS kaydı", eski "Basit bölme" profilidir. Bağlantı testi gerçek güncelleme manifestini ve CDN indirmesini sınar; kök adresten gelen HTTP 404 başarı sayılmaz.

0.1.0/0.1.1/0.1.2'den geçerken eski uygulamayı **Durdur** ile kapat, Discord'dan tamamen çık ve 0.1.3 paketindeki `discord-dpi.exe` dosyasını aç. ByeDPI/ProxiFyre sürümleri aynı olduğundan sürücü kurulumunu tekrarlaman gerekmez.

0.1.1'de eklenen uygulamaya özel DoH ve TLS/SNI hedef düzeltmesi korunur. Sistem DNS'i ve hosts dosyası değiştirilmez; TLS sertifika denetimi açık kalır.

## Kullanım

1. `discord-dpi.exe` dosyasını normal kullanıcı olarak aç.
2. **Hazırla**: ByeDPI 0.17.3 ve ProxiFyre 2.7.0 resmi GitHub sürümlerinden indirilir. Arşivlerin ve çalıştırılacak dosyaların sabit SHA-256 değerleri doğrulanır.
3. **Sürücü kurulumu**: Resmi ProxiFyre x64 kurucusu açılır. Windows izin penceresini ve kurulum adımlarını tamamla. Kurucu Windows Packet Filter ve Visual C++ çalışma zamanını gerektiğinde yükler; .NET Framework 4.7.2+ gerekir. İstenirse Windows'u yeniden başlat. ProxiFyre'nin ayrıca kurulan arayüzünde yönlendirme başlatma; motorları bu uygulama yönetecek.
4. Discord açıksa sistem tepsisinden **tamamen çık**. Discord / PTB / Canary sürümünü seç. Farklı konuma kurduysan `Update.exe` dosyasını içeren kurulum klasörünü belirt.
5. **Bağlan ve Discord'u aç**. Yerel motorlar, Discord API, gerçek güncelleme manifesti ve CDN indirmesi sınanır. API ve en az bir TLS denemesindeki güncelleme indirmesi geçerse Discord açılır. İki TLS denemesi de geçerse yeşil, yalnız biri geçerse "Kısmi test" ile sarı durum gösterilir. İkisi de başarısızsa motorlar açık kalır; ayrıntılar günlüğe yazılır ve Discord otomatik açılmaz. Bu pencereyi açık tut.
6. Gerekirse **Bağlantıyı test et**. Gerçek ses/görüntü görüşmesini ayrıca Discord içinde dene. Erişim yoksa durdurup başka strateji seç.

**Durdur** ve pencerenin kapatılması, bu uygulamanın başlattığı ProxiFyre ve ByeDPI süreçlerini kapatır. Discord yeni bağlantılar için normal ağı kullanır. Sürücü kurulu kalır. Tam kaldırma için Windows Ayarları → Uygulamalar'dan ProxiFyre ve Windows Packet Filter'ı kaldır; başka bir yazılım aynı sürücüyü kullanıyorsa bunu dikkate al. Uygulamanın dosyaları `%LOCALAPPDATA%\DiscordDPI` altındadır.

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

Yalnızca seçilen Discord kurulum klasörü için bir ProxiFyre kuralı üretilir. Klasörün sonundaki `\`, `DiscordBackup` gibi komşu klasörlerin yanlış eşleşmesini önler. Yeni `app-*` sürümleri ve kurulu `Update.exe` aynı kuralda kalır. Windows sistem proxy'si, adaptör DNS ayarı, hosts dosyası, Discord kısayolları ve otomatik başlangıç kayıtları değiştirilmez. Ortak `Update.exe` süreç adı için genel bir kural eklenmez.

Bu uygulama başka bir ProxiFyre motoru çalışıyorsa başlatmayı reddeder. Başka yazılımların servislerini durdurmaz veya kaldırmaz. İlk kurulumdaki resmi ProxiFyre kurucusu kendi servisini kaydeder; uygulamamız bunu kullanmaz ve otomatik başlatma eklemez.

Rust SOCKS5 köprüsü UDP hedef değişikliklerini destekler: ByeDPI 0.17.3 bir UDP oturumunu ilk hedefe bağladığı için, aynı ProxiFyre oturumundaki farklı hedeflere ayrı ByeDPI UDP oturumları açılır. Bu, örneğin ses bağlantısı kurulurken farklı sunucu adaylarına gönderilen paketlerin yanlış hedefe gitmesini önler. TCP bağlantıları aynı köprüden ByeDPI'ye iletilir. Her iki yerel dinleyici yalnızca `127.0.0.1` üzerinde açılır.

Discord'a ait SOCKS alan adı istekleri, Cloudflare'ın sabit IP'li HTTPS uçlarından (`1.1.1.1`, gerektiğinde `1.0.0.1`) çözülür; böylece çözümleyicinin kendisi için sistem DNS'ine ihtiyaç duyulmaz. IP hedefli 443 bağlantılarında köprü önce yerel tüneli kabul eder, TLS ClientHello içindeki açık SNI alanını okur ve yalnızca bilinen Discord alan adları için hedefi DoH sonucu ile değiştirir. TLS ClientHello baytları aynen iletilir; sertifika yüklenmez ve TLS şifrelemesi açılmaz. Alan adı bilgisi önbellekte DNS TTL'sini aşmadan en fazla 300 saniye tutulur.

## Bilinen sınırlar ve doğrulama

- **DNS:** ProxiFyre'nin sistem genelindeki DNS proxy politikası kapalıdır (`dns.mode = Direct`). DoH düzeltmesi yalnızca bu köprüye gelen Discord bağlantıları için uygulanır. Windows DNS'i NXDOMAIN döndürür ve istemci hiç bağlantı açmazsa, açık SNI bulunmazsa (ör. ECH) veya trafik TLS dışındaysa bu yöntem yeterli olmayabilir. UDP paketlerindeki sayısal hedefler SNI taşımaz ve DNS düzeltmesi uygulanmaz. DoH uçlarına erişim de gereklidir. [ProxiFyre DNS açıklaması](https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/configuration.md#dns-routing).
- **Süreç kapsamı:** ProxiFyre `--allow-not-admin` ile standart kullanıcı modunda çalışır. Yönetici olarak çalıştırılmış, korumalı veya sahibi bulunamayan süreçler doğrudan gidebilir. Discord'u normal kullanıcı olarak çalıştır. İndirilen ilk Discord kurucusu veya kurulum klasörü dışından çalışan bir yardımcı süreç kapsama girmez. [Resmi açıklama](https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/configuration.md#optional-unelevated-console-mode).
- **UDP ve engel türü:** UDP paketlerini SOCKS5 üzerinden taşımak, her operatörde ses/görüntü engelinin aşılacağını garanti etmez. ByeDPI yerel bir DPI aracıdır; çıkış IP'sini değiştiren uzak VPN değildir. ProxiFyre'nin parçalanmış IPv6 UDP paketleri gibi [ek sınırlamaları](https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/configuration.md#protocols-and-address-families) vardır. Bu bir sızıntı önleme aracı değildir.
- **Testlerin anlamı:** Yerel TCP/UDP yankı testi gerçek ByeDPI SOCKS5 bağlantıları ve UDP hedef değişikliklerini denetler. Güncelleme testi seçilen Discord kanalının gerçek `distributions/app/manifests/latest` JSON'unu ve belirtilen CDN'den 64 KiB veriyi normal TLS ve TLS 1.2 ile okur; büyük paketin tamamı indirilmez veya çalıştırılmaz. API + iki güncelleme denemesi geçerse yeşil; API + tek güncelleme denemesi geçerse sarı "Kısmi test" gösterilir. Bunlar gerçek Discord güncellemesinin/sesli görüşmesinin tamamlandığını kanıtlamaz. Günlükte "Uygulama TLS isteği köprüde görüldü (IP/SNI)" satırları gerçek IP hedefli akışları ayırt etmeye yardım eder; bir akışın görülmesi güncellemenin tamamlandığı anlamına gelmez.
- **Platform:** Linux'ta arayüz incelenebilir ve testler çalıştırılabilir. Windows yönlendirme işlevleri devre dışıdır. ARM64 ve 32 bit paket yoktur. Gerçek Windows üzerinde sürücü, Discord güncellemesi, ses/görüntü ve diğer uygulamalardaki trafik ayrıca doğrulanmalıdır. Anti-cheat uyumluluğu için garanti verilmez.

## Derleme

Windows'ta Rust stable (1.88+) ve Visual Studio C++ Build Tools ile:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-windows.ps1
```

Çıktı: `dist\discord-dpi-0.1.3-windows-x64.zip` (ayrıca `discord-dpi-windows-x64.zip` kopyası). Son kullanıcıda Rust veya WebView2 gerekmez. Ağ bileşenleri ilk kullanımda ayrıca indirilir.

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

Canlı test sonuçları mevcut ağdaki erişime bağlıdır. TLS 1.2 veya CDN erişimi kısmen başarısız olabilir; bu yüzden kısmi sonuç tam başarı olarak gösterilmez. Superonline üzerinde gerçek Windows Discord güncelleme/ses akışının çalıştığı henüz doğrulanmış değildir.

**Günlük → Kopyala** seçilen stratejiyi, TLS/CDN test sonuçlarını ve çalışma sırasında köprüye gelen yeni hedefleri içerir. **Dosyaları aç** ile `%LOCALAPPDATA%\DiscordDPI\bridge.log` dosyasına ulaşılır. Günlük hedef alan adlarını/IP'leri ve bağlantı hatalarını içerir; TLS içerikleri ve mesajlar kaydedilmez. Her bağlantı oturumunda yenilenir ve dosyaya yazma 2 MiB ile sınırlıdır.

## Lisans

Rust arayüzü MIT. ByeDPI MIT, ProxiFyre AGPL-3.0 lisanslı ayrı programlardır. Sürüm ve kaynak bağlantıları [THIRD_PARTY.md](THIRD_PARTY.md) dosyasındadır.
# Discord-DPI
