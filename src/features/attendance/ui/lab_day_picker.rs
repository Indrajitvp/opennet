//! Lab-day chooser.

use dioxus::prelude::*;

use crate::features::academic_calendar::logic::format::weekday_name;
use crate::features::attendance::model::Weekday;
use crate::ui::primitives::{Button, Sheet, Stack, TabItem, Tabs, TabsVariant, Text, TextVariant};
use crate::ui::theme::Space;

/// Sheet with pill tabs of the lab's scheduled days. Save hands the chosen
/// day to `on_save`, which writes the timetable's lab-day pick (shared with
/// the Timetable tab) and recomputes the plans. Save stays off until a day
/// is chosen.
#[component]
pub fn LabDayPicker(
    course_code: String,
    course_name: String,
    options: Vec<Weekday>,
    selected: Option<Weekday>,
    on_save: EventHandler<Weekday>,
    on_close: EventHandler<()>,
) -> Element {
    let mut draft = use_signal(|| selected);
    let items: Vec<TabItem> = options
        .iter()
        .map(|d| TabItem {
            key: weekday_name(*d).to_string(),
            label: weekday_name(*d).to_string(),
        })
        .collect();
    let chosen = draft();
    let selected_key = chosen.map(weekday_name).unwrap_or_default().to_string();
    rsx! {
        Sheet {
            open: true,
            on_close,
            title: "Your lab day",
            footer: rsx! {
                Button {
                    label: "Save",
                    full_width: true,
                    disabled: chosen.is_none(),
                    onclick: move |_| {
                        if let Some(day) = *draft.peek() {
                            on_save.call(day);
                            on_close.call(());
                        }
                    },
                }
            },
            Stack { gap: Space::Md,
                Text { variant: TextVariant::Body, "{course_name}" }
                Text { variant: TextVariant::Caption,
                    "{course_code} is listed on more than one day. Pick the day your batch attends; the Timetable tab uses the same choice."
                }
                Tabs {
                    items,
                    selected: selected_key,
                    variant: TabsVariant::Pill,
                    equal_width: true,
                    onchange: move |k: String| {
                        let day = options.iter().copied().find(|d| weekday_name(*d) == k);
                        draft.set(day);
                    },
                }
            }
        }
    }
}
