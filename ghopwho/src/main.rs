//! `ghopwho`: what is this address, in a window. `ghopwho [--theme dark|light] [input]`.

// A release build is a window program without a console; a debug build keeps the console
// for panics.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod icon;
mod lookup;
mod okhsl;
mod paint;
mod report;
mod route;
mod theme;

use eframe::egui;

fn main() -> eframe::Result {
    let mut config = config::load();
    let mut input = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--theme" {
            match args.next().as_deref().and_then(theme::Theme::preset) {
                Some(theme) => config.theme = theme,
                None => config
                    .problems
                    .push("--theme takes `dark` or `light`".into()),
            }
        } else {
            input = Some(arg);
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(hopwho_core::NAME)
            .with_inner_size([1240.0, 860.0])
            .with_min_inner_size([1000.0, 480.0])
            .with_icon(icon::data()),
        ..Default::default()
    };
    eframe::run_native(
        hopwho_core::NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, config, input)))),
    )
}
