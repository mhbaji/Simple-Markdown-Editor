// Sembunyikan jendela konsol pada build rilis Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod doc;
mod highlight;
mod preview;
mod tree;
mod viewer;

use eframe::egui;

fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args_os().skip(1).map(std::path::PathBuf::from).collect();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Simple Editor Markdown")
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([640.0, 400.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Simple Editor Markdown",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))),
    )
}
