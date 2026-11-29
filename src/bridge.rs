//! A loopback SOCKS5 adapter. ByeDPI 0.17.3 pins a UDP association to its
//! first destination, while ProxiFyre multiplexes destinations per source port.
//! Keep a separate upstream association per destination so voice/STUN endpoint
//! changes do not send packets to the first peer by mistake.
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::mpsc,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

pub struct Bridge {
    pub port: u16,
    pub dns: crate::dns::Resolver,
    trace: Trace,
    task: JoinHandle<()>,
}

#[derive(Clone)]
struct Trace(Arc<Mutex<TraceState>>);
struct TraceState {
    started: Instant,
    lines: VecDeque<(u64, String)>,
    next_id: u64,
    file: Option<std::fs::File>,
    bytes: usize,
}
impl Trace {
    fn new(path: Option<&Path>) -> Result<Self> {
        Ok(Self(Arc::new(Mutex::new(TraceState {
            started: Instant::now(),
            lines: VecDeque::new(),
            next_id: 0,
            file: path.map(std::fs::File::create).transpose()?,
            bytes: 0,
        }))))
    }
    fn record(&self, message: impl AsRef<str>) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let line = format!(
            "[+{:.1}s] {}",
            state.started.elapsed().as_secs_f32(),
            message.as_ref()
        );
        if state.bytes < 2 * 1024 * 1024 {
            if let Some(file) = &mut state.file {
                let _ = writeln!(file, "{line}");
            }
            state.bytes += line.len();
        }
        let id = state.next_id;
        state.next_id += 1;
        state.lines.push_back((id, line));
        while state.lines.len() > 40 {
            state.lines.pop_front();
        }
    }
}

impl Bridge {
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
    #[cfg(test)]
    pub fn recent_diagnostics(&self) -> Vec<String> {
        self.trace
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .lines
            .iter()
            .rev()
            .take(8)
            .rev()
            .map(|(_, line)| line.clone())
            .collect()
    }
    pub fn diagnostics_since(&self, cursor: &mut u64) -> Vec<String> {
        let state = self.trace.0.lock().unwrap_or_else(|e| e.into_inner());
        let lines = state
            .lines
            .iter()
            .filter(|(id, _)| *id >= *cursor)
            .map(|(_, line)| line.clone())
            .collect();
        *cursor = state.next_id;
        lines
    }
    #[cfg(test)]
    pub async fn start(upstream: u16) -> Result<Self> {
        Self::start_logged(upstream, None).await
    }
    pub async fn start_logged(upstream: u16, log: Option<&Path>) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let dns = crate::dns::Resolver::new()?;
        let trace = Trace::new(log)?;
        let worker_dns = dns.clone();
        let worker_trace = trace.clone();
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    connection = listener.accept() => {
                        let Ok((stream, peer)) = connection else { break; };
                        if !peer.ip().is_loopback() || connections.len() >= 128 { continue; }
                        let dns = worker_dns.clone();
                        let trace = worker_trace.clone();
                        connections.spawn(async move {
                            if let Err(error) = serve(stream, upstream, &dns, &trace).await { trace.record(format!("Köprü hatası: {error:#}")); }
                        });
                    }
                    _ = connections.join_next(), if !connections.is_empty() => {}
                }
            }
        });
        Ok(Self {
            port,
            dns,
            trace,
            task,
        })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.task.abort();
    }
}

enum Tunnel {
    Tcp(TcpStream),
    Udp(UdpSocket),
}

async fn serve(
    mut client: TcpStream,
    upstream: u16,
    dns: &crate::dns::Resolver,
    trace: &Trace,
) -> Result<()> {
    let tunnel = timeout(Duration::from_secs(35), async {
        let mut greeting = [0; 2];
        client.read_exact(&mut greeting).await?;
        ensure!(
            greeting[0] == 5 && greeting[1] != 0,
            "Invalid SOCKS greeting"
        );
        let mut methods = vec![0; greeting[1] as usize];
        client.read_exact(&mut methods).await?;
        if !methods.contains(&0) {
            client.write_all(&[5, 255]).await?;
            bail!("No supported authentication method");
        }
        client.write_all(&[5, 0]).await?;
        let mut header = [0; 4];
        client.read_exact(&mut header).await?;
        ensure!(header[0] == 5 && header[2] == 0, "Invalid SOCKS request");
        let address = read_address(&mut client, header[3]).await?;
        match header[1] {
            1 => {
                let port =
                    u16::from_be_bytes([address[address.len() - 2], address[address.len() - 1]]);
                let mut buffered = Vec::new();
                let mut acknowledged = false;
                let mut host = domain_target(&address);
                // ProxiFyre sends a numeric destination, already resolved by
                // Windows. Accept the local tunnel first so it can deliver the
                // ClientHello; SNI lets us repair a poisoned destination without
                // changing Windows DNS or decrypting TLS.
                if host.is_none() && port == 443 {
                    client.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).await?;
                    acknowledged = true;
                    let sniff = timeout(Duration::from_secs(4), async {
                        loop {
                            match crate::tls::hostname(&buffered) {
                                crate::tls::Hello::Host(name) => break Ok(Some(name)),
                                crate::tls::Hello::NoHost => break Ok(None),
                                crate::tls::Hello::NeedMore => {}
                            }
                            if buffered.len() >= crate::tls::MAX_HELLO {
                                break Ok(None);
                            }
                            let mut chunk = [0; 4096];
                            let len = client.read(&mut chunk).await?;
                            if len == 0 {
                                bail!("ClientHello gönderilmeden bağlantı kapandı.");
                            }
                            buffered.extend_from_slice(&chunk[..len]);
                        }
                    })
                    .await;
                    if let Ok(result) = sniff {
                        host = result?;
                    }
                    if let Some(host) = &host {
                        trace.record(format!(
                            "Uygulama TLS isteği köprüde görüldü (IP/SNI): {host}:{port}"
                        ));
                    }
                }
                let connection =
                    connect_target(upstream, &address, host.as_deref(), port, dns, trace).await;
                let mut server = match connection {
                    Ok(server) => server,
                    Err(error) => {
                        if !acknowledged {
                            let _ = client.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).await;
                        }
                        return Err(error);
                    }
                };
                if !acknowledged {
                    client.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).await?;
                }
                if !buffered.is_empty() {
                    server.write_all(&buffered).await?;
                }
                Ok(Tunnel::Tcp(server))
            }
            3 => {
                let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
                let mut reply = vec![5, 0, 0];
                crate::engine::encode_address(&mut reply, socket.local_addr()?);
                client.write_all(&reply).await?;
                Ok(Tunnel::Udp(socket))
            }
            _ => {
                client.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
                bail!("Unsupported SOCKS command")
            }
        }
    })
    .await
    .context("SOCKS/TLS hedef belirleme işlemi 35 saniyede tamamlanamadı.")??;
    match tunnel {
        Tunnel::Tcp(mut server) => {
            tokio::io::copy_bidirectional(&mut client, &mut server).await?;
        }
        Tunnel::Udp(socket) => serve_udp(client, socket, upstream).await?,
    }
    Ok(())
}

fn domain_target(address: &[u8]) -> Option<String> {
    if address.first() != Some(&3) {
        return None;
    }
    let len = *address.get(1)? as usize;
    Some(
        std::str::from_utf8(address.get(2..2 + len)?)
            .ok()?
            .to_ascii_lowercase(),
    )
}

async fn connect_target(
    upstream: u16,
    address: &[u8],
    host: Option<&str>,
    port: u16,
    dns: &crate::dns::Resolver,
    trace: &Trace,
) -> Result<TcpStream> {
    if let Some(host) = host.filter(|host| crate::dns::is_discord(host)) {
        let ips = dns.resolve(host).await?;
        trace.record(format!("Discord hedefi {host}:{port}; DoH IPv4: {ips:?}"));
        let mut errors = Vec::new();
        for ip in ips.into_iter().take(3) {
            let mut target = Vec::new();
            crate::engine::encode_address(&mut target, SocketAddr::new(ip, port));
            match timeout(Duration::from_secs(3), open_upstream(upstream, &target)).await {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(error)) => errors.push(format!("{ip}: {error:#}")),
                Err(_) => errors.push(format!("{ip}: TCP/SOCKS bağlantısı zaman aşımı")),
            }
        }
        bail!(
            "{host}:{port} ByeDPI bağlantısı kurulamadı: {}",
            errors.join("; ")
        )
    }
    timeout(Duration::from_secs(12), open_upstream(upstream, address))
        .await
        .context("IP hedefine ByeDPI bağlantısı zaman aşımına uğradı.")?
}

async fn open_upstream(upstream: u16, address: &[u8]) -> Result<TcpStream> {
    let mut server = TcpStream::connect((Ipv4Addr::LOCALHOST, upstream))
        .await
        .context("Yerel ByeDPI dinleyicisine bağlanılamadı.")?;
    server.write_all(&[5, 1, 0]).await?;
    let mut authentication = [0; 2];
    server
        .read_exact(&mut authentication)
        .await
        .context("ByeDPI kimlik doğrulama yanıtı okunamadı.")?;
    ensure!(
        authentication == [5, 0],
        "ByeDPI SOCKS kimlik doğrulamasını reddetti."
    );
    let mut request = vec![5, 1, 0];
    request.extend_from_slice(address);
    server.write_all(&request).await?;
    let mut reply = [0; 4];
    server
        .read_exact(&mut reply)
        .await
        .context("ByeDPI CONNECT yanıtı alınamadı.")?;
    ensure!(
        reply[0] == 5 && reply[2] == 0,
        "Geçersiz ByeDPI SOCKS yanıtı."
    );
    read_address(&mut server, reply[3]).await?;
    ensure!(
        reply[1] == 0,
        "ByeDPI hedefe bağlantıyı reddetti; SOCKS kodu {}.",
        reply[1]
    );
    Ok(server)
}

async fn read_address(stream: &mut TcpStream, kind: u8) -> Result<Vec<u8>> {
    let mut address = vec![kind];
    let length = match kind {
        1 => 4,
        4 => 16,
        3 => {
            let len = stream.read_u8().await?;
            ensure!(len > 0, "Empty SOCKS hostname");
            address.push(len);
            len as usize
        }
        _ => bail!("Unsupported SOCKS address type"),
    };
    let offset = address.len();
    address.resize(offset + length + 2, 0);
    stream.read_exact(&mut address[offset..]).await?;
    Ok(address)
}

fn udp_target(packet: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        packet.len() >= 4 && packet[..3] == [0, 0, 0],
        "Fragmented or invalid UDP packet"
    );
    let length = match packet[3] {
        1 => 10,
        4 => 22,
        _ => bail!("UDP target must be an IP address"),
    };
    ensure!(packet.len() >= length, "Truncated UDP address");
    Ok(packet[3..length].to_vec())
}

async fn serve_udp(mut control: TcpStream, socket: UdpSocket, upstream: u16) -> Result<()> {
    let socket = Arc::new(socket);
    let mut client: Option<SocketAddr> = None;
    let mut flows: HashMap<Vec<u8>, mpsc::Sender<Vec<u8>>> = HashMap::new();
    let mut workers = JoinSet::new();
    let mut buffer = vec![0; 65_535];
    let mut close = [0; 1];
    loop {
        tokio::select! {
            _ = control.read(&mut close) => break,
            result = socket.recv_from(&mut buffer) => {
                let (len, source) = result?;
                if !source.ip().is_loopback() || client.is_some_and(|c| c != source) { continue; }
                let Ok(target) = udp_target(&buffer[..len]) else { continue; };
                client = Some(source);
                if !flows.contains_key(&target) {
                    if flows.len() >= 64 { continue; }
                    let (sender, receiver) = mpsc::channel(64);
                    flows.insert(target.clone(), sender);
                    let socket = Arc::clone(&socket);
                    let worker_target = target.clone();
                    workers.spawn(async move {
                        let _ = forward_udp(upstream, receiver, socket, source).await;
                        worker_target
                    });
                }
                if let Some(sender) = flows.get(&target) {
                    // UDP remains lossy under overload rather than growing queues.
                    let _ = sender.try_send(buffer[..len].to_vec());
                }
            }
            result = workers.join_next(), if !workers.is_empty() => {
                if let Some(Ok(target)) = result { flows.remove(&target); }
            }
        }
    }
    Ok(())
}

async fn forward_udp(
    upstream: u16,
    mut packets: mpsc::Receiver<Vec<u8>>,
    client_socket: Arc<UdpSocket>,
    client: SocketAddr,
) -> Result<()> {
    let (mut control, relay) = timeout(
        Duration::from_secs(5),
        crate::engine::socks_request(upstream, 3, SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))),
    )
    .await??;
    ensure!(relay.ip().is_loopback(), "Upstream relay must be loopback");
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    socket.connect(relay).await?;
    let mut buffer = vec![0; 65_535];
    let mut close = [0; 1];
    loop {
        let active = timeout(Duration::from_secs(120), async {
            tokio::select! {
                packet = packets.recv() => {
                    let Some(packet) = packet else { return Ok(false); };
                    socket.send(&packet).await?;
                }
                result = socket.recv(&mut buffer) => {
                    let len = result?;
                    if udp_target(&buffer[..len]).is_ok() { client_socket.send_to(&buffer[..len], client).await?; }
                }
                _ = control.read(&mut close) => return Ok(false),
            }
            Ok::<_, anyhow::Error>(true)
        }).await;
        if !active.is_ok_and(|r| matches!(r, Ok(true))) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn numeric_block_page_destination_is_replaced_using_fragmented_sni() {
        let hello = crate::tls::tests::client_hello("updates.discord.com");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let upstream = listener.local_addr().unwrap().port();
        let bridge = Bridge::start(upstream).await.unwrap();
        bridge
            .dns
            .seed("updates.discord.com", vec!["203.0.113.42".parse().unwrap()]);
        let expected = hello.clone();
        let fake = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut greeting = [0; 3];
            socket.read_exact(&mut greeting).await.unwrap();
            socket.write_all(&[5, 0]).await.unwrap();
            let mut request = [0; 10];
            socket.read_exact(&mut request).await.unwrap();
            assert_eq!(request, [5, 1, 0, 1, 203, 0, 113, 42, 1, 187]);
            socket
                .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();
            let mut actual = vec![0; expected.len()];
            socket.read_exact(&mut actual).await.unwrap();
            assert_eq!(
                actual, expected,
                "TLS ClientHello must be forwarded unchanged"
            );
            socket.write_all(b"connected").await.unwrap();
        });
        timeout(Duration::from_secs(2), async {
            let (mut socket, _) =
                crate::engine::socks_request(bridge.port, 1, "195.175.254.2:443".parse().unwrap())
                    .await
                    .unwrap();
            for chunk in hello.chunks(7) {
                socket.write_all(chunk).await.unwrap();
                tokio::task::yield_now().await;
            }
            let mut response = [0; 9];
            socket.read_exact(&mut response).await.unwrap();
            assert_eq!(&response, b"connected");
            fake.await.unwrap();
        })
        .await
        .unwrap();
        assert!(
            bridge
                .recent_diagnostics()
                .iter()
                .any(|line| line.contains("updates.discord.com") && line.contains("203.0.113.42"))
        );
    }

    #[tokio::test]
    async fn failed_upstream_is_reported_with_its_socks_error_code() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let bridge = Bridge::start(listener.local_addr().unwrap().port())
            .await
            .unwrap();
        let fake = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut greeting = [0; 3];
            socket.read_exact(&mut greeting).await.unwrap();
            socket.write_all(&[5, 0]).await.unwrap();
            let mut request = [0; 10];
            socket.read_exact(&mut request).await.unwrap();
            socket
                .write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();
        });
        assert!(
            crate::engine::socks_request(bridge.port, 1, "127.0.0.1:4567".parse().unwrap())
                .await
                .is_err()
        );
        fake.await.unwrap();
        tokio::task::yield_now().await;
        assert!(
            bridge
                .recent_diagnostics()
                .iter()
                .any(|line| line.contains("SOCKS kodu 5"))
        );
    }
    #[test]
    fn fragmented_and_short_udp_headers_are_rejected() {
        for packet in [
            vec![],
            vec![0, 0, 1, 1, 127, 0, 0, 1, 0, 80],
            vec![0, 0, 0, 4, 0],
        ] {
            assert!(udp_target(&packet).is_err());
        }
        assert_eq!(
            udp_target(&[0, 0, 0, 1, 127, 0, 0, 1, 0, 80, 42]).unwrap(),
            vec![1, 127, 0, 0, 1, 0, 80]
        );
    }
}
