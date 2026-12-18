//! Why an hour was missed: one of the student's tags or their own words.
//! Private, kept on this device.

use dioxus::prelude::*;

use crate::features::attendance::overrides::logic::{reason_text, REASON_MAX_LEN};
use crate::features::attendance::overrides::model::AbsenceReason;
use crate::ui::patterns::{ChipOption, ChipRow};
use crate::ui::primitives::{Button, ButtonVariant, Sheet, Stack, Text, TextField, TextVariant};
use crate::ui::theme::Space;

/// Tags as chips (a tap saves), a free-text field with Save, and "Clear"
/// when a reason is set. `title` names the hour ("Mon, 15 Dec · Hour 3").
#[component]
pub fn AbsenceReasonSheet(
    title: String,
    tags: Vec<String>,
    current: Option<AbsenceReason>,
    on_save: EventHandler<Option<AbsenceReason>>,
    on_close: EventHandler<()>,
) -> Element {
    let custom_now = match &current {
        Some(AbsenceReason::Custom(t)) => t.clone(),
        _ => String::new(),
    };
    let mut text = use_signal(|| custom_now.clone());
    let typed = text.read().trim().to_string();
    let has_reason = current.is_some();
    let picked_tag = match &current {
        Some(AbsenceReason::Tag(t)) => Some(t.clone()),
        _ => None,
    };
    rsx! {
        Sheet {
            open: true,
            on_close,
            title: "Why did you miss it?",
            footer: rsx! {
                if has_reason {
                    Button {
                        label: "Clear",
                        variant: ButtonVariant::Ghost,
                        onclick: move |_| on_save.call(None),
                    }
                }
                Button {
                    label: "Save",
                    disabled: typed.is_empty() || typed == custom_now,
                    onclick: move |_| on_save.call(Some(AbsenceReason::Custom(text()))),
                }
            },
            Stack { gap: Space::Md,
                Text { variant: TextVariant::Caption, "{title} · only you see this" }
                ChipRow {
                    options: tags
                        .iter()
                        .map(|t| ChipOption { key: t.clone(), label: t.clone(), count: None })
                        .collect::<Vec<_>>(),
                    selected: picked_tag.into_iter().collect::<Vec<_>>(),
                    wrap: true,
                    onchange: move |picked: Vec<String>| {
                        if let Some(tag) = picked.into_iter().next() {
                            on_save.call(Some(AbsenceReason::Tag(tag)));
                        }
                    },
                }
                TextField {
                    label: "Or in your words",
                    placeholder: "e.g. symposium at NIT",
                    value: text(),
                    helper: format!("Up to {REASON_MAX_LEN} characters"),
                    oninput: move |v: String| text.set(v.chars().take(REASON_MAX_LEN).collect()),
                    onsubmit: move |()| {
                        if !text.read().trim().is_empty() {
                            on_save.call(Some(AbsenceReason::Custom(text())));
                        }
                    },
                }
                if let Some(r) = &current {
                    Text { variant: TextVariant::Caption, "Saved: {reason_text(r)}" }
                }
            }
        }
    }
}
