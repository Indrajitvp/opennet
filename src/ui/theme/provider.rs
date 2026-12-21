//! Theme context: holds the user's chosen mode and exposes a toggle.
//! There is exactly ONE theme context in the app.

use dioxus::prelude::*;

use super::palette::ThemeFamily;
use super::prefs;

/// User-selectable appearance. Exactly three modes; no other variants,
/// accent presets or special editions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    /// Follows the OS light/dark setting (live, via `prefers-color-scheme`).
    #[default]
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    /// All modes in picker order.
    pub const ALL: [ThemeMode; 3] = [Self::Light, Self::Dark, Self::Auto];
    /// Picker label: "Light" / "Dark" / "Auto".
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
    /// Value written to the root `data-theme` attribute ("light"/"dark"/"auto").
    pub const fn attr(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
    /// Next mode for a single toggle button (Auto → Light → Dark → Auto).
    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::Auto,
        }
    }
}

/// Copyable handle returned by `use_theme`.
#[derive(Clone, Copy, PartialEq)]
pub struct ThemeHandle {
    /// Active mode; read it to render a settings selector.
    pub mode: Signal<ThemeMode>,
    /// Active colour family (Sage / Blue).
    pub family: Signal<ThemeFamily>,
}

impl ThemeHandle {
    /// Sets the mode and persists it (see `prefs`).
    pub fn set(&mut self, mode: ThemeMode) {
        if *self.mode.peek() != mode {
            self.mode.set(mode);
            prefs::save_mode(mode);
            crate::background::refresh_widgets(false);
        }
    }
    /// Sets the colour family and persists it.
    pub fn set_family(&mut self, family: ThemeFamily) {
        if *self.family.peek() != family {
            self.family.set(family);
            prefs::save_family(family);
            crate::background::refresh_widgets(false);
        }
    }
    /// Cycles to `ThemeMode::next` and persists.
    pub fn toggle(&mut self) {
        let next = self.mode.peek().next();
        self.set(next);
    }
}

/// Loads the saved mode synchronously before first paint (no flash of the
/// wrong theme), provides `ThemeHandle` via context, and renders a root `div`
/// with `data-theme` set from the mode around `children`.
#[component]
pub fn ThemeProvider(children: Element) -> Element {
    let mode = use_signal(prefs::load_mode);
    let family = use_signal(prefs::load_family);
    use_context_provider(|| ThemeHandle { mode, family });
    rsx! {
        div {
            class: "ui-theme",
            "data-theme": mode().attr(),
            "data-family": family().attr(),
            {children}
        }
    }
}

/// Returns the theme handle. Panics if called outside `ThemeProvider`.
pub fn use_theme() -> ThemeHandle {
    use_context::<ThemeHandle>()
}
