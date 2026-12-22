//! Full-width placeholder for empty, error and "not available" states.

use super::button::{Button, ButtonVariant};
use super::icon::{Icon, IconName};
use super::text::{Text, TextVariant};
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// Centered icon + title + message + optional action.
/// - `icon`: large illustration icon.
/// - `title`: one-line headline ("No classes today").
/// - `message`: optional explanation.
/// - `tone`: `Danger` for errors (icon tinted), `Neutral` for empty.
/// - `action_label` + `on_action`: optional button (e.g. "Retry", "Log in").
/// - `pull_hint`: for "no data yet" states, adds "Pull down to refresh" when
///   the enclosing `Screen` supports pull-to-refresh.
#[component]
pub fn EmptyState(
    icon: IconName,
    title: String,
    message: Option<String>,
    #[props(default)] tone: Tone,
    action_label: Option<String>,
    on_action: Option<EventHandler<()>>,
    #[props(default)] pull_hint: bool,
) -> Element {
    let pull_available =
        try_use_context::<Signal<crate::ui::layout::screen::PullRefreshAvailable>>()
            .is_some_and(|s| s().0);
    let tone_class = if tone == Tone::Neutral {
        "primary"
    } else {
        tone.class()
    };
    rsx! {
        div { class: "ui-empty",
            div { class: "ui-empty__icon ui-empty__icon--{tone_class}",
                Icon { name: icon, size: 28 }
            }
            Text { variant: TextVariant::Heading, "{title}" }
            if let Some(m) = &message {
                Text { variant: TextVariant::Caption, "{m}" }
            }
            if pull_hint && pull_available {
                div { class: "ui-empty__pull",
                    Icon { name: IconName::ChevronDown, size: 16 }
                    "Pull down to refresh"
                }
            }
            if let (Some(label), Some(handler)) = (action_label.clone(), on_action) {
                div { class: "ui-empty__action",
                    Button {
                        label,
                        variant: if tone == Tone::Danger { ButtonVariant::Primary } else { ButtonVariant::Secondary },
                        onclick: move |_| handler.call(()),
                    }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-empty{display:flex;flex-direction:column;align-items:center;text-align:center;gap:var(--space-sm);max-width:320px;margin:0 auto;padding:var(--space-xxl) var(--space-lg)}.ui-empty__icon{display:flex;align-items:center;justify-content:center;width:64px;height:64px;border-radius:var(--radius-full);margin-bottom:var(--space-sm)}.ui-empty__icon--primary{background:var(--c-primary-tint);color:var(--c-primary)}.ui-empty__icon--success{background:var(--c-success-tint);color:var(--c-success)}.ui-empty__icon--warning{background:var(--c-warning-tint);color:var(--c-warning)}.ui-empty__icon--danger{background:var(--c-danger-tint);color:var(--c-danger)}.ui-empty__icon--info{background:var(--c-info-tint);color:var(--c-info)}.ui-empty__action{margin-top:var(--space-sm)}.ui-empty__pull{display:inline-flex;align-items:center;gap:6px;margin-top:var(--space-sm);padding:6px 14px;border-radius:var(--radius-full);background:var(--c-primary-tint);color:var(--c-emphasis);font-size:var(--fs-sm);font-weight:600;animation:ui-empty-nudge 1.6s ease-in-out infinite}@keyframes ui-empty-nudge{0%,100%{transform:translateY(0)}50%{transform:translateY(3px)}}";
