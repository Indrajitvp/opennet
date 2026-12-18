// Release builds on Windows open no console window; debug builds keep it for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! opennet: the open-source SASTRA student app.
//!
//! Layout:
//! - `ui`: design system + app shell (theme, primitives, routing, tab bar).
//! - `screens`: one component per route (placeholders until each feature lands).
//! - `features`: one folder per feature (model / logic / service / state / ui).
//! - `core`: platform services that are not a feature (captcha OCR, logging).
//! - `background`: work that runs while the app is closed (Android).

#![allow(non_snake_case)]

mod background;
mod core;
mod farewell;
mod features;
mod screens;
mod ui;

fn main() {
    core::init_logging();
    // `opennet --bg ...`: preview a background job on desktop, then exit.
    #[cfg(not(target_os = "android"))]
    if let Some(code) = background::preview::from_args() {
        std::process::exit(code);
    }
    launch();
}

#[cfg(target_os = "android")]
fn launch() {
    if cfg!(feature = "farewell") {
        dioxus::launch(farewell::FarewellRoot);
    } else {
        dioxus::launch(ui::layout::AppRoot);
    }
}

/// Desktop window: our title and icon instead of Dioxus' defaults ("Dioxus
/// App" and the Dioxus logo), and no menu bar (its Window / Edit menus are
/// Dioxus' default; copy and paste work without it).
#[cfg(not(target_os = "android"))]
fn launch() {
    use dioxus::mobile::{icon_from_memory, tao::window::Icon, Config, WindowBuilder};

    let mut config = Config::new()
        .with_window(WindowBuilder::new().with_title("opennet"))
        .with_menu(None);
    match icon_from_memory::<Icon>(include_bytes!("../assets/icons/256x256.png")) {
        Ok(icon) => config = config.with_icon(icon),
        Err(err) => log::warn!("window icon: {err}"),
    }
    let root = if cfg!(feature = "farewell") {
        farewell::FarewellRoot
    } else {
        ui::layout::AppRoot
    };
    dioxus::LaunchBuilder::new().with_cfg(config).launch(root);
}
