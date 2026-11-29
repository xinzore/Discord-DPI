# Ayrı ağ bileşenleri

Uygulama bu projelerin değiştirilmemiş resmi ikililerini ilk kullanımda indirir; ağ bileşenlerini Rust ikilisine bağlamaz. Kaynakları ve lisansları:

| Bileşen | Sabit sürüm | Lisans | Kaynak |
| --- | --- | --- | --- |
| ByeDPI | 0.17.3 | MIT | https://github.com/hufrea/byedpi/tree/v0.17.3 |
| ProxiFyre | 2.7.0 | AGPL-3.0 | https://github.com/wiresock/proxifyre/tree/v2.7.0 |

Resmi ProxiFyre kurucusu gerektiğinde Windows Packet Filter ve Microsoft Visual C++ Runtime yükler. Bunların lisansları ve gereksinimleri kendi kurucularında bulunur: https://github.com/wiresock/proxifyre/blob/v2.7.0/docs/installer.md

Bu proje Discord Inc. ile ilişkili değildir.

## Masaüstü ve paketleme

Rust ikilisine eklenen Windows yardımcıları: [tray-icon 0.24](https://github.com/tauri-apps/tray-icon) ve [muda](https://github.com/tauri-apps/muda) (MIT veya Apache-2.0), [winreg 0.55](https://github.com/gentoo90/winreg-rs) (MIT), [winresource](https://github.com/BenjaminRi/winresource) (MIT). Kesin bağımlılık sürümleri `Cargo.lock` içinde sabittir. Önceki eframe, reqwest ve diğer Rust bağımlılıkları korunur.

Setup, [NSIS](https://nsis.sourceforge.io/) ile oluşturulur. NSIS kendi lisans koşulları altında kullanılan bir derleme aracıdır; ağ bileşenlerinin lisansını değiştirmez. Uygulama simgesi bu proje için kodla çizilmiş bağlantı sembolüdür.
