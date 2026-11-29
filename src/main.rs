#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod backend;
mod bridge;
mod dependencies;
mod discord;
mod dns;
mod engine;
mod platform;
mod routing;
mod tls;
mod updater;

fn main() -> eframe::Result {
    let _instance = platform::single_instance();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([620.0, 790.0])
            .with_min_inner_size([560.0, 740.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Discord DPI",
        options,
        Box::new(move |cc| Ok(Box::new(app::DiscordDpiApp::new(cc, _instance)))),
    )
}
