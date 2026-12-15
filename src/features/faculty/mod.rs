//! Faculty directory from the public SASTRA site (no login). sastrakit does
//! not store it, so the app keeps its own copy on disk for a month and checks
//! for a newer one in the background after that (see `service`). Layering:
//! `service` (scraper calls, disk cache, search) <- `ui`.

pub mod service;
pub mod ui;

pub use ui::screen::FacultyScreen;
