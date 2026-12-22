//! Theme context: holds the user's chosen appearance and exposes setters.
//! There is exactly ONE theme context in the app.

use dioxus::prelude::*;

use super::fonts::Font;
use super::prefs::{self, Appearance};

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
    /// The active choice; read it to render a settings selector.
    pub appearance: Signal<Appearance>,
}

impl ThemeHandle {
    /// Active mode.
    pub fn mode(&self) -> ThemeMode {
        self.appearance.read().mode
    }

    /// Saves `next` once and, only if that worked, applies it and refreshes
    /// the widgets. On failure the previous choice stays in force and the
    /// error is returned for the caller to show.
    pub fn apply(&mut self, next: Appearance) -> std::io::Result<()> {
        let next = next.normalized();
        if *self.appearance.peek() == next {
            return Ok(());
        }
        prefs::save(&next)?;
        self.appearance.set(next);
        crate::background::refresh_widgets(false);
        Ok(())
    }

    /// Like [`ThemeHandle::apply`] for a control that has no place to show an
    /// error yet: a failed save is logged and nothing changes.
    fn apply_logged(&mut self, next: Appearance) {
        if let Err(e) = self.apply(next) {
            log::warn!("theme: could not save appearance: {e}");
        }
    }

    /// Sets the mode and persists it.
    pub fn set(&mut self, mode: ThemeMode) {
        let next = Appearance {
            mode,
            ..*self.appearance.peek()
        };
        self.apply_logged(next);
    }

    /// Sets the theme used in the light slot and/or the dark slot, in one write.
    pub fn set_themes(&mut self, light: Option<&'static str>, dark: Option<&'static str>) {
        let current = *self.appearance.peek();
        let next = Appearance {
            light: light.unwrap_or(current.light),
            dark: dark.unwrap_or(current.dark),
            ..current
        };
        self.apply_logged(next);
    }

    /// Cycles to `ThemeMode::next` and persists.
    pub fn toggle(&mut self) {
        let next = self.mode().next();
        self.set(next);
    }
}

/// Loads the saved appearance synchronously before first paint (no flash of
/// the wrong theme), provides `ThemeHandle` via context, and renders a root
/// `div` carrying `data-theme` (mode), `data-light` and `data-dark` (the chosen
/// themes) and, only when the person overrides the typeface, `data-font`.
/// The app root and the farewell build both use this one provider.
#[component]
pub fn ThemeProvider(children: Element) -> Element {
    let appearance = use_signal(prefs::load);
    use_context_provider(|| ThemeHandle { appearance });
    let choice = appearance();
    rsx! {
        div {
            class: "ui-theme",
            "data-theme": choice.mode.attr(),
            "data-light": choice.light,
            "data-dark": choice.dark,
            "data-font": (choice.font != Font::Auto).then(|| choice.font.attr()),
            {children}
        }
    }
}

/// Returns the theme handle. Panics if called outside `ThemeProvider`.
pub fn use_theme() -> ThemeHandle {
    use_context::<ThemeHandle>()
}
