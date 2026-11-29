use crate::{
    dependencies::Paths,
    discord::{self, Channel},
    platform::{self, ManagedChild},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    time::{sleep, timeout},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    #[default]
    HeaderSplit,
    PlainSplit,
    OutOfBand,
    Balanced,
    Split,
    Disorder,
}

impl Profile {
    pub const ALL: [Self; 6] = [
        Self::HeaderSplit,
        Self::PlainSplit,
        Self::OutOfBand,
        Self::Balanced,
        Self::Split,
        Self::Disorder,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::HeaderSplit => "Uyumluluk (Split 5)",
            Self::PlainSplit => "Split (1)",
            Self::OutOfBand => "Out-of-band (1)",
            Self::Balanced => "Dengeli",
            Self::Split => "Split + TLS kaydı",
            Self::Disorder => "Alternatif sıralama",
        }
    }
    fn args(self) -> Vec<String> {
        let args: &[&str] = match self {
            Self::HeaderSplit => &["--split", "5", "--wait-send", "--await-int", "3"],
            Self::PlainSplit => &["--split", "1"],
            Self::OutOfBand => &["--oob", "1", "--oob-data", "a"],
            Self::Balanced => &[
                "--split",
                "1",
                "--disorder",
                "3+s",
                "--mod-http=h,d",
                "--auto=torst",
                "--tlsrec",
                "1+s",
            ],
            Self::Split => &["--split", "1", "--tlsrec", "1+s"],
            Self::Disorder => &["--disorder", "1", "--auto=torst", "--tlsrec", "1+s"],
        };
        args.iter().map(|s| (*s).into()).collect()
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::HeaderSplit => "TLS başlığından bölme, konum 5; gönderim bekleme aralığı 3 ms.",
            Self::PlainSplit => "Split, konum 1. Ek TLS kaydı bölmesi kapalı.",
            Self::OutOfBand => "Out-of-band, konum 1 ve OOB verisi a. Ek TLS kaydı bölmesi kapalı.",
            Self::Balanced => "Önceki Dengeli profil; TCP/TLS bölme ve alternatif sıralama.",
            Self::Split => "Önceki Basit bölme profili; TCP ve TLS kaydını birlikte böler.",
            Self::Disorder => "Alternatif paket sıralaması ve TLS kaydı bölmesi.",
        }
    }

    pub fn command_line(self) -> String {
        self.args().join(" ")
    }
}

pub struct Session {
    // Stop the redirector before stopping its upstream proxy.
    proxifyre: ManagedChild,
    bridge: crate::bridge::Bridge,
    byedpi: ManagedChild,
    pub port: u16,
    pub root: PathBuf,
    pub channel: Channel,
    diagnostics_cursor: u64,
}

impl Session {
    pub async fn start(
        paths: &Paths,
        root: &str,
        channel: Channel,
        profile: Profile,
    ) -> Result<Self> {
        platform::require_windows()?;
        paths.verify()?;
        ensure!(
            !platform::process_running("ProxiFyre.exe")?,
            "Başka bir ProxiFyre çalışıyor. Önce onu durdur; mevcut kurulumuna dokunulmadı."
        );
        ensure!(
            !platform::process_running(&channel.executable())?,
            "Discord zaten açık. Sistem tepsisindeki Discord simgesinden tamamen çıkıp yeniden dene."
        );
        let root = discord::validate(root, channel)?;
        let reservation = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = reservation.local_addr()?.port();
        let engine_log = paths.proxifyre.join("logs/logfile.txt");
        if engine_log.exists() {
            std::fs::remove_file(&engine_log)?;
        }
        let mut args = vec![
            "--ip".into(),
            "127.0.0.1".into(),
            "--port".into(),
            port.to_string(),
        ];
        args.extend(profile.args());
        drop(reservation);
        let mut byedpi = ManagedChild::spawn(
            &paths.byedpi.join("ciadpi.exe"),
            &args,
            &paths.byedpi,
            &paths.root.join("byedpi.log"),
        )
        .context("ByeDPI başlatılamadı.")?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            ensure!(
                byedpi.child.try_wait()?.is_none(),
                "ByeDPI beklenmedik şekilde kapandı. byedpi.log dosyasını kontrol et."
            );
            if timeout(
                Duration::from_millis(300),
                socks_request(port, 3, SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))),
            )
            .await
            .is_ok_and(|r| r.is_ok())
            {
                break;
            }
            ensure!(
                Instant::now() < deadline,
                "ByeDPI TCP/UDP SOCKS5 dinleyicisi hazır olmadı."
            );
            sleep(Duration::from_millis(100)).await;
        }
        let bridge =
            crate::bridge::Bridge::start_logged(port, Some(&paths.root.join("bridge.log"))).await?;
        let (api_dns, updater_dns) = tokio::join!(
            bridge.dns.resolve("discord.com"),
            bridge.dns.resolve("updates.discord.com")
        );
        api_dns.context("Discord API için uygulamaya özel DNS hazırlanamadı.")?;
        updater_dns.context("Discord güncelleyicisi için uygulamaya özel DNS hazırlanamadı.")?;
        let port = bridge.port;
        let config = crate::routing::config(&root.to_string_lossy(), port)?;
        crate::dependencies::write_file(
            &paths.proxifyre.join("app-config.json"),
            &serde_json::to_vec_pretty(&config)?,
        )?;
        let mut proxifyre = ManagedChild::spawn(
            &paths.proxifyre.join("ProxiFyre.exe"),
            &["--allow-not-admin".into()],
            &paths.proxifyre,
            &paths.root.join("proxifyre-console.log"),
        )
        .context("ProxiFyre başlatılamadı. Önce sürücü kurulumunu tamamla.")?;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let log = std::fs::read_to_string(&engine_log).unwrap_or_default();
            let tail: String = log
                .chars()
                .rev()
                .take(1600)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            ensure!(
                byedpi.child.try_wait()?.is_none(),
                "ByeDPI başlatma sırasında kapandı."
            );
            ensure!(
                proxifyre.child.try_wait()?.is_none(),
                "ProxiFyre kapandı. Sürücü kurulumunu ve günlükleri kontrol et.\n{tail}"
            );
            if log.contains("ProxiFyre Service is running...")
                && log.contains("Successfully associated ")
            {
                break;
            }
            if Instant::now() >= deadline {
                bail!(
                    "ProxiFyre yönlendirmeyi doğrulamadı. Sürücü kurulumunu tamamlayıp gerekiyorsa Windows'u yeniden başlat.\n{tail}"
                );
            }
            sleep(Duration::from_millis(150)).await;
        }
        let session = Self {
            proxifyre,
            bridge,
            byedpi,
            port,
            root,
            channel,
            diagnostics_cursor: 0,
        };
        local_probe(port)
            .await
            .context("ByeDPI yerel TCP/UDP testi başarısız.")?;
        Ok(session)
    }

    pub fn check(&mut self) -> Result<()> {
        ensure!(
            !self.bridge.is_finished(),
            "Yerel bağlantı köprüsü kapandı; yönlendirme durduruldu."
        );
        ensure!(
            self.proxifyre.child.try_wait()?.is_none(),
            "ProxiFyre beklenmedik şekilde kapandı; yönlendirme durduruldu."
        );
        ensure!(
            self.byedpi.child.try_wait()?.is_none(),
            "ByeDPI beklenmedik şekilde kapandı; yönlendirme durduruldu."
        );
        Ok(())
    }

    pub fn launch(&self) -> Result<()> {
        discord::launch(&self.root, self.channel)
    }

    pub fn new_diagnostics(&mut self) -> Vec<String> {
        self.bridge.diagnostics_since(&mut self.diagnostics_cursor)
    }
}

pub(crate) async fn socks_request(
    port: u16,
    command: u8,
    target: SocketAddr,
) -> Result<(TcpStream, SocketAddr)> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    stream.write_all(&[5, 1, 0]).await?;
    let mut greeting = [0; 2];
    stream.read_exact(&mut greeting).await?;
    ensure!(greeting == [5, 0], "SOCKS5 el sıkışması reddedildi.");
    let mut request = vec![5, command, 0];
    encode_address(&mut request, target);
    stream.write_all(&request).await?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await?;
    ensure!(
        reply[0] == 5 && reply[1] == 0 && reply[2] == 0,
        "SOCKS5 isteği reddedildi: {}",
        reply[1]
    );
    let ip: IpAddr = match reply[3] {
        1 => {
            let mut ip = [0; 4];
            stream.read_exact(&mut ip).await?;
            ip.into()
        }
        4 => {
            let mut ip = [0; 16];
            stream.read_exact(&mut ip).await?;
            ip.into()
        }
        _ => bail!("Beklenmeyen SOCKS5 yanıt adresi."),
    };
    let mut bound_port = [0; 2];
    stream.read_exact(&mut bound_port).await?;
    let ip = if ip.is_unspecified() {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        ip
    };
    Ok((stream, SocketAddr::new(ip, u16::from_be_bytes(bound_port))))
}

pub(crate) fn encode_address(buffer: &mut Vec<u8>, address: SocketAddr) {
    match address.ip() {
        IpAddr::V4(ip) => {
            buffer.push(1);
            buffer.extend_from_slice(&ip.octets());
        }
        IpAddr::V6(ip) => {
            buffer.push(4);
            buffer.extend_from_slice(&ip.octets());
        }
    }
    buffer.extend_from_slice(&address.port().to_be_bytes());
}

/// Real loopback echoes verify both CONNECT and UDP ASSOCIATE, without claiming
/// that a remote Discord voice session or driver attribution has been tested.
pub async fn local_probe(port: u16) -> Result<()> {
    timeout(Duration::from_secs(6), async {
        let tcp_echo = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let target = tcp_echo.local_addr()?;
        let (mut stream, _) = socks_request(port, 1, target).await?;
        let (mut echo_stream, _) = tcp_echo.accept().await?;
        stream.write_all(b"discord-dpi-tcp").await?;
        let mut payload = [0; 15];
        echo_stream.read_exact(&mut payload).await?;
        echo_stream.write_all(&payload).await?;
        stream.read_exact(&mut payload).await?;
        ensure!(
            &payload == b"discord-dpi-tcp",
            "TCP yankı yanıtı uyuşmuyor."
        );

        let mut echoes = vec![
            UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?,
            UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?,
        ];
        if let Ok(ipv6) = UdpSocket::bind((Ipv6Addr::LOCALHOST, 0)).await {
            echoes.push(ipv6);
        }
        let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        // Like ProxiFyre, leave the client endpoint unspecified. ByeDPI
        // otherwise interprets a nonzero endpoint as its remote UDP peer.
        let (_control, relay) =
            socks_request(port, 3, SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))).await?;
        ensure!(
            relay.ip().is_loopback(),
            "UDP rölesi yerel adres döndürmedi."
        );
        // Revisit the first destination after another peer used the same
        // association, matching voice candidate changes and multiplexed UDP.
        for echo in echoes.iter().chain(std::iter::once(&echoes[0])) {
            let mut packet = vec![0, 0, 0];
            encode_address(&mut packet, echo.local_addr()?);
            packet.extend_from_slice(b"discord-dpi-udp");
            client.send_to(&packet, relay).await?;
            let mut buffer = [0; 256];
            let (len, source) = echo.recv_from(&mut buffer).await?;
            ensure!(
                &buffer[..len] == b"discord-dpi-udp",
                "UDP iletimi uyuşmuyor."
            );
            echo.send_to(&buffer[..len], source).await?;
            let (len, source) = client.recv_from(&mut buffer).await?;
            ensure!(
                source == relay && len == packet.len() && buffer[..len] == packet,
                "UDP yankı yanıtı uyuşmuyor."
            );
        }
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("Yerel TCP/UDP testi zaman aşımına uğradı.")?
}

pub async fn discord_probe(port: u16) -> Result<String> {
    let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}"))?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .proxy(proxy)
        .timeout(Duration::from_secs(30))
        .build()?;
    let response = client
        .get("https://discord.com/api/v10/gateway")
        .send()
        .await?
        .error_for_status()?;
    let json: serde_json::Value = response.json().await?;
    ensure!(
        json["url"]
            .as_str()
            .is_some_and(|s| s.starts_with("wss://")),
        "Discord beklenen ağ geçidi yanıtını döndürmedi."
    );
    Ok("Discord HTTPS erişimi ByeDPI üzerinden doğrulandı. Gerçek sesli sohbeti Discord'da dene; bu test uygulama yönlendirmesini ölçmez.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires a native ByeDPI executable and live Discord HTTPS access"]
    async fn real_discord_https_through_bridge() {
        let executable = PathBuf::from(
            std::env::var_os("DISCORD_DPI_TEST_BYEDPI").expect("set DISCORD_DPI_TEST_BYEDPI"),
        );
        let cwd = executable.parent().unwrap();
        let reservation = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = reservation.local_addr().unwrap().port();
        drop(reservation);
        let mut args = vec![
            "--ip".into(),
            "127.0.0.1".into(),
            "--port".into(),
            port.to_string(),
        ];
        let profile = match std::env::var("DISCORD_DPI_TEST_PROFILE").as_deref() {
            Ok("header") => Profile::HeaderSplit,
            Ok("split") => Profile::PlainSplit,
            Ok("oob") => Profile::OutOfBand,
            Ok("balanced") => Profile::Balanced,
            Ok("split-tls") => Profile::Split,
            Ok("disorder") => Profile::Disorder,
            _ => Profile::default(),
        };
        eprintln!(
            "Live profile: {} ({})",
            profile.label(),
            profile.command_line()
        );
        args.extend(profile.args());
        let log =
            std::env::temp_dir().join(format!("discorddpi-https-test-{}.log", std::process::id()));
        let _process = ManagedChild::spawn(&executable, &args, cwd, &log).unwrap();
        sleep(Duration::from_millis(200)).await;
        let bridge = crate::bridge::Bridge::start(port).await.unwrap();
        let result = discord_probe(bridge.port).await;
        assert!(
            result.is_ok(),
            "{result:#?}; {:?}",
            bridge.recent_diagnostics()
        );
        let update_result = crate::updater::probe(bridge.port, Channel::Stable)
            .await
            .unwrap();
        eprintln!("{}", update_result.message);
        if std::env::var_os("DISCORD_DPI_REQUIRE_FULL_TLS").is_some() {
            assert!(
                update_result.complete,
                "Both TLS variants must complete manifest and CDN probes: {}",
                update_result.message
            );
        }
        // Reproduce the driver's IP-form CONNECT with intentionally wrong
        // DNS results. TLS SNI must recover both hosts while certificate
        // verification remains enabled.
        for tls12 in [false, true] {
            let mut builder = reqwest::Client::builder()
                .no_proxy()
                .proxy(reqwest::Proxy::all(format!("socks5://127.0.0.1:{}", bridge.port)).unwrap())
                .resolve("discord.com", "192.0.2.1:443".parse().unwrap())
                .resolve("updates.discord.com", "192.0.2.2:443".parse().unwrap())
                .timeout(Duration::from_secs(30));
            if tls12 {
                builder = builder.max_tls_version(reqwest::tls::Version::TLS_1_2);
            }
            let client = builder.build().unwrap();
            let gateway: serde_json::Value = client
                .get("https://discord.com/api/v10/gateway")
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            assert!(gateway["url"].as_str().unwrap().starts_with("wss://"));
            let updater: serde_json::Value = client
                .get(crate::updater::manifest_url(Channel::Stable))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            assert!(updater["full"]["url"].as_str().is_some());
        }
    }

    #[tokio::test]
    async fn refuses_an_unrelated_listener_as_socks() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let fake = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut greeting = [0; 3];
            stream.read_exact(&mut greeting).await.unwrap();
            stream.write_all(&[5, 255]).await.unwrap();
        });
        assert!(
            socks_request(port, 3, "0.0.0.0:0".parse().unwrap())
                .await
                .is_err()
        );
        fake.await.unwrap();
    }

    #[test]
    fn profiles_keep_udp_enabled_and_binding_owned_by_launcher() {
        for profile in Profile::ALL {
            let args = profile.args();
            assert!(!args.iter().any(|a| ["-U", "--no-udp", "--ip", "--port", "--daemon"].contains(&a.as_str())));
        }
    }

    #[tokio::test]
    #[ignore = "requires DISCORD_DPI_TEST_BYEDPI pointing to a native ByeDPI executable"]
    async fn real_byedpi_tcp_and_udp_echo_for_each_profile() {
        let executable = PathBuf::from(
            std::env::var_os("DISCORD_DPI_TEST_BYEDPI").expect("set DISCORD_DPI_TEST_BYEDPI"),
        );
        let cwd = executable.parent().unwrap();
        for profile in Profile::ALL {
            let reservation = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = reservation.local_addr().unwrap().port();
            let mut args = vec![
                "--ip".into(),
                "127.0.0.1".into(),
                "--port".into(),
                port.to_string(),
            ];
            args.extend(profile.args());
            drop(reservation);
            let log = std::env::temp_dir()
                .join(format!("discorddpi-engine-test-{}.log", std::process::id()));
            let mut process = ManagedChild::spawn(&executable, &args, cwd, &log).unwrap();
            for attempt in 0..30 {
                assert!(
                    process.child.try_wait().unwrap().is_none(),
                    "ByeDPI exited: {}",
                    std::fs::read_to_string(&log).unwrap_or_default()
                );
                if TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                    .await
                    .is_ok()
                {
                    break;
                }
                assert!(attempt < 29, "ByeDPI did not start");
                sleep(Duration::from_millis(100)).await;
            }
            let bridge = crate::bridge::Bridge::start(port).await.unwrap();
            local_probe(bridge.port)
                .await
                .unwrap_or_else(|error| panic!("{}: {error:#}", profile.label()));
            drop(bridge);
            drop(process);
            std::fs::remove_file(log).unwrap();
        }
    }
}
