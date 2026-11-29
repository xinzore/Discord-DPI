//! Probe the same manifest/CDN path used by the Windows updater. A 404 from
//! the updater host's root is not evidence that checking/downloading works.
use crate::discord::Channel;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::time::Duration;

const SAMPLE_BYTES: usize = 65_536;

#[derive(Deserialize)]
struct Manifest {
    full: Package,
}
#[derive(Deserialize)]
struct Package {
    url: String,
    package_size: u64,
    package_sha256: String,
}

pub fn manifest_url(channel: Channel) -> String {
    format!(
        "https://updates.discord.com/distributions/app/manifests/latest?channel={}&platform=win&arch=x64",
        channel.release_channel()
    )
}

fn allowed_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(crate::dns::is_discord)
}

fn parse_manifest(bytes: &[u8]) -> Result<Package> {
    let manifest: Manifest = serde_json::from_slice(bytes)
        .context("Güncelleme sunucusu geçerli manifest JSON'u döndürmedi.")?;
    ensure!(
        manifest.full.package_size > 0,
        "Manifestte güncelleme dosyası boyutu geçersiz."
    );
    ensure!(
        manifest.full.package_sha256.len() == 64
            && manifest
                .full
                .package_sha256
                .bytes()
                .all(|c| c.is_ascii_hexdigit()),
        "Manifestte paket SHA-256 alanı geçersiz."
    );
    let url = reqwest::Url::parse(&manifest.full.url)?;
    ensure!(
        allowed_url(&url),
        "Manifestte beklenmeyen güncelleme adresi: {url}"
    );
    Ok(manifest.full)
}

fn client(port: u16, tls12: bool) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .proxy(reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}"))?)
        .user_agent("Discord-Updater/1")
        .http1_only()
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !allowed_url(attempt.url()) {
                attempt.error("Güncelleme testi beklenmeyen yönlendirmeyi reddetti.")
            } else {
                attempt.follow()
            }
        }));
    if tls12 {
        builder = builder.max_tls_version(reqwest::tls::Version::TLS_1_2);
    }
    Ok(builder.build()?)
}

pub struct ProbeReport {
    pub complete: bool,
    pub message: String,
}

pub async fn probe(port: u16, channel: Channel) -> Result<ProbeReport> {
    let (normal, tls12) = tokio::join!(
        probe_tls(port, channel, false),
        probe_tls(port, channel, true)
    );
    summarize(normal, tls12)
}

fn summarize(normal: Result<String>, tls12: Result<String>) -> Result<ProbeReport> {
    match (normal, tls12) {
        (Ok(normal), Ok(tls12)) => Ok(ProbeReport {
            complete: true,
            message: format!(
                "Manifest ve CDN indirmesi geçti. Normal TLS: {normal}; TLS 1.2: {tls12}. Gerçek Discord süreci ayrıca denenmelidir."
            ),
        }),
        (Ok(normal), Err(error)) => Ok(ProbeReport {
            complete: false,
            message: format!(
                "Kısmi güncelleme testi. Normal TLS geçti: {normal}. TLS 1.2 geçmedi: {error:#}. Discord'un kendi bağlantısı ayrıca denenmelidir."
            ),
        }),
        (Err(error), Ok(tls12)) => Ok(ProbeReport {
            complete: false,
            message: format!(
                "Kısmi güncelleme testi. TLS 1.2 geçti: {tls12}. Normal TLS geçmedi: {error:#}. Discord'un kendi bağlantısı ayrıca denenmelidir."
            ),
        }),
        (Err(normal), Err(tls12)) => bail!(
            "Manifest/CDN indirmesi iki TLS denemesinde de başarısız. Normal TLS: {normal:#}; TLS 1.2: {tls12:#}"
        ),
    }
}

async fn probe_tls(port: u16, channel: Channel, tls12: bool) -> Result<String> {
    tokio::time::timeout(Duration::from_secs(35), async {
        let client = client(port, tls12)?;
        let mut response = client
            .get(manifest_url(channel))
            .header("accept", "application/json")
            .send()
            .await
            .context("Güncelleme manifesti bağlantısı kurulamadı.")?
            .error_for_status()
            .context("Güncelleme manifesti HTTP hatası döndürdü.")?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= 1024 * 1024,
                "Güncelleme manifesti fazla büyük."
            );
            bytes.extend_from_slice(&chunk);
        }
        let package = parse_manifest(&bytes)?;
        let sample = package.package_size.min(SAMPLE_BYTES as u64) as usize;
        let mut response = client
            .get(&package.url)
            .header("Range", format!("bytes=0-{}", sample - 1))
            .header("accept-encoding", "identity")
            .send()
            .await
            .with_context(|| format!("CDN indirmesi başlatılamadı: {}", package.url))?;
        ensure!(
            response.status() == reqwest::StatusCode::OK
                || response.status() == reqwest::StatusCode::PARTIAL_CONTENT,
            "CDN HTTP {} döndürdü: {}",
            response.status(),
            package.url
        );
        if let Some(content_type) = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|h| h.to_str().ok())
        {
            ensure!(
                !content_type.to_ascii_lowercase().starts_with("text/")
                    && !content_type.to_ascii_lowercase().contains("json"),
                "CDN dosya yerine {content_type} döndürdü."
            );
        }
        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            let range = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|h| h.to_str().ok())
                .unwrap_or_default();
            ensure!(
                valid_range(range, sample, package.package_size),
                "CDN Content-Range yanıtı beklenen dosyayla uyuşmuyor: {range}"
            );
        }
        let mut received = 0;
        while received < sample {
            let Some(chunk) = response.chunk().await? else {
                break;
            };
            received += chunk.len().min(sample - received);
        }
        ensure!(
            received == sample,
            "CDN indirmesi erken kesildi: {received}/{sample} bayt."
        );
        let host = reqwest::Url::parse(&package.url)?
            .host_str()
            .unwrap_or_default()
            .to_owned();
        Ok(format!("{host} üzerinden {received} bayt alındı"))
    })
    .await
    .context("Güncelleme manifest/CDN testi 35 saniyede tamamlanamadı.")?
}

fn valid_range(value: &str, sample: usize, total: u64) -> bool {
    let Some(value) = value.strip_prefix("bytes ") else {
        return false;
    };
    let Some((range, size)) = value.split_once('/') else {
        return false;
    };
    let Some((start, end)) = range.split_once('-') else {
        return false;
    };
    start.parse::<u64>().ok() == Some(0)
        && end.parse::<u64>().ok() == Some(sample as u64 - 1)
        && size.parse::<u64>().ok() == Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_success_is_distinct_from_complete_success_or_total_failure() {
        let complete = summarize(Ok("downloaded".into()), Ok("downloaded".into())).unwrap();
        assert!(complete.complete);
        let partial = summarize(Ok("downloaded".into()), Err(anyhow::anyhow!("timeout"))).unwrap();
        assert!(!partial.complete && partial.message.contains("TLS 1.2 geçmedi"));
        assert!(
            summarize(
                Err(anyhow::anyhow!("CDN EOF")),
                Err(anyhow::anyhow!("timeout"))
            )
            .is_err()
        );
    }
    #[test]
    fn manifest_requires_real_package_metadata_and_discord_https_url() {
        let make = |url: &str| {
            serde_json::to_vec(&serde_json::json!({"full":{"url":url,"package_size":100000,"package_sha256":"a".repeat(64)}})).unwrap()
        };
        assert!(
            parse_manifest(&make(
                "https://stable.dl2.discordapp.net/distro/app/full.distro"
            ))
            .is_ok()
        );
        for url in [
            "http://stable.dl2.discordapp.net/file",
            "https://discordapp.net.evil.test/file",
            "https://user:pass@cdn.discordapp.com/file",
            "https://cdn.discordapp.com:8443/file",
        ] {
            assert!(parse_manifest(&make(url)).is_err());
        }
        for bytes in [b"<html>Not Found</html>".as_slice(), br#"{"message":"404"}"#, br#"{"full":{"url":"https://cdn.discordapp.com/file","package_size":0,"package_sha256":"x"}}"#] { assert!(parse_manifest(bytes).is_err()); }
    }
    #[test]
    fn truncated_or_wrong_cdn_range_is_not_success() {
        assert!(valid_range("bytes 0-65535/119417077", 65536, 119417077));
        for value in [
            "bytes 1-65536/119417077",
            "bytes 0-255/119417077",
            "bytes 0-65535/*",
            "bytes 0-65535/999999",
            "",
        ] {
            assert!(!valid_range(value, 65536, 119417077));
        }
    }
    #[test]
    fn manifest_tracks_the_selected_discord_channel() {
        for channel in Channel::ALL {
            assert!(
                manifest_url(channel).contains(&format!("channel={}&", channel.release_channel()))
            );
        }
    }
}
