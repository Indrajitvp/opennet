//! Settings: data-driven list of sections and rows (theme, account, prefs,
//! storage, about).

pub mod model;
pub mod service;
pub mod state;
pub mod theme_draft;
pub mod ui;

pub use ui::SettingsScreen;
