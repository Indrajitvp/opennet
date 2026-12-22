//! Date heading for day-grouped content.

use crate::ui::primitives::Badge;
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// "Tue, 3 Dec" (bold) + optional relative tag ("Today" Badge) + optional
/// `note` line ("Follows Monday order", "Holiday · Pongal") + optional right
/// `summary` ("5/7 present").
/// - `title`: pre-formatted date text (formatting is feature logic).
/// - `today`: show the "Today" badge and primary accent.
/// - `note`, `summary`.
/// - `sticky`: stick under the TopBar (inside `GroupedList`).
/// - `onclick`: e.g. open the day-order sheet.
#[component]
pub fn DateHeader(
    title: String,
    #[props(default)] today: bool,
    note: Option<String>,
    summary: Option<String>,
    #[props(default)] sticky: bool,
    onclick: Option<EventHandler<()>>,
) -> Element {
    let mut class = String::from("ui-dhead");
    if today {
        class.push_str(" ui-dhead--today");
    }
    if sticky {
        class.push_str(" ui-dhead--sticky");
    }
    let pressable = onclick.is_some();
    if pressable {
        class.push_str(" ui-dhead--press ui-press");
    }
    rsx! {
        div {
            class,
            role: if pressable { "button" },
            onclick: move |_| {
                if let Some(h) = &onclick {
                    h.call(());
                }
            },
            div { class: "ui-dhead__main",
                div { class: "ui-dhead__line",
                    span { class: "ui-dhead__title", "{title}" }
                    if today {
                        Badge { label: "Today", tone: Tone::Primary, solid: true }
                    }
                }
                if let Some(n) = &note {
                    span { class: "ui-dhead__note", "{n}" }
                }
            }
            if let Some(s) = &summary {
                span { class: "ui-dhead__summary", "{s}" }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-dhead{display:flex;align-items:center;justify-content:space-between;gap:var(--space-md);min-height:var(--m-touch-min);padding:var(--space-sm) var(--space-xs);background:var(--c-bg)}.ui-dhead--sticky{position:sticky;top:0;z-index:2}.ui-dhead--press{cursor:pointer}.ui-dhead__main{display:flex;flex-direction:column;min-width:0}.ui-dhead__line{display:flex;align-items:center;gap:var(--space-sm)}.ui-dhead__title{font-size:var(--fs-lg);font-weight:700}.ui-dhead--today .ui-dhead__title{color:var(--c-emphasis)}.ui-dhead__note{font-size:var(--fs-sm);color:var(--c-text-muted)}.ui-dhead__summary{flex:none;font-size:var(--fs-sm);font-weight:600;color:var(--c-text-secondary)}";
