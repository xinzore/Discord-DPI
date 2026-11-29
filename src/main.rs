#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod backend;
mod bridge;
mod dependencies;
mod desktop;
mod discord;
mod dns;
mod engine;
mod platform;
mod routing;
mod settings;
mod tls;
mod updater;

fn main() -> eframe::Result {
    let instance = match platform::single_instance() {
        Ok(Some(instance)) => Ok(instance),
        Ok(None) => return Ok(()),
        Err(error) => Err(error),
    };
    let path = dependencies::Paths::new().root.join("settings.json");
    let (settings, settings_error) = match settings::Settings::load(&path) {
        Ok(settings) => (settings, None),
        Err(error) => {
            // Preserve malformed settings before allowing a fresh file to be saved.
            let backup = path.with_extension(format!(
                "invalid-{}.json",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ));
            let recovery = std::fs::rename(&path, &backup);
            let message = match recovery {
                Ok(()) => format!(
                    "{error:#} Önceki dosya {} olarak korundu; varsayılan ayarlar açıldı.",
                    backup.display()
                ),
                Err(backup_error) => format!("{error:#} Yedekleme de başarısız: {backup_error}."),
            };
            (settings::Settings::default(), Some(message))
        }
    };
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size(settings.window_size)
        .with_min_inner_size([460.0, 460.0])
        .with_icon(desktop::icon());
    if let Some(position) = settings.window_position {
        viewport = viewport.with_position(position);
    }
    let autostart = std::env::args_os().any(|arg| arg == "--autostart");
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Discord DPI",
        options,
        Box::new(move |cc| {
            platform::ensure_window_visible(cc);
            Ok(Box::new(app::DiscordDpiApp::new(
                cc,
                instance,
                settings,
                settings_error,
                autostart,
            )))
        }),
    )
}
