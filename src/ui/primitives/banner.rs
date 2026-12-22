//! Inline, persistent notice strip (offline, stale data, session expired,
//! announcements). Not dismissed automatically, unlike Toast.

use super::icon::{Icon, IconName};
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// Tinted strip with icon, message and optional action/close.
/// - `tone`: colour role (Warning for offline/stale, Danger for errors).
/// - `icon`: defaults per tone when `None`.
/// - `message`.
/// - `action_label` + `on_action`: e.g. "Re-login".
/// - `on_close`: shows a close button when set.
#[component]
pub fn Banner(
    #[props(default)] tone: Tone,
    icon: Option<IconName>,
    message: String,
    action_label: Option<String>,
    on_action: Option<EventHandler<()>>,
    on_close: Option<EventHandler<()>>,
) -> Element {
    let tone_class = tone.class();
    let icon = icon.unwrap_or(match tone {
        Tone::Success => IconName::Check,
        Tone::Warning | Tone::Danger => IconName::Alert,
        _ => IconName::Info,
    });
    rsx! {
        div { class: "ui-banner ui-banner--{tone_class}", role: "status",
            Icon { name: icon, size: 18 }
            span { class: "ui-banner__msg", "{message}" }
            if let (Some(label), Some(handler)) = (action_label.clone(), on_action) {
                button { class: "ui-banner__action ui-press", r#type: "button", onclick: move |_| handler.call(()), "{label}" }
            }
            if let Some(close) = on_close {
                button {
                    class: "ui-banner__close ui-press",
                    r#type: "button",
                    "aria-label": "Dismiss",
                    onclick: move |_| close.call(()),
                    Icon { name: IconName::Close, size: 16 }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-banner{display:flex;align-items:center;gap:var(--space-sm);padding:var(--space-sm) var(--space-md);border-radius:var(--radius-md);font-size:var(--fs-sm);line-height:1.35}.ui-banner__msg{flex:1;min-width:0;color:var(--c-text)}.ui-banner__action{font-weight:600;color:inherit;padding:var(--space-xs) var(--space-sm)}.ui-banner__close{display:flex;color:var(--c-text-secondary);padding:var(--space-xs)}.ui-banner--neutral{background:var(--c-text-tint);color:var(--c-text-secondary)}.ui-banner--primary{background:var(--c-primary-tint);color:var(--c-emphasis)}.ui-banner--success{background:var(--c-success-tint);color:var(--c-success)}.ui-banner--warning{background:var(--c-warning-tint);color:var(--c-warning)}.ui-banner--danger{background:var(--c-danger-tint);color:var(--c-danger)}.ui-banner--info{background:var(--c-info-tint);color:var(--c-info)}";
