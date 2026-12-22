use dioxus::prelude::*;

use super::super::model::{RowKind, SectionSpec};
use super::super::state::SettingsState;
use super::row::SettingRow;
use crate::ui::primitives::{Card, Section};
use crate::ui::{ThemeFamilyPicker, ThemeModePicker};

/// Appearance: `ThemeModePicker` (Auto · Light · Dark), `ThemeFamilyPicker`
/// (the theme catalogue, until the gallery), then generic rows.
#[component]
pub fn AppearanceSection(spec: SectionSpec, state: SettingsState) -> Element {
    let generic: Vec<_> = spec
        .rows
        .iter()
        .filter(|r| r.kind != RowKind::Custom)
        .copied()
        .collect();
    rsx! {
        Section { title: spec.title,
            Card { ThemeModePicker {} }
            Card { ThemeFamilyPicker {} }
            if !generic.is_empty() {
                Card { padded: false,
                    for row in generic {
                        SettingRow { key: "{row.title}", spec: row, state }
                    }
                }
            }
        }
    }
}
