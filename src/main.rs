#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod app;
mod assets;
mod look;

use gpui_kit::prelude::*;
use gpui_kit::{Decorations, px, size};

const START: [f32; 2] = [1280.0, 800.0];
const MIN: [f32; 2] = [900.0, 640.0];

fn main() {
    // Files and folders on the command line, as when the system opens them with Bollino.
    let open: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    gpui_kit::application().with_assets(assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        look::apply(&bollino::config::Config::load(), 1.0, cx);
        look::use_system_font(cx);
        app::bind_keys(cx);
        // With its window closed the program ends, on a Mac as well.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        // The identifier ties the window to bollino.desktop, and so to its icon.
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut options = look::window_options("bollino", "Bollino", START, MIN, cx);
        #[cfg(target_os = "linux")]
        if let Ok(icon) = image::load_from_memory(include_bytes!("../assets/icon-256.png")) {
            options.icon = Some(std::sync::Arc::new(icon.into_rgba8()));
        }
        let window = gpui_kit::open_window(options, cx, move |window, cx| {
            // An X11 desktop without a compositor puts its own frame and no shadow: that room is given back.
            if cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Server) {
                window.resize(size(px(START[0]), px(START[1])));
            }
            cx.new(|cx| app::App::new(open, window, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(e) = window.await {
                eprintln!("Bollino: {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
