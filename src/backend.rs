use crate::{
    dependencies::Paths,
    discord::Channel,
    engine::{self, Profile, Session},
    platform,
};
use anyhow::Result;
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

pub enum Command {
    Prepare,
    Install,
    Start {
        root: String,
        channel: Channel,
        profile: Profile,
        open_discord: bool,
    },
    Launch,
    Test,
    Stop,
    OpenFolder,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum AccessState {
    #[default]
    Pending,
    Verified,
    Partial,
    Failed,
}

pub enum Event {
    Log(String),
    Error(String),
    Busy(bool),
    Ready(bool),
    Running(bool),
    Reachable(AccessState),
}

pub struct Backend {
    pub commands: UnboundedSender<Command>,
    pub events: Receiver<Event>,
    worker: Option<thread::JoinHandle<()>>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

struct UiEvents {
    sender: Sender<Event>,
    wake: crate::desktop::Wake,
}

impl UiEvents {
    fn send(&self, event: Event) -> Result<(), mpsc::SendError<Event>> {
        let result = self.sender.send(event);
        self.wake.repaint();
        result
    }
}

impl Backend {
    pub fn new(paths: Paths, wake: crate::desktop::Wake) -> Self {
        let (commands, mut receiver) = unbounded_channel();
        let (sender, events) = mpsc::channel();
        let sender = UiEvents { sender, wake };
        let (shutdown, mut stopped) = tokio::sync::oneshot::channel();
        let worker = thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = sender.send(Event::Error(error.to_string()));
                    return;
                }
            };
            runtime.block_on(async move {
                let mut session: Option<Session> = None;
                let mut ticker = tokio::time::interval(Duration::from_secs(1));
                let _ = sender.send(Event::Ready(paths.verify().is_ok()));
                loop {
                    tokio::select! {
                        biased;
                        _ = &mut stopped => break,
                        command = receiver.recv() => {
                            let Some(command) = command else { break; };
                            let _ = sender.send(Event::Busy(true));
                            let result = tokio::select! {
                                biased;
                                _ = &mut stopped => break,
                                result = handle(command, &paths, &mut session, &sender) => result,
                            };
                            if let Err(error) = result { let _ = sender.send(Event::Error(format!("{error:#}"))); }
                            let _ = sender.send(Event::Ready(paths.verify().is_ok()));
                            let _ = sender.send(Event::Busy(false));
                        }
                        _ = ticker.tick() => {
                            if let Some(active) = &mut session {
                                for line in active.new_diagnostics() { let _ = sender.send(Event::Log(line)); }
                                if let Err(error) = active.check() {
                                    session = None;
                                    let _ = sender.send(Event::Running(false));
                                    let _ = sender.send(Event::Error(error.to_string()));
                                }
                            }
                        }
                    }
                }
                // RAII drops the redirector first, then the proxy.
                drop(session);
            });
        });
        Self {
            commands,
            events,
            worker: Some(worker),
            shutdown: Some(shutdown),
        }
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        // Cancel in-flight work, close our sender, and wait for process cleanup.
        let (replacement, _) = unbounded_channel();
        self.commands = replacement;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

async fn handle(
    command: Command,
    paths: &Paths,
    session: &mut Option<Session>,
    events: &UiEvents,
) -> Result<()> {
    let log = |message: &str| {
        let _ = events.send(Event::Log(message.into()));
    };
    match command {
        Command::Prepare => {
            platform::require_windows()?;
            anyhow::ensure!(session.is_none(), "Önce yönlendirmeyi durdur.");
            log(
                "ByeDPI ve ProxiFyre resmi sürümlerinden hazırlanıyor; SHA-256 değerleri doğrulanıyor...",
            );
            paths.prepare().await?;
            log(
                "Bileşenler hazır. Windows Packet Filter kurulu değilse Sürücü kurulumu düğmesini kullan.",
            );
        }
        Command::Install => {
            platform::require_windows()?;
            anyhow::ensure!(session.is_none(), "Kurulumdan önce yönlendirmeyi durdur.");
            log("Resmi ProxiFyre kurucusu indiriliyor ve doğrulanıyor...");
            let setup = paths.installer().await?;
            platform::install(&setup)?;
            log(
                "Kurulum penceresindeki adımları tamamla. Bu işlem Windows Packet Filter ve gerekli çalışma zamanını kurar. Yeniden başlatma istenirse tamamla; sonra buradan bağlan. ProxiFyre'nin ayrı arayüzünde yönlendirme başlatma.",
            );
        }
        Command::Start {
            root,
            channel,
            profile,
            open_discord,
        } => {
            anyhow::ensure!(session.is_none(), "Yönlendirme zaten çalışıyor.");
            log("ByeDPI ve yalnızca Discord klasörüne ait TCP/UDP yönlendirmesi başlatılıyor...");
            log(&format!(
                "Strateji: {} · {}",
                profile.label(),
                profile.command_line()
            ));
            let active = Session::start(paths, &root, channel, profile).await?;
            log(
                "ProxiFyre kuralı yüklendi; yerel TCP/UDP testi geçti. Şimdi API, güncelleme manifesti ve CDN indirmesi sınanıyor.",
            );
            *session = Some(active);
            let _ = events.send(Event::Running(true));
            let _ = events.send(Event::Reachable(AccessState::Pending));
            verify_access(session.as_mut().unwrap(), events).await?;
            if open_discord {
                if let Some(active) = session.as_ref() {
                    active.launch()?;
                }
                log(
                    "Discord güncelleyici üzerinden açıldı. Ses ve görüntüyü Discord içinde kontrol et.",
                );
            }
        }
        Command::Launch => {
            let active = session
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("Önce bağlan."))?;
            active.check()?;
            active.launch()?;
            log("Discord açma isteği gönderildi.");
        }
        Command::Test => {
            let active = session
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("Önce bağlan."))?;
            active.check()?;
            let _ = events.send(Event::Reachable(AccessState::Pending));
            if let Err(error) = engine::local_probe(active.port).await {
                let _ = events.send(Event::Reachable(AccessState::Failed));
                return Err(error);
            }
            log("ByeDPI yerel TCP/UDP testi başarılı.");
            verify_access(active, events).await?;
        }
        Command::Stop => {
            *session = None;
            let _ = events.send(Event::Running(false));
            let _ = events.send(Event::Reachable(AccessState::Pending));
            log(
                "Yönlendirme durdu. Discord yeni bağlantıları normal ağ üzerinden kurar. Windows Packet Filter kurulu kalır; kaldırmak için Windows Ayarları > Uygulamalar bölümünü kullan.",
            );
        }
        Command::OpenFolder => {
            std::fs::create_dir_all(&paths.root)?;
            platform::open_folder(&paths.root)?;
        }
    }
    Ok(())
}

async fn verify_access(session: &mut Session, events: &UiEvents) -> Result<()> {
    let _ = events.send(Event::Log(
        "API ve güncelleme: manifest ve CDN'den 64 KiB indirme, normal TLS ve TLS 1.2 ile sınanıyor...".into(),
    ));
    let (gateway, updater) = tokio::join!(
        engine::discord_probe(session.port),
        crate::updater::probe(session.port, session.channel)
    );
    let mut failures = Vec::new();
    let mut complete = true;
    match gateway {
        Ok(message) => {
            let _ = events.send(Event::Log(message));
        }
        Err(error) => {
            let message = format!("Discord API: {error:#}");
            let _ = events.send(Event::Log(message.clone()));
            failures.push(message);
        }
    }
    match updater {
        Ok(report) => {
            complete = report.complete;
            let _ = events.send(Event::Log(report.message));
        }
        Err(error) => {
            let message = format!("Discord güncelleyicisi: {error:#}");
            let _ = events.send(Event::Log(message.clone()));
            failures.push(message);
        }
    }
    let state = if !failures.is_empty() {
        AccessState::Failed
    } else if complete {
        AccessState::Verified
    } else {
        AccessState::Partial
    };
    let _ = events.send(Event::Reachable(state));
    for line in session.new_diagnostics() {
        let _ = events.send(Event::Log(line));
    }
    if !failures.is_empty() {
        anyhow::bail!(
            "Motorlar açık, fakat Discord erişimi doğrulanamadı. bridge.log ayrıntıları günlükte gösterildi. {}",
            failures.join("; ")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_completes_even_if_a_command_sender_is_still_alive() {
        let root = std::env::temp_dir().join(format!("discorddpi-shutdown-{}", std::process::id()));
        let context = eframe::CreationContext::_new_kittest(Default::default());
        let wake = crate::desktop::Wake::new(&context);
        let backend = Backend::new(
            Paths {
                byedpi: root.join("byedpi"),
                proxifyre: root.join("proxifyre"),
                root,
            },
            wake,
        );
        let sender = backend.commands.clone();
        backend.events.recv_timeout(Duration::from_secs(5)).unwrap();
        let (finished, result) = mpsc::channel();
        let worker = thread::spawn(move || {
            drop(backend);
            finished.send(()).unwrap();
        });
        result
            .recv_timeout(Duration::from_secs(3))
            .expect("Closing must not depend on all senders disconnecting");
        assert!(sender.is_closed());
        worker.join().unwrap();
    }
}
