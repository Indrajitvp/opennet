//! Sheet to change one weekly slot: pick a course, mark it free, or go back
//! to the portal timetable.

use dioxus::prelude::*;

use crate::features::timetable::model::{Course, SlotOverrideKind};
use crate::ui::theme::Space;
use crate::ui::{Icon, IconName, ListRow, Sheet, Stack, Text, TextVariant};

/// Lists registered courses + "Free"; "Use the portal timetable" when this
/// slot was changed. Picking one saves it for every week.
#[component]
pub fn SlotEditorSheet(
    /// E.g. "Every Wednesday · 10:00–10:50".
    slot_label: String,
    courses: Vec<Course>,
    /// Course code shown in the slot now, `None` when free.
    showing: Option<String>,
    /// The student's change for this slot, if any.
    current: Option<SlotOverrideKind>,
    on_save: EventHandler<Option<SlotOverrideKind>>,
    on_close: EventHandler<()>,
) -> Element {
    let check = || rsx! { Icon { name: IconName::Check, size: 18 } };
    rsx! {
        Sheet {
            open: true,
            on_close,
            title: "Change class",
            Stack { gap: Space::Sm,
                Text { variant: TextVariant::Caption,
                    "{slot_label}. Use this when the portal timetable is wrong; it changes this hour every week."
                }
                div {
                    for course in courses {
                        {
                            let code = course.code.clone();
                            let here = showing.as_deref() == Some(code.as_str());
                            rsx! {
                                ListRow {
                                    key: "{code}",
                                    title: course.name.clone(),
                                    subtitle: code.clone(),
                                    trailing: here.then(check),
                                    chevron: false,
                                    onclick: move |_| {
                                        on_save.call(Some(SlotOverrideKind::Course { code: code.clone() }));
                                    },
                                }
                            }
                        }
                    }
                    ListRow {
                        title: "Free",
                        subtitle: "No class in this hour",
                        trailing: showing.is_none().then(check),
                        chevron: false,
                        onclick: move |_| on_save.call(Some(SlotOverrideKind::Free)),
                    }
                    if current.is_some() {
                        ListRow {
                            title: "Use the portal timetable",
                            subtitle: "Undo your change",
                            leading: IconName::Refresh,
                            chevron: false,
                            onclick: move |_| on_save.call(None),
                        }
                    }
                }
            }
        }
    }
}
