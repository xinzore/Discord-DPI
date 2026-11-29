use eframe::egui;

#[derive(Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Action {
    Show,
    Toggle,
    Launch,
    Exit,
}

#[derive(Clone)]
pub struct Wake {
    context: egui::Context,
    #[cfg(windows)]
    hwnd: usize,
}

impl Wake {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get() as usize,
                _ => 0,
            }
        };
        Self {
            context: cc.egui_ctx.clone(),
            #[cfg(windows)]
            hwnd,
        }
    }
    pub fn repaint(&self) {
        self.context.request_repaint();
        #[cfg(windows)]
        unsafe {
            // Hidden Win32 windows do not receive RedrawWindow requests. Post
            // an explicit paint to wake eframe for tray commands without polling.
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_PAINT};
            PostMessageW(self.hwnd as _, WM_PAINT, 0, 0);
        }
    }
    pub fn show(&self) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindowAsync};
            ShowWindowAsync(self.hwnd as _, SW_RESTORE);
        }
        self.context
            .send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.context
            .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        self.context.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.repaint();
    }
    pub fn after(&self, duration: std::time::Duration) {
        let wake = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(duration);
            wake.repaint();
        });
    }
}

/// A simple original connection symbol, shared by the window and tray.
pub fn icon() -> egui::IconData {
    let mut rgba = vec![0; 32 * 32 * 4];
    for y in 0..32_i32 {
        for x in 0..32_i32 {
            let dx = (x - 16).abs();
            let dy = (y - 16).abs();
            if dx * dx + dy * dy < 225 {
                let link = ((x - 11).pow(2) + (y - 16).pow(2) - 25).abs() < 16
                    || ((x - 21).pow(2) + (y - 16).pow(2) - 25).abs() < 16
                    || ((14..=18).contains(&x) && (15..=17).contains(&y));
                let color = if link {
                    [255, 255, 255, 255]
                } else {
                    [88, 101, 242, 255]
                };
                let i = (y as usize * 32 + x as usize) * 4;
                rgba[i..i + 4].copy_from_slice(&color);
            }
        }
    }
    egui::IconData {
        rgba,
        width: 32,
        height: 32,
    }
}

#[cfg(windows)]
pub struct Tray {
    icon: tray_icon::TrayIcon,
    toggle: tray_icon::menu::MenuItem,
    launch: tray_icon::menu::MenuItem,
    previous: Option<(bool, bool, bool)>,
}

#[cfg(windows)]
impl Tray {
    pub fn new(wake: Wake, sender: std::sync::mpsc::Sender<Action>) -> anyhow::Result<Self> {
        use tray_icon::{
            MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
            menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
        };
        let menu = Menu::new();
        let open = MenuItem::with_id("open", "Aç", true, None);
        let toggle = MenuItem::with_id("toggle", "Başlat", false, None);
        let launch = MenuItem::with_id("launch", "Discord'u aç", false, None);
        let exit = MenuItem::with_id("exit", "Çıkış ve bağlantıyı kes", true, None);
        menu.append_items(&[
            &open,
            &PredefinedMenuItem::separator(),
            &toggle,
            &launch,
            &PredefinedMenuItem::separator(),
            &exit,
        ])?;
        let data = icon();
        let icon = TrayIconBuilder::new()
            .with_tooltip("Discord DPI · Durduruldu")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(tray_icon::Icon::from_rgba(
                data.rgba,
                data.width,
                data.height,
            )?)
            .build()?;
        let tray_wake = wake.clone();
        let tray_sender = sender.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                let _ = tray_sender.send(Action::Show);
                tray_wake.show();
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let action = match event.id.0.as_str() {
                "open" => Action::Show,
                "toggle" => Action::Toggle,
                "launch" => Action::Launch,
                "exit" => Action::Exit,
                _ => return,
            };
            if matches!(action, Action::Show) {
                wake.show();
            }
            let _ = sender.send(action);
            wake.repaint();
        }));
        Ok(Self {
            icon,
            toggle,
            launch,
            previous: None,
        })
    }

    pub fn update(&mut self, running: bool, busy: bool, ready: bool) {
        let state = (running, busy, ready);
        if self.previous == Some(state) {
            return;
        }
        self.previous = Some(state);
        self.toggle
            .set_text(if running { "Durdur" } else { "Başlat" });
        self.toggle.set_enabled(!busy && (running || ready));
        self.launch.set_enabled(running && !busy);
        let status = if busy {
            "İşlem sürüyor"
        } else if running {
            "Yönlendirme açık"
        } else {
            "Durduruldu"
        };
        let _ = self
            .icon
            .set_tooltip(Some(format!("Discord DPI · {status}")));
    }
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn new(_: Wake, _: std::sync::mpsc::Sender<Action>) -> anyhow::Result<Self> {
        anyhow::bail!("Sistem tepsisi Windows sürümünde kullanılabilir.")
    }
    pub fn update(&mut self, _: bool, _: bool, _: bool) {}
}
