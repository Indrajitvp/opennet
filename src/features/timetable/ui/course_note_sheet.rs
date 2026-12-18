//! Sheet for a class: a short note kept with the course (e.g. "cabin 204,
//! bring record") and a way to change the weekly slot. Saved locally.

use dioxus::prelude::*;

use crate::features::timetable::logic::COURSE_NOTE_MAX_LEN;
use crate::ui::theme::Space;
use crate::ui::{Button, ButtonVariant, IconName, Sheet, Stack, Text, TextField, TextVariant};

/// Single text field with a length counter; saves on "Save", not per key.
/// `on_change_slot` adds "Change this class" (the slot editor).
#[component]
pub fn CourseNoteSheet(
    course_code: String,
    course_name: String,
    /// Where the class sits, e.g. "Every Wednesday · 10:00–10:50".
    slot_label: String,
    initial: String,
    on_save: EventHandler<String>,
    on_change_slot: Option<EventHandler<()>>,
    on_close: EventHandler<()>,
) -> Element {
    let mut text = use_signal(|| initial.clone());
    let count = text.read().chars().count();
    let too_long = count > COURSE_NOTE_MAX_LEN;
    rsx! {
        Sheet {
            open: true,
            on_close,
            title: course_name,
            footer: rsx! {
                if let Some(change) = on_change_slot {
                    Button {
                        label: "Change this class",
                        icon: IconName::Pencil,
                        variant: ButtonVariant::Secondary,
                        onclick: move |_| change.call(()),
                    }
                }
                Button {
                    label: "Save note",
                    disabled: too_long || *text.read() == initial,
                    onclick: move |_| on_save.call(text()),
                }
            },
            Stack { gap: Space::Md,
                Text { variant: TextVariant::Caption, "{course_code} · {slot_label}" }
                TextField {
                    label: "Note",
                    placeholder: "Cabin, what to bring, anything",
                    value: text(),
                    error: too_long.then(|| format!("Keep it under {COURSE_NOTE_MAX_LEN} characters")),
                    helper: format!("{count}/{COURSE_NOTE_MAX_LEN} · shows under this class every week"),
                    oninput: move |v| text.set(v),
                    onsubmit: move |()| {
                        if !too_long {
                            on_save.call(text());
                        }
                    },
                }
            }
        }
    }
}
