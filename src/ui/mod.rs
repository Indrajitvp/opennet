//! Design system shared by every feature: theme tokens, reusable primitives
//! and the app shell (tab bar, top bar, screen scaffold, routing).
//!
//! Rules for features:
//! - Never hard-code colours, spacing or radii; use `theme` tokens or a primitive.
//! - Never write inline layout CSS for cards, rows, badges, sheets, etc.; use
//!   the matching primitive from `primitives`.
//! - Screens are wrapped in `layout::Screen`, never a bare `div`.

// Lints relaxed: re-exports are unused until every feature is wired.
#[allow(unused, clippy::all, clippy::pedantic)]
pub mod layout;
pub mod motion;
#[allow(unused, clippy::all, clippy::pedantic)]
pub mod patterns;
#[allow(unused, clippy::all, clippy::pedantic)]
pub mod primitives;
#[allow(unused, clippy::all, clippy::pedantic)]
pub mod stylesheet;
#[allow(unused, clippy::all, clippy::pedantic)]
pub mod theme;

// Convenience re-exports so features can `use crate::ui::*;`.

#[allow(unused_imports)]
pub use layout::{Route, Screen, TopBar};
#[allow(unused_imports)]
pub use motion::CountUp;
#[allow(unused_imports)]
pub use patterns::*;
#[allow(unused_imports)]
pub use primitives::*;
#[allow(unused_imports)]
pub use theme::{use_theme, Elevation, FontSize, FontWeight, Radius, Space, Tone};
