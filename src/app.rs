use crate::{
    backend::{AccessState, Backend, Command, Event},
    dependencies::{BYEDPI_VERSION, PROXIFYRE_VERSION, Paths},
    desktop::{Action, Tray, Wake},
    discord::Channel,
    engine::Profile,
    platform::{self, Instance},
    settings::Settings,
};
use eframe::egui::{self, Color32, RichText};
use std::{
    collections::VecDeque,
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ACCENT: Color32 = Color32::from_rgb(88, 101, 242);
const GREEN: Color32 = Color32::from_rgb(93, 220, 165);
const MUTED: Color32 = Color32::from_rgb(160, 167, 185);
const AMBER: Color32 = Color32::from_rgb(245, 195, 90);

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Home,
    Settings,
    Diagnostics,
}

pub struct DiscordDpiApp {
    backend: Backend,
    wake: Wake,
    tray: Option<Tray>,
    // Keep the mutex until the backend and tray have been destroyed.
    _instance: Option<Instance>,
    actions: mpsc::Receiver<Action>,
    startup_error: Option<String>,
    settings: Settings,
    saved_settings: Settings,
    dirty_since: Option<Instant>,
    save_failed: bool,
    paths: Paths,
    page: Page,
    ready: bool,
    driver_present: bool,
    focused: bool,
    running: bool,
    reachable: AccessState,
    busy: bool,
    error: Option<String>,
    logs: VecDeque<String>,
    hidden: bool,
    exiting: bool,
    first_ready: bool,
    first_frame: bool,
    initial_hide: bool,
}

impl DiscordDpiApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        instance: Result<Instance, String>,
        mut settings: Settings,
        settings_error: Option<String>,
        autostart: bool,
    ) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(10.0, 12.0);
            style.spacing.button_padding = egui::vec2(16.0, 10.0);
            style.visuals.panel_fill = Color32::from_rgb(19, 22, 30);
            style.visuals.window_fill = Color32::from_rgb(27, 31, 42);
            style.visuals.selection.bg_fill = ACCENT;
        });
        let paths = Paths::new();
        let wake = Wake::new(cc);
        let (sender, actions) = mpsc::channel();
        let (instance, startup_error) = match instance {
            Ok(mut instance) => {
                let instance_wake = wake.clone();
                let sender = sender.clone();
                instance.watch(move || {
                    let _ = sender.send(Action::Show);
                    instance_wake.show();
                });
                (Some(instance), None)
            }
            Err(error) => (None, Some(error)),
        };
        let (tray, tray_error) = if cfg!(windows) && startup_error.is_none() {
            match Tray::new(wake.clone(), sender) {
                Ok(tray) => (Some(tray), None),
                Err(error) => (
                    None,
                    Some(format!(
                        "Tepsi simgesi oluşturulamadı; pencere açık kalacak. {error:#}"
                    )),
                ),
            }
        } else {
            (None, None)
        };
        let mut startup_warning = None;
        if cfg!(windows) {
            // Preserve the user's existing opt-in when moving from a ZIP to
            // Program Files. Never recreate an entry the user has removed.
            settings.start_with_windows = platform::autostart_registered();
            if settings.start_with_windows
                && !platform::autostart_matches_current_exe()
                && let Err(error) = platform::set_autostart(true)
            {
                startup_warning = Some(format!("Windows başlangıç yolu güncellenemedi: {error:#}"));
            }
        }
        let initial_hide = autostart
            && settings.start_hidden
            && tray.is_some()
            && settings_error.is_none()
            && tray_error.is_none()
            && startup_warning.is_none();
        let mut app = Self {
            backend: Backend::new(paths.clone(), wake.clone()),
            wake,
            tray,
            _instance: instance,
            actions,
            startup_error,
            saved_settings: settings.clone(),
            settings,
            dirty_since: None,
            save_failed: false,
            paths,
            page: Page::Home,
            ready: false,
            driver_present: platform::driver_installed(),
            focused: false,
            running: false,
            reachable: AccessState::Pending,
            busy: false,
            error: settings_error.or(tray_error).or(startup_warning),
            logs: VecDeque::new(),
            hidden: false,
            exiting: false,
            first_ready: true,
            first_frame: true,
            initial_hide,
        };
        app.log(format!(
            "Discord DPI hazır. Seçilen profil: {}.",
            app.settings.profile.label()
        ));
        app
    }

    fn available(&self) -> bool {
        cfg!(windows) && !self.busy && self.startup_error.is_none()
    }
    fn send(&mut self, command: Command) {
        self.busy = true;
        self.error = None;
        if self.backend.commands.send(command).is_err() {
            self.busy = false;
            self.error = Some("Arka plan işlemi kapandı. Uygulamayı yeniden aç.".into());
        }
    }
    fn start(&mut self) {
        if self.available() && self.ready && self.driver_present && !self.running {
            self.send(Command::Start {
                root: self.settings.root.clone(),
                channel: self.settings.channel,
                profile: self.settings.profile,
                open_discord: self.settings.open_discord,
            });
        }
    }
    fn toggle(&mut self) {
        if self.available() {
            if self.running {
                self.send(Command::Stop);
            } else {
                self.start();
            }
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
        while self.logs.len() > 160 {
            self.logs.pop_front();
        }
    }
    fn flush_settings(&mut self) {
        match self.settings.save(&self.paths.root.join("settings.json")) {
            Ok(()) => {
                self.saved_settings = self.settings.clone();
                self.save_failed = false;
            }
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                self.save_failed = true;
            }
        }
        self.dirty_since = None;
    }

    fn setup(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.label(RichText::new("İlk kurulum").strong().size(18.0));
            ui.label("Bileşenleri hazırlayıp sürücü kurulumunu bir kez tamamla.");
            ui.horizontal_wrapped(|ui| {
                if self.ready {
                    ui.colored_label(GREEN, "✓ Bileşenler hazır");
                } else if ui
                    .add_enabled(
                        self.available(),
                        egui::Button::new("1. Bileşenleri hazırla"),
                    )
                    .clicked()
                {
                    self.send(Command::Prepare);
                }
                if self.driver_present {
                    ui.colored_label(GREEN, "✓ Sürücü kurulu");
                } else if ui
                    .add_enabled(self.available(), egui::Button::new("2. Sürücüyü kur"))
                    .clicked()
                {
                    self.send(Command::Install);
                }
            });
            ui.small("Sürücü kurulumu Windows izni ister. Yeniden başlatma istenirse tamamla.");
            if self.ready
                && !self.driver_present
                && ui
                    .small_button("Kurulumu tamamladım · tekrar kontrol et")
                    .clicked()
            {
                self.driver_present = platform::driver_installed();
            }
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let (title, color) = if self.busy {
            ("İşlem sürüyor", AMBER)
        } else if self.running {
            ("Yönlendirme açık", GREEN)
        } else if !self.ready || !self.driver_present {
            ("Kurulum gerekli", MUTED)
        } else {
            ("Başlamaya hazır", MUTED)
        };
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 5.0, color);
                ui.label(RichText::new(title).size(23.0).strong().color(color));
                if self.busy {
                    ui.spinner();
                }
            });
            ui.label(RichText::new("Yalnızca Discord ve güncelleyicisi").color(MUTED));
            ui.add_space(5.0);
            ui.label(format!(
                "{} · {}",
                self.settings.channel.label(),
                self.settings.profile.label()
            ));
            if self.running {
                let (text, color) = match self.reachable {
                    AccessState::Verified => ("Son bağlantı testi başarılı", GREEN),
                    AccessState::Partial => ("Son bağlantı testi kısmen başarılı", AMBER),
                    AccessState::Failed => ("Son bağlantı testi başarısız · Tanılama'yı aç", AMBER),
                    AccessState::Pending => ("Bağlantı testi bekleniyor", MUTED),
                };
                ui.colored_label(color, text);
            }
        });
        ui.add_space(6.0);
        if !self.running && (!self.ready || !self.driver_present) {
            self.setup(ui);
            return;
        }
        let (button, fill) = if self.running {
            ("Durdur", Color32::from_rgb(154, 60, 79))
        } else {
            ("Başlat", ACCENT)
        };
        if ui
            .add_enabled(
                self.available() && (self.running || (self.ready && self.driver_present)),
                egui::Button::new(RichText::new(button).size(18.0).strong())
                    .fill(fill)
                    .min_size(egui::vec2(ui.available_width(), 50.0)),
            )
            .clicked()
        {
            self.toggle();
        }
        if ui
            .add_enabled(
                self.available() && self.running,
                egui::Button::new("Discord'u aç").min_size(egui::vec2(ui.available_width(), 38.0)),
            )
            .clicked()
        {
            self.send(Command::Launch);
        }
        if !self.running {
            ui.label(
                RichText::new("Başlatmadan önce Discord'dan tamamen çık.")
                    .small()
                    .color(MUTED),
            );
        }
        ui.add_space(4.0);
        if self.settings.close_to_tray && self.tray.is_some() {
            if !self.settings.tray_notice_seen {
                card(ui, |ui| {
                    ui.label("X ile kapattığında uygulama tepside çalışmaya devam eder. Tamamen kapatmak için tepsi menüsündeki “Çıkış ve bağlantıyı kes” seçeneğini kullan.");
                    if ui.small_button("Anladım").clicked() {
                        self.settings.tray_notice_seen = true;
                    }
                });
            } else {
                ui.small("X pencereyi tepsiye gizler; bağlantı devam eder.");
            }
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bağlantı");
        ui.add_enabled_ui(self.available() && !self.running, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Discord sürümü");
                let previous = self.settings.channel;
                egui::ComboBox::from_id_salt("channel")
                    .selected_text(self.settings.channel.label())
                    .show_ui(ui, |ui| {
                        for channel in Channel::ALL {
                            ui.selectable_value(
                                &mut self.settings.channel,
                                channel,
                                channel.label(),
                            );
                        }
                    });
                if previous != self.settings.channel {
                    self.settings.root = self.settings.channel.default_root();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Profil");
                egui::ComboBox::from_id_salt("profile")
                    .selected_text(self.settings.profile.label())
                    .show_ui(ui, |ui| {
                        for profile in Profile::ALL {
                            ui.selectable_value(
                                &mut self.settings.profile,
                                profile,
                                profile.label(),
                            );
                        }
                    });
            });
            ui.small(self.settings.profile.description());
            ui.label("Discord kurulum klasörü");
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.root).desired_width(f32::INFINITY),
            );
            ui.small("Update.exe dosyasını içeren Discord / DiscordPTB / DiscordCanary klasörü.");
        });
        if self.running {
            ui.small("Bağlantı ayarlarını değiştirmek için yönlendirmeyi durdur.");
        }
        ui.separator();
        ui.heading("Günlük kullanım");
        ui.add_enabled_ui(cfg!(windows), |ui| {
            ui.checkbox(
                &mut self.settings.open_discord,
                "Başlatınca Discord'u da aç",
            );
            ui.checkbox(
                &mut self.settings.auto_connect,
                "Uygulama açılınca yönlendirmeyi başlat",
            );
            let previous = self.settings.start_with_windows;
            if ui
                .checkbox(&mut self.settings.start_with_windows, "Windows ile aç")
                .changed()
                && let Err(error) = platform::set_autostart(self.settings.start_with_windows)
            {
                self.settings.start_with_windows = previous;
                self.error = Some(format!(
                    "Windows başlangıç tercihi kaydedilemedi: {error:#}"
                ));
            }
            ui.add_enabled(
                self.settings.start_with_windows && self.tray.is_some(),
                egui::Checkbox::new(
                    &mut self.settings.start_hidden,
                    "Windows ile açılırken tepside başlat",
                ),
            );
            ui.add_enabled(
                self.tray.is_some(),
                egui::Checkbox::new(
                    &mut self.settings.close_to_tray,
                    "X düğmesi pencereyi tepsiye gizlesin",
                ),
            );
        });
        ui.small("Ayarlar otomatik kaydedilir. Otomatik başlatma için Discord kapalı olmalı.");
        if self.save_failed && ui.button("Ayarları tekrar kaydet").clicked() {
            self.flush_settings();
        }
    }

    fn diagnostics(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bağlantı testi");
        ui.label("API, güncelleme manifesti ve CDN erişimini kontrol eder. Ses görüşmesini Discord içinde deneyebilirsin.");
        if ui
            .add_enabled(
                self.available() && self.running,
                egui::Button::new("Bağlantıyı test et"),
            )
            .clicked()
        {
            self.send(Command::Test);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.heading("Günlük");
            if ui.small_button("Kopyala").clicked() {
                ui.ctx()
                    .copy_text(self.logs.iter().cloned().collect::<Vec<_>>().join("\n"));
            }
            if ui
                .add_enabled(self.available(), egui::Button::new("Dosyaları aç").small())
                .clicked()
            {
                self.send(Command::OpenFolder);
            }
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("logs")
                .max_height(200.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for line in &self.logs {
                        ui.label(RichText::new(line).monospace().size(11.0));
                    }
                });
        });
        egui::CollapsingHeader::new("Bileşenler ve onarım").show(ui, |ui| {
            ui.label(format!(
                "ByeDPI {BYEDPI_VERSION} · ProxiFyre {PROXIFYRE_VERSION}"
            ));
            ui.label(if self.driver_present {
                "Sürücü kaydı bulundu; kullanılabilirliği Başlat sırasında sınanır."
            } else {
                "Windows Packet Filter sürücü kaydı bulunamadı."
            });
            ui.add_enabled_ui(self.available() && !self.running, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Bileşenleri doğrula / hazırla").clicked() {
                        self.driver_present = platform::driver_installed();
                        self.send(Command::Prepare);
                    }
                    if ui.button("Sürücü kurulumu / onarımı").clicked() {
                        self.send(Command::Install);
                    }
                });
            });
            ui.small(self.paths.root.display().to_string());
        });
        egui::CollapsingHeader::new("Bağlantı hakkında").show(ui, |ui| {
            ui.label("Discord klasöründeki uygulama ve güncelleyici için TCP/UDP, IPv4/IPv6 yönlendirmesi oluşturulur. Windows'un DNS, hosts ve sistem proxy ayarları değişmez.");
            ui.label("Discord'u normal kullanıcı olarak aç. Yönetici olarak açılan veya seçilen klasörün dışındaki süreçler kapsama girmeyebilir.");
            ui.label("Discord HTTPS alan adları uygulamaya özel DoH ile çözülür. IP hedefli TLS bağlantıları açık SNI alan adıyla düzeltilir; sertifika denetimi korunur. Gizli SNI ve TLS dışı trafik bu düzeltmenin kapsamına girmez.");
            ui.label("Bağlantı testleri yerel köprüyü kullanır; gerçek Discord yönlendirmesinin veya ses görüşmesinin otomatik doğrulaması değildir.");
            ui.label("Durdur ve Çıkış bu uygulamanın ağ süreçlerini kapatır. Paylaşılan Windows Packet Filter sürücüsü kurulu kalır.");
        });
    }
}

impl eframe::App for DiscordDpiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let first_frame = std::mem::replace(&mut self.first_frame, false);
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if focused && !self.focused {
            self.driver_present = platform::driver_installed();
        }
        self.focused = focused;
        let mut initial_ready = false;
        while let Ok(event) = self.backend.events.try_recv() {
            match event {
                Event::Log(message) => self.log(message),
                Event::Error(error) => {
                    self.log(format!("Hata: {error}"));
                    self.error = Some(error);
                    if self.hidden {
                        self.wake.show();
                        self.hidden = false;
                    }
                }
                Event::Ready(ready) => {
                    self.ready = ready;
                    if self.first_ready {
                        initial_ready = true;
                        self.first_ready = false;
                    }
                }
                Event::Running(running) => {
                    self.running = running;
                    if !running {
                        self.reachable = AccessState::Pending;
                    }
                }
                Event::Reachable(reachable) => self.reachable = reachable,
                Event::Busy(busy) => self.busy = busy,
            }
        }
        if initial_ready && self.settings.auto_connect && self.available() {
            if self.ready && self.driver_present {
                self.start();
            } else {
                self.error = Some("Otomatik başlatma için önce ilk kurulumu tamamla.".into());
            }
        }
        if self.initial_hide && !self.first_ready && first_frame {
            // eframe shows the native window after its first paint. Hide only
            // on the following frame so that initial show cannot override us.
            self.wake.repaint();
        } else if self.initial_hide && !self.first_ready {
            if self.error.is_none() && self.ready && self.driver_present {
                self.hidden = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.wake.repaint();
            }
            self.initial_hide = false;
        }
        while let Ok(action) = self.actions.try_recv() {
            match action {
                Action::Show => {
                    self.hidden = false;
                    self.wake.show();
                }
                Action::Toggle => self.toggle(),
                Action::Launch if self.available() && self.running => self.send(Command::Launch),
                Action::Launch => (),
                Action::Exit => {
                    self.exiting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.exiting
            && self.settings.close_to_tray
            && self.tray.is_some()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
            self.settings.tray_notice_seen = true;
            self.wake.repaint();
        }
        if let Some(tray) = &mut self.tray {
            tray.update(self.running, self.busy, self.ready && self.driver_present);
        }
        if self.hidden {
            if self.settings != self.saved_settings {
                self.flush_settings();
            }
            return;
        }
        egui::TopBottomPanel::top("navigation")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(27, 31, 42))
                    .inner_margin(20.0),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Discord DPI").strong().size(25.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .small()
                                .color(MUTED),
                        );
                    });
                });
                ui.label(RichText::new("Discord için uygulamaya özel bağlantı").color(MUTED));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.page, Page::Home, "Başlangıç");
                    ui.selectable_value(&mut self.page, Page::Settings, "Ayarlar");
                    ui.selectable_value(&mut self.page, Page::Diagnostics, "Tanılama");
                });
            });
        egui::TopBottomPanel::bottom("footer")
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 10)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Yalnızca Discord · TCP + UDP")
                            .small()
                            .color(MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("Çıkış")
                            .on_hover_text("Bağlantıyı kesip uygulamayı tamamen kapat")
                            .clicked()
                        {
                            self.exiting = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(19, 22, 30))
                    .inner_margin(20.0),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("page", self.page as u8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if !cfg!(windows) {
                            ui.colored_label(
                                AMBER,
                                "Arayüz önizlemesi · Bağlantı için Windows 10/11 x64 gerekir.",
                            );
                        }
                        if let Some(error) = &self.startup_error {
                            ui.colored_label(Color32::LIGHT_RED, error);
                        }
                        if let Some(error) = self.error.clone() {
                            card(ui, |ui| {
                                ui.colored_label(Color32::LIGHT_RED, error);
                                if ui.small_button("Kapat").clicked() {
                                    self.error = None;
                                }
                            });
                        }
                        match self.page {
                            Page::Home => self.home(ui),
                            Page::Settings => self.settings_page(ui),
                            Page::Diagnostics => self.diagnostics(ui),
                        }
                    });
            });
        if !self.hidden
            && !ctx.input(|i| {
                i.viewport().minimized.unwrap_or(false) || i.viewport().maximized.unwrap_or(false)
            })
        {
            ctx.input(|i| {
                if let Some(rect) = i.viewport().inner_rect {
                    let size = rect.size();
                    if size.x >= 460.0 && size.y >= 460.0 {
                        self.settings.window_size = [size.x, size.y];
                    }
                }
                if let Some(rect) = i.viewport().outer_rect {
                    self.settings.window_position = Some([rect.min.x, rect.min.y]);
                }
            });
        }
        if self.settings != self.saved_settings && !self.save_failed {
            if self.dirty_since.is_none() {
                self.dirty_since = Some(Instant::now());
                self.wake.after(Duration::from_millis(500));
            }
            let since = self.dirty_since.unwrap();
            if since.elapsed() >= Duration::from_millis(500) {
                self.flush_settings();
            }
        }
    }
}
impl Drop for DiscordDpiApp {
    fn drop(&mut self) {
        if self.settings != self.saved_settings {
            self.flush_settings();
        }
    }
}
fn card(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::from_rgb(27, 31, 42))
        .corner_radius(10.0)
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width().max(0.0));
            contents(ui);
        });
}
