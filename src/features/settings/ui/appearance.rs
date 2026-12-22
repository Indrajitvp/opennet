use dioxus::prelude::*;

use super::super::model::{RowKind, SectionSpec};
use super::super::state::SettingsState;
use super::super::theme_draft::{shown_themes, theme_summary, Draft};
use super::row::SettingRow;
use super::theme_gallery::{self, SwatchStrip, ThemeGallery};
use crate::ui::primitives::{Card, ListRow, Section};
use crate::ui::theme::{use_theme, ThemeMode, Tone};
use crate::ui::ThemeModePicker;

/// Appearance: `ThemeModePicker` (Auto · Light · Dark, applies at once), the
/// current theme, typeface and mode with swatches, a "Change theme" row that
/// opens the `ThemeGallery` sheet, then generic rows.
#[component]
pub fn AppearanceSection(spec: SectionSpec, state: SettingsState) -> Element {
    let theme = use_theme();
    let saved = (theme.appearance)();
    let mut open = use_signal(|| false);
    let mut draft = use_signal(|| Draft::new(&saved, true));
    let error = use_signal(|| None::<String>);
    let toast = state.toast;
    let generic: Vec<_> = spec
        .rows
        .iter()
        .filter(|r| r.kind != RowKind::Custom)
        .copied()
        .collect();
    let swatches: Vec<&'static str> = shown_themes(&saved).iter().map(|e| e.id).collect();
    let mode_note = match saved.mode {
        ThemeMode::Auto => "Follows your phone's light or dark setting",
        ThemeMode::Light => "Always light",
        ThemeMode::Dark => "Always dark",
    };
    let details = format!("{} · {}", saved.font.label(), mode_note);
    let change = move |_| {
        // Every opening starts from what is saved, never from an old draft.
        let current = *theme.appearance.peek();
        let mut error = error;
        spawn(async move {
            let system_dark = match current.mode {
                ThemeMode::Auto => theme_gallery::system_prefers_dark().await,
                ThemeMode::Dark => true,
                ThemeMode::Light => false,
            };
            draft.set(Draft::new(&current, system_dark));
            error.set(None);
            open.set(true);
        });
    };
    rsx! {
        Section { title: spec.title,
            style { "{theme_gallery::CSS}" }
            Card {
                ThemeModePicker {
                    on_error: move |e: String| {
                        toast.show(format!("Couldn't save the mode: {e}"), Tone::Danger);
                    },
                }
            }
            Card { padded: false,
                ListRow {
                    title: theme_summary(&saved),
                    subtitle: details,
                    trailing: rsx! {
                        SwatchStrip { ids: swatches }
                    },
                }
                ListRow { title: "Change theme", onclick: change }
            }
            if !generic.is_empty() {
                Card { padded: false,
                    for row in generic {
                        SettingRow { key: "{row.title}", spec: row, state }
                    }
                }
            }
            ThemeGallery { open, draft, error }
        }
    }
}
