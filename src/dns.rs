use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const DOMAINS: &[&str] = &[
    "discord.com",
    "discordapp.com",
    "discordapp.net",
    "discord.gg",
    "discordcdn.com",
    "discord.media",
    "discordstatus.com",
    "discordsays.com",
];

pub fn is_discord(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    DOMAINS.iter().any(|domain| {
        host == *domain
            || host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

#[derive(Clone)]
pub struct Resolver {
    client: reqwest::Client,
    cache: Arc<Mutex<HashMap<String, CachedAnswer>>>,
}

struct CachedAnswer {
    expires: Instant,
    addresses: Vec<IpAddr>,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(rename = "Status")]
    status: u32,
    #[serde(rename = "Answer", default)]
    answers: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: u16,
    #[serde(rename = "TTL")]
    ttl: u32,
    data: String,
}

impl Resolver {
    #[cfg(test)]
    pub fn seed(&self, host: &str, ips: Vec<IpAddr>) {
        self.cache.lock().unwrap().insert(
            host.to_string(),
            CachedAnswer {
                expires: Instant::now() + Duration::from_secs(60),
                addresses: ips,
            },
        );
    }
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .no_proxy()
                .https_only(true)
                .timeout(Duration::from_secs(4))
                .build()?,
            cache: Arc::default(),
        })
    }

    pub async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>> {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        ensure!(is_discord(&host), "DoH kapsamı dışındaki alan adı: {host}");
        ensure!(
            host.len() <= 253
                && host
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-'),
            "Geçersiz alan adı."
        );
        {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(answer) = cache.get(&host)
                && answer.expires > Instant::now()
            {
                return Ok(answer.addresses.clone());
            }
        }
        let mut errors = Vec::new();
        for endpoint in ["https://1.1.1.1/dns-query", "https://1.0.0.1/dns-query"] {
            match self.query(endpoint, &host).await {
                Ok((addresses, ttl)) => {
                    let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
                    if cache.len() >= 256 {
                        cache.retain(|_, answer| answer.expires > Instant::now());
                    }
                    if cache.len() >= 256
                        && let Some(key) = cache.keys().next().cloned()
                    {
                        cache.remove(&key);
                    }
                    cache.insert(
                        host.clone(),
                        CachedAnswer {
                            expires: Instant::now() + Duration::from_secs(ttl.min(300) as u64),
                            addresses: addresses.clone(),
                        },
                    );
                    return Ok(addresses);
                }
                Err(error) => errors.push(format!("{endpoint}: {error:#}")),
            }
        }
        bail!(
            "{host} için uygulamaya özel DoH çözümlemesi başarısız. {}",
            errors.join("; ")
        )
    }

    async fn query(&self, endpoint: &str, host: &str) -> Result<(Vec<IpAddr>, u32)> {
        let mut response = self
            .client
            .get(endpoint)
            .header("accept", "application/dns-json")
            .query(&[("name", host), ("type", "A")])
            .send()
            .await?
            .error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= 65_536,
                "DoH yanıtı fazla büyük."
            );
            bytes.extend_from_slice(&chunk);
        }
        parse_answer(&bytes).context("DoH yanıtı geçersiz.")
    }
}

fn parse_answer(bytes: &[u8]) -> Result<(Vec<IpAddr>, u32)> {
    let answer: Answer = serde_json::from_slice(bytes)?;
    ensure!(answer.status == 0, "DNS yanıt kodu: {}", answer.status);
    let mut addresses = Vec::new();
    let mut ttl = 300;
    for record in answer.answers {
        if record.kind != 1 {
            continue;
        }
        let Ok(ip) = record.data.parse::<Ipv4Addr>() else {
            continue;
        };
        ensure!(
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_unspecified()
                && !ip.is_link_local()
                && !ip.is_multicast()
                && !ip.is_broadcast(),
            "DoH yanıtında geçersiz Discord adresi: {ip}"
        );
        if !addresses.contains(&IpAddr::V4(ip)) {
            addresses.push(IpAddr::V4(ip));
        }
        ttl = ttl.min(record.ttl);
    }
    ensure!(
        !addresses.is_empty(),
        "DoH yanıtında kullanılabilir IPv4 adresi yok."
    );
    Ok((addresses, ttl))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_discord_suffixes_are_accepted() {
        for host in [
            "discord.com",
            "UPDATES.DISCORD.COM",
            "stable.dl2.discordapp.net",
            "gateway.discord.gg.",
        ] {
            assert!(is_discord(host));
        }
        for host in [
            "evildiscord.com",
            "discord.com.evil.test",
            "discord.com@evil.test",
            "example.com",
            "",
        ] {
            assert!(!is_discord(host));
        }
    }
    #[test]
    fn dns_answers_require_success_and_public_a_records() {
        let (ips, ttl) = parse_answer(br#"{"Status":0,"Answer":[{"type":5,"TTL":20,"data":"alias.discord.com"},{"type":1,"TTL":40,"data":"162.159.136.232"}]}"#).unwrap();
        assert_eq!(ips, vec!["162.159.136.232".parse::<IpAddr>().unwrap()]);
        assert_eq!(ttl, 40);
        for response in [
            br#"{"Status":3}"#.as_slice(),
            br#"{"Status":0,"Answer":[{"type":1,"TTL":1,"data":"127.0.0.1"}]}"#,
            br#"{"Status":0,"Answer":[]}"#,
        ] {
            assert!(parse_answer(response).is_err());
        }
    }
}
