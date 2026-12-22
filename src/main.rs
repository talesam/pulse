//! Pulse: one tap, perfect timing.

mod app;
mod canvas;
mod catalog;
mod customize;
mod draw;
mod engine;
mod focus_mode;
mod game;
mod menu;
mod preferences;
mod progress;
mod random;
mod ranking;
mod ranking_api;
mod shape;
mod share;
mod sound;
mod text;

use std::path::PathBuf;

use adw::prelude::*;
use gtk::glib;

const APP_ID: &str = "org.talesam.Pulse";
const FONT: &str = "pulse-game/fonts/Rubik-Bold.ttf";

/// The `share` directory beside the `bin` the program runs from.
fn share_directory() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.parent()?.join("share")))
        .unwrap_or_else(|| "/usr/share".into())
}

fn main() -> glib::ExitCode {
    let share = share_directory();
    if let Err(error) = text::init(&share) {
        eprintln!("translations: {error}");
    }
    let application = adw::Application::builder().application_id(APP_ID).build();
    application.connect_startup(move |_| {
        let font = share.join(FONT);
        if let Err(error) = pangocairo::FontMap::default().add_font_file(&font) {
            eprintln!("{}: {error}", font.display());
        }
        // A copy that is not installed finds its icons too.
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_search_path(share.join("icons"));
        }
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    });
    application.connect_activate(|application| {
        if let Some(window) = application.active_window() {
            window.present();
        } else {
            app::App::start(application);
        }
    });
    application.run()
}
