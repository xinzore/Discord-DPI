//! A loopback SOCKS5 adapter. ByeDPI 0.17.3 pins a UDP association to its
//! first destination, while ProxiFyre multiplexes destinations per source port.
//! Keep a separate upstream association per destination so voice/STUN endpoint
//! changes do not send packets to the first peer by mistake.
use anyhow::{Result, bail, ensure};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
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
    task: JoinHandle<()>,
}

impl Bridge {
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
    pub async fn start(upstream: u16) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    connection = listener.accept() => {
                        let Ok((stream, peer)) = connection else { break; };
                        if !peer.ip().is_loopback() || connections.len() >= 128 { continue; }
                        connections.spawn(async move { let _ = serve(stream, upstream).await; });
                    }
                    _ = connections.join_next(), if !connections.is_empty() => {}
                }
            }
        });
        Ok(Self { port, task })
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

async fn serve(mut client: TcpStream, upstream: u16) -> Result<()> {
    let tunnel = timeout(Duration::from_secs(10), async {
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
                let mut server = TcpStream::connect((Ipv4Addr::LOCALHOST, upstream)).await?;
                server.write_all(&[5, 1, 0]).await?;
                let mut authentication = [0; 2];
                server.read_exact(&mut authentication).await?;
                ensure!(
                    authentication == [5, 0],
                    "Upstream rejected SOCKS authentication"
                );
                let mut request = vec![5, 1, 0];
                request.extend_from_slice(&address);
                server.write_all(&request).await?;
                let mut reply = [0; 4];
                server.read_exact(&mut reply).await?;
                ensure!(reply[0] == 5 && reply[2] == 0, "Invalid upstream response");
                let bound = read_address(&mut server, reply[3]).await?;
                client.write_all(&reply[..3]).await?;
                client.write_all(&bound).await?;
                ensure!(reply[1] == 0, "Upstream rejected TCP connection");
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
    .await??;
    match tunnel {
        Tunnel::Tcp(mut server) => {
            tokio::io::copy_bidirectional(&mut client, &mut server).await?;
        }
        Tunnel::Udp(socket) => serve_udp(client, socket, upstream).await?,
    }
    Ok(())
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
