//! Selectable / removable chip (filters, tags, day picks, "Now" markers that
//! are interactive). Static labels use `Badge` instead.

use super::icon::{Icon, IconName};
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// Pill-shaped toggle, min height `TOUCH_MIN` hit area (32px visual).
/// - `label`, `icon?`.
/// - `selected`: filled with tone colour when true, outlined otherwise.
/// - `tone`: colour role when selected (default Primary).
/// - `count`: optional trailing count ("Absent 3").
/// - `onclick`: toggle/select.
/// - `on_remove`: shows a ✕ (removable tag).
#[component]
pub fn Chip(
    label: String,
    icon: Option<IconName>,
    #[props(default)] selected: bool,
    #[props(default = Tone::Primary)] tone: Tone,
    count: Option<u32>,
    onclick: Option<EventHandler<MouseEvent>>,
    on_remove: Option<EventHandler<()>>,
) -> Element {
    let class = if selected {
        "ui-chip ui-press ui-chip--on"
    } else {
        "ui-chip ui-press"
    };
    let tone_var = if tone == Tone::Neutral {
        "var(--c-text)"
    } else {
        tone.var()
    };
    // Label colour when selected: the primary fill has its own `on` role.
    let on_fill = if tone == Tone::Primary {
        "var(--c-on-primary)"
    } else {
        "var(--c-bg)"
    };
    rsx! {
        button {
            class,
            style: "--t:{tone_var};--tf:{on_fill}",
            "aria-pressed": if selected { "true" } else { "false" },
            onclick: move |e| {
                if let Some(h) = &onclick {
                    h.call(e);
                }
            },
            if let Some(name) = icon {
                Icon { name, size: 14 }
            }
            span { class: "ui-chip__label", "{label}" }
            if let Some(n) = count {
                span { class: "ui-chip__count", "{n}" }
            }
            if on_remove.is_some() {
                span {
                    class: "ui-chip__remove",
                    role: "button",
                    "aria-label": "Remove {label}",
                    onclick: move |e| {
                        e.stop_propagation();
                        if let Some(h) = &on_remove {
                            h.call(());
                        }
                    },
                    Icon { name: IconName::Close, size: 12 }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-chip{position:relative;flex:none;display:inline-flex;align-items:center;gap:var(--space-xs);height:32px;padding:0 var(--space-md);border-radius:var(--radius-full);border:1px solid var(--c-border);color:var(--c-text);font-size:var(--fs-sm);font-weight:600;white-space:nowrap}.ui-chip::after{content:\"\";position:absolute;inset:-6px 0}.ui-chip--on{background:var(--t);border-color:var(--t);color:var(--tf,var(--c-bg))}.ui-chip__count{opacity:.8;font-weight:500}.ui-chip__remove{display:inline-flex;align-items:center;margin-right:-4px}";
