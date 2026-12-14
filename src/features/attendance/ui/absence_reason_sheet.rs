//! Reason picker for one absent hour.

use dioxus::prelude::*;

use crate::features::attendance::overrides::logic::{with_tag, without_tag, MAX_TAGS};
use crate::features::attendance::overrides::model::{AbsenceReason, HourKey};
use crate::ui::primitives::{
    Axis, Button, ButtonVariant, Chip, Sheet, Stack, Text, TextField, TextVariant,
};
use crate::ui::theme::Space;

/// What Save hands back: the hour, its reason (`None` clears it) and the
/// student's tag list (tags can be added or removed here).
pub type ReasonSave = (HourKey, Option<AbsenceReason>, Vec<String>);

/// Tag chips (tap to pick, x to remove a tag), a field to add a tag, a field
/// for your own words, Save and Clear. The caller saves to the OverrideStore.
/// `heading` names the hour ("Mon, 8 Dec · Hour 3 · Physics").
#[component]
pub fn AbsenceReasonSheet(
    hour: HourKey,
    heading: String,
    current: Option<AbsenceReason>,
    tags: Vec<String>,
    on_save: EventHandler<ReasonSave>,
    on_close: EventHandler<()>,
) -> Element {
    let had_reason = current.is_some();
    let mut reason = use_signal(|| current.clone());
    let mut tag_list = use_signal(|| tags.clone());
    let mut custom = use_signal(|| match &current {
        Some(AbsenceReason::Custom(t)) => t.clone(),
        _ => String::new(),
    });
    let mut new_tag = use_signal(String::new);
    let mut add_tag = move || {
        let text = new_tag.peek().trim().to_string();
        let next = with_tag(&tag_list.peek(), &text);
        if next.len() > tag_list.peek().len() {
            reason.set(next.last().cloned().map(AbsenceReason::Tag));
            custom.set(String::new());
            tag_list.set(next);
        }
        new_tag.set(String::new());
    };
    let full = tag_list().len() >= MAX_TAGS;
    rsx! {
        Sheet {
            open: true,
            on_close,
            title: "Why were you absent?",
            footer: rsx! {
                Stack { gap: Space::Sm,
                    Button {
                        label: "Save",
                        full_width: true,
                        onclick: move |_| {
                            on_save.call((hour, reason.peek().clone(), tag_list.peek().clone()));
                            on_close.call(());
                        },
                    }
                    Button {
                        label: "Clear reason",
                        variant: ButtonVariant::Ghost,
                        full_width: true,
                        disabled: !had_reason,
                        onclick: move |_| {
                            on_save.call((hour, None, tag_list.peek().clone()));
                            on_close.call(());
                        },
                    }
                }
            },
            Stack { gap: Space::Md,
                Text { variant: TextVariant::Body, "{heading}" }
                Text { variant: TextVariant::Caption, muted: true,
                    "Only you can see this. It isn't sent to the portal."
                }
                Stack { axis: Axis::Horizontal, gap: Space::Sm, wrap: true,
                    for t in tag_list() {
                        {
                            let picked = reason() == Some(AbsenceReason::Tag(t.clone()));
                            let pick = t.clone();
                            let drop = t.clone();
                            rsx! {
                                Chip {
                                    key: "{t}",
                                    label: t,
                                    selected: picked,
                                    onclick: move |_| {
                                        let tag = AbsenceReason::Tag(pick.clone());
                                        let next = (*reason.peek() != Some(tag.clone())).then_some(tag);
                                        reason.set(next);
                                        custom.set(String::new());
                                    },
                                    on_remove: move |()| {
                                        if *reason.peek() == Some(AbsenceReason::Tag(drop.clone())) {
                                            reason.set(None);
                                        }
                                        let next = without_tag(&tag_list.peek(), &drop);
                                        tag_list.set(next);
                                    },
                                }
                            }
                        }
                    }
                }
                TextField {
                    label: "Add a tag",
                    placeholder: if full { "Tag list is full" } else { "e.g. Placement" },
                    value: new_tag(),
                    disabled: full,
                    oninput: move |v: String| new_tag.set(v),
                    onsubmit: move |()| add_tag(),
                    trailing: rsx! {
                        Button {
                            label: "Add",
                            variant: ButtonVariant::Ghost,
                            disabled: full || new_tag().trim().is_empty(),
                            onclick: move |_| add_tag(),
                        }
                    },
                }
                TextField {
                    label: "Or in your own words",
                    placeholder: "e.g. Bus was late",
                    value: custom(),
                    oninput: move |v: String| {
                        reason.set((!v.trim().is_empty()).then(|| AbsenceReason::Custom(v.clone())));
                        custom.set(v);
                    },
                }
            }
        }
    }
}
