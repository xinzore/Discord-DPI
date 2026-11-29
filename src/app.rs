use crate::{
    backend::{AccessState, Backend, Command, Event},
    dependencies::{BYEDPI_VERSION, PROXIFYRE_VERSION, Paths},
    discord::Channel,
    engine::Profile,
    platform::Instance,
};
use eframe::egui::{self, Color32, RichText};
use std::{
    collections::VecDeque,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct DiscordDpiApp {
    backend: Backend,
    _instance: Option<Instance>,
    startup_error: Option<String>,
    channel: Channel,
    root: String,
    profile: Profile,
    ready: bool,
    running: bool,
    reachable: AccessState,
    busy: bool,
    error: Option<String>,
    logs: VecDeque<String>,
    paths: Paths,
}

impl DiscordDpiApp {
    pub fn new(cc: &eframe::CreationContext<'_>, instance: Result<Instance, String>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(10.0, 10.0);
            style.spacing.button_padding = egui::vec2(16.0, 10.0);
            style.visuals.selection.bg_fill = Color32::from_rgb(88, 101, 242);
        });
        let paths = Paths::new();
        let (instance, startup_error) = match instance {
            Ok(instance) => (Some(instance), None),
            Err(error) => (None, Some(error)),
        };
        Self {
            backend: Backend::new(paths.clone()), _instance: instance, startup_error,
            channel: Channel::Stable, root: Channel::Stable.default_root(), profile: Profile::default(),
            ready: false, running: false, reachable: AccessState::Pending, busy: false, error: None,
            logs: VecDeque::from(["Hazırla ile bileşenleri indir. Sürücü kurulumundan sonra Discord'u tamamen kapatıp bağlan.".into()]), paths,
        }
    }

    fn send(&mut self, command: Command) {
        self.busy = true;
        self.error = None;
        if self.backend.commands.send(command).is_err() {
            self.busy = false;
            self.error = Some("Arka plan işlemi kapandı. Uygulamayı yeniden aç.".into());
        }
    }

    fn log(&mut self, message: String) {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.logs.push_back(format!(
            "[{:02}:{:02}] {message}",
            (seconds / 60) % 60,
            seconds % 60
        ));
        while self.logs.len() > 120 {
            self.logs.pop_front();
        }
    }
}

impl eframe::App for DiscordDpiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.backend.events.try_recv() {
            match event {
                Event::Log(message) => self.log(message),
                Event::Error(error) => {
                    self.log(format!("Hata: {error}"));
                    self.error = Some(error);
                }
                Event::Ready(ready) => self.ready = ready,
                Event::Running(running) => self.running = running,
                Event::Reachable(reachable) => self.reachable = reachable,
                Event::Busy(busy) => self.busy = busy,
            }
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        // Finish any operation before closing; dropping the backend then joins
        // its worker and closes both owned engine processes.
        if ctx.input(|i| i.viewport().close_requested()) && self.busy {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.error = Some("İşlem tamamlanınca pencereyi kapatabilirsin.".into());
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(12.0);
                ui.heading(RichText::new("Discord DPI").size(30.0));
                ui.label("Discord için tek pencereden bağlantı.");
                ui.add_space(4.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let (status, color) = if self.busy { ("İşlem sürüyor…", Color32::from_rgb(245, 195, 90)) }
                        else if self.running && self.reachable == AccessState::Verified { ("API / güncelleme / CDN testleri geçti", Color32::from_rgb(90, 210, 150)) }
                        else if self.running && self.reachable == AccessState::Partial { ("Kısmi test · Discord'da doğrula", Color32::from_rgb(245, 195, 90)) }
                        else if self.running && self.reachable == AccessState::Failed { ("Motorlar açık · Discord erişimi başarısız", Color32::from_rgb(245, 195, 90)) }
                        else if self.running { ("Motorlar açık · erişim doğrulanmadı", Color32::from_rgb(245, 195, 90)) }
                        else { ("Durduruldu", Color32::GRAY) };
                    ui.horizontal(|ui| {
                        let (area, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(area.center(), 4.0, color);
                        ui.label(RichText::new(status).color(color).strong());
                    });
                    ui.small("Kapsam: Discord klasörü · TCP + UDP · IPv4 + IPv6");
                    ui.small("Windows DNS ayarı ve sistem proxy ayarı değişmez.");
                });

                if !cfg!(windows) {
                    ui.colored_label(Color32::YELLOW, "Bu sistemde arayüz önizlemesi. Bağlantı için Windows 10/11 x64 gerekiyor.");
                }
                if let Some(error) = &self.startup_error { ui.colored_label(Color32::LIGHT_RED, error); }
                let available = cfg!(windows) && !self.busy && self.startup_error.is_none();
                ui.add_space(2.0);
                ui.add_enabled_ui(available && !self.running, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(if self.ready { "Bileşenler doğrulandı" } else { "İlk kurulum" });
                        if ui.button(if self.ready { "Tekrar kontrol et" } else { "1. Hazırla" }).clicked() { self.send(Command::Prepare); }
                        if ui.button("2. Sürücü kurulumu").clicked() { self.send(Command::Install); }
                    });
                    ui.small("Sürücü kurucusu Windows izin penceresini açar. Kurulumu bir kez tamamla.");
                });

                ui.separator();
                ui.add_enabled_ui(available && !self.running, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Sürüm");
                        let previous = self.channel;
                        egui::ComboBox::from_id_salt("channel").selected_text(self.channel.label()).show_ui(ui, |ui| {
                            for channel in Channel::ALL { ui.selectable_value(&mut self.channel, channel, channel.label()); }
                        });
                        if previous != self.channel { self.root = self.channel.default_root(); }
                        ui.label("Strateji");
                        egui::ComboBox::from_id_salt("profile").selected_text(self.profile.label()).show_ui(ui, |ui| {
                            for profile in Profile::ALL { ui.selectable_value(&mut self.profile, profile, profile.label()); }
                        });
                    });
                    ui.small(self.profile.description());
                    egui::CollapsingHeader::new("Discord kurulum klasörü").show(ui, |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.root).desired_width(f32::INFINITY));
                        ui.small("Update.exe dosyasını içeren Discord / DiscordPTB / DiscordCanary klasörü.");
                    });
                });
                ui.horizontal(|ui| {
                    if self.running {
                        if ui.add_enabled(available, egui::Button::new("Durdur").fill(Color32::from_rgb(140, 55, 65))).clicked() { self.send(Command::Stop); }
                        if ui.add_enabled(available, egui::Button::new("Discord'u aç")).clicked() { self.send(Command::Launch); }
                        if ui.add_enabled(available, egui::Button::new("Bağlantıyı test et")).clicked() { self.send(Command::Test); }
                    } else if ui.add_enabled(available && self.ready, egui::Button::new("3. Bağlan ve Discord'u aç").fill(Color32::from_rgb(88, 101, 242))).clicked() {
                        self.send(Command::Start { root: self.root.clone(), channel: self.channel, profile: self.profile });
                    }
                    if self.busy { ui.spinner(); }
                });
                ui.small("Bağlanmadan önce Discord'dan tamamen çık. Çalışırken bu pencereyi açık tut.");

                if let Some(error) = &self.error {
                    egui::Frame::group(ui.style()).show(ui, |ui| { ui.colored_label(Color32::LIGHT_RED, error); });
                }
                ui.separator();
                egui::CollapsingHeader::new("Bağlantı hakkında").show(ui, |ui| {
                    ui.label("Mesajlar, ses/görüntü trafiği ve kurulu güncelleyici aynı Discord klasörü kuralıyla yönlendirilir. Diğer uygulamalar için yönlendirme kuralı oluşturulmaz.");
                    ui.label("Standart kullanıcı modunda çalışır; yönetici olarak açılmış Discord ve süreç sahibinin bulunamadığı bağlantılar kapsama girmeyebilir. Discord'u normal kullanıcı olarak aç.");
                    ui.label("Discord HTTPS hedefleri uygulamaya özel DoH ile çözülür. Güncelleyiciden IP olarak gelen HTTPS hedefleri TLS ClientHello alan adıyla düzeltilir; TLS şifrelemesi ve sertifika denetimi korunur. Windows'un ortak DNS ayarı değişmez.");
                    ui.label("Windows DNS'i hiç adres döndürmezse uygulama bağlantıyı başlatamayabilir. Gizli SNI (ECH), TLS dışı bağlantılar ve klasör dışındaki süreçler bu düzeltmenin kapsamına girmez.");
                    ui.label("ByeDPI bir uzak VPN değildir. UDP yönlendirmesi tek başına sesli sohbet engelinin aşılacağını garanti etmez; sonuç servis sağlayıcıya bağlıdır.");
                    ui.label("Durdurmak motorları kapatır; Windows Packet Filter sürücüsü kurulu kalır. Sürücüyü Windows Ayarları > Uygulamalar'dan kaldırabilirsin.");
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Günlük").strong());
                    if ui.small_button("Kopyala").clicked() { ui.ctx().copy_text(self.logs.iter().cloned().collect::<Vec<_>>().join("\n")); }
                    if ui.add_enabled(available, egui::Button::new("Dosyaları aç").small()).clicked() { self.send(Command::OpenFolder); }
                });
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("logs").max_height(180.0).stick_to_bottom(true).show(ui, |ui| {
                        for line in &self.logs { ui.label(RichText::new(line).monospace().size(11.0)); }
                    });
                });
                ui.small(format!("ByeDPI {BYEDPI_VERSION} · ProxiFyre {PROXIFYRE_VERSION} · Discord DPI {}", env!("CARGO_PKG_VERSION")));
                ui.small(self.paths.root.display().to_string());
            });
        });
    }
}
