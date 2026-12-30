#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod artwork;
mod catalog;
mod config;
mod crash_log;
mod crypto;
mod db;
mod m3u;
mod model;
mod pairing;
mod player;
mod portable;
mod subtitles;
mod ui;
mod updater;
mod xmltv;
mod xtream;

#[cfg(test)]
mod tests;

use crate::config::ConfigStore;
use crate::crash_log::CrashLogManager;
use crate::portable::PortablePaths;
use crate::ui::WelingtonIptvApp;
use std::sync::Arc;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/app_icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let paths = PortablePaths::resolve();
    CrashLogManager::install_panic_hook(paths.crash_logs_dir.clone());

    let pre_cfg = ConfigStore::load(&paths);
    let win_w = pre_cfg.data.settings.window_width.clamp(900.0, 2560.0);
    let win_h = pre_cfg.data.settings.window_height.clamp(600.0, 1440.0);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Welington IPTV Player — Windows Portable")
        .with_inner_size([win_w, win_h])
        .with_min_inner_size([480.0, 280.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Welington IPTV Player",
        options,
        Box::new(move |cc| Ok(Box::new(WelingtonIptvApp::new(cc, paths)))),
    )
}
