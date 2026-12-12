#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod inspector_ui;

use std::path::PathBuf;

use app::ScrubberApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 760.0])
            .with_min_inner_size([900.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "JPEG Metadata & C2PA Scrubber",
        options,
        Box::new(|_cc| Ok(Box::new(ScrubberApp::new(initial_paths)))),
    )
}
