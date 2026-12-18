use dioxus::prelude::*;

use super::super::model::SectionSpec;
use super::super::state::SettingsState;
use super::row::SettingRow;
use crate::features::app_update::UpdatesRows;
use crate::features::campus_map::ui::sim_sheet::{set_simulator_enabled, simulator_enabled};
use crate::ui::primitives::{Card, IconName, ListRow, Section, Switch};

/// App: update rows, then the spec's developer rows (sync status,
/// notification tests) and the map's location-simulator switch, folded
/// behind "Developer tools".
#[component]
pub fn AppSection(spec: SectionSpec, state: SettingsState) -> Element {
    let mut developer = use_signal(|| false);
    let mut simulator = use_signal(simulator_enabled);
    rsx! {
        Section { title: spec.title,
            Card { padded: false,
                UpdatesRows {}
                ListRow {
                    title: "Developer tools",
                    subtitle: "Sync status, notification tests, location simulator",
                    leading: IconName::Settings,
                    value: if developer() { "Hide" } else { "Show" },
                    chevron: false,
                    onclick: move |_| developer.toggle(),
                }
                if developer() {
                    for row in spec.rows.iter().copied() {
                        SettingRow { key: "{row.title}", spec: row, state }
                    }
                    ListRow {
                        title: "Location simulator on the map",
                        subtitle: "Teleport, walk routes, share a test position with friends",
                        leading: IconName::Map,
                        chevron: false,
                        trailing: rsx! {
                            Switch {
                                checked: simulator(),
                                label: "Location simulator on the map",
                                onchange: move |on: bool| {
                                    simulator.set(on);
                                    set_simulator_enabled(on);
                                },
                            }
                        },
                    }
                }
            }
        }
    }
}
