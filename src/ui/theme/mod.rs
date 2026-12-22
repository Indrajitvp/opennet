//! Theme: semantic colour palettes (light/dark), layout tokens, CSS-variable
//! emission, and the provider/hook that holds the active mode.
//!
//! Colours are exposed to the webview as CSS custom properties (`--c-*`), so a
//! mode or theme switch only flips `data-theme` / `data-light` / `data-dark`
//! attributes on the root element; no component re-renders to recolour.

pub mod css;
pub mod fonts;
pub mod metrics;
pub mod palette;
pub mod prefs;
pub mod provider;
#[cfg(test)]
mod selection_tests;
pub mod tokens;

pub use fonts::Font;
pub use palette::{Category, Palette, Scheme, ThemeEntry, Tone, CATALOG};
pub use prefs::Appearance;
pub use provider::{use_theme, ThemeHandle, ThemeMode, ThemeProvider};
pub use tokens::{Elevation, FontSize, FontWeight, Radius, Space};
