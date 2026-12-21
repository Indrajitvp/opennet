//! Mess menu. No screen or tab of its own: the primary UI is `MessCard` on
//! the home dashboard (current / next meal), and tapping it opens
//! `MessWeekSheet` (full week, odd/even).
//! Not yet wired into main.rs or the home screen.
//!
//! Layering: `model` (plain data) <- `logic` (pure; `now` and holidays
//! passed in) <- `service` (IO: Supabase, file cache, prefs) <- `state`
//! (Dioxus signals + actions, provided app-wide) <- `ui` (components only).

pub mod logic;
pub mod model;
pub mod service;
pub mod state;
pub mod ui;
pub mod widget;

pub use state::{use_mess, use_mess_provider, MessState};
pub use ui::{MessCard, MessWeekSheet};
