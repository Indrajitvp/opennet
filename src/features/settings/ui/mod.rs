//! Settings UI: one screen iterating `model::sections()`, a generic row, and a
//! file per section for anything beyond the generic row patterns.

mod account;
mod app;
mod appearance;
mod campus_check;
mod notifications;
mod row;
mod screen;
mod sign_out;
mod theme_gallery;

pub use screen::SettingsScreen;
