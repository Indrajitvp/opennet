//! Big-number tile (CGPA, attendance %, fee due, present/absent counts).
//! A "summary row" is just several StatTiles in a horizontal `Stack`.

use super::icon::IconName;
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// Value + label tile.
/// - `value`: pre-formatted value string (formatting belongs to feature logic).
/// - `label`: caption under the value.
/// - `hint`: optional extra line (e.g. "today", "+2 since last week").
/// - `icon`: optional corner icon.
/// - `tone`: colour of the value (e.g. Danger when attendance is below threshold).
/// - `onclick`: optional drill-down.
#[component]
pub fn StatTile(
    value: String,
    label: String,
    hint: Option<String>,
    icon: Option<IconName>,
    #[props(default)] tone: Tone,
    onclick: Option<EventHandler<MouseEvent>>,
) -> Element {
    let pressable = onclick.is_some();
    let class = if pressable {
        "ui-stat ui-press ui-stat--pressable"
    } else {
        "ui-stat"
    };
    let colour = if tone == Tone::Neutral {
        "var(--c-text)"
    } else {
        tone.text_var()
    };
    rsx! {
        div {
            class,
            role: if pressable { "button" },
            onclick: move |e| {
                if let Some(h) = &onclick {
                    h.call(e);
                }
            },
            if let Some(name) = icon {
                span { class: "ui-stat__icon",
                    super::icon::Icon { name, size: 18 }
                }
            }
            span { class: "ui-stat__value", style: "color:{colour}",
                crate::ui::motion::CountUp { value: value.clone() }
            }
            span { class: "ui-stat__label", "{label}" }
            if let Some(h) = &hint {
                span { class: "ui-stat__hint", "{h}" }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-stat{position:relative;display:flex;flex-direction:column;gap:2px;min-width:0;padding:var(--space-lg);border-radius:var(--radius-md);background:var(--c-surface)}.ui-stat--pressable{cursor:pointer}.ui-stat__icon{position:absolute;top:var(--space-lg);right:var(--space-lg);color:var(--c-text-muted)}.ui-stat__value{font-size:var(--fs-display);font-weight:800;line-height:1.1;letter-spacing:-0.02em}.ui-stat__label{font-size:var(--fs-sm);color:var(--c-text-muted)}.ui-stat__hint{font-size:var(--fs-sm);color:var(--c-text-secondary)}";
