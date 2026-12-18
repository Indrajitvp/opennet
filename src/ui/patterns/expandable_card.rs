//! Card with an always-visible summary and a collapsible detail area
//! (attendance course row, hour-wise day card, exam detail).

use crate::ui::primitives::{Card, Icon, IconName};
use dioxus::prelude::*;

/// - `summary`: collapsed content (tap target, `aria-expanded`).
/// - `children`: detail, mounted on first expand (opening is a keyframe
///   animation so it also plays on that first mount; closing a transition) and kept afterwards so
///   closing can animate; hidden (and out of the accessibility tree) while
///   collapsed.
/// - `expanded`: controlled state; `ontoggle` flips it. Uncontrolled when
///   `expanded` is `None` (internal signal).
/// - `chevron`: show a rotating chevron at the summary's right (default true).
#[component]
pub fn ExpandableCard(
    summary: Element,
    expanded: Option<bool>,
    ontoggle: Option<EventHandler<bool>>,
    #[props(default = true)] chevron: bool,
    children: Element,
) -> Element {
    let mut internal = use_signal(|| false);
    let open = expanded.unwrap_or_else(|| internal());
    // Detail is mounted lazily, then kept so the close can animate.
    // Not a signal: it only follows `open`, which already re-renders.
    let ever_open = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(false)));
    if open {
        ever_open.set(true);
    }
    let toggle = move |_| {
        let next = !open;
        if expanded.is_none() {
            internal.set(next);
        }
        if let Some(h) = &ontoggle {
            h.call(next);
        }
    };
    rsx! {
        Card { padded: false,
            div {
                class: "ui-xcard__summary ui-press",
                role: "button",
                "aria-expanded": if open { "true" } else { "false" },
                onclick: toggle,
                div { class: "ui-xcard__content", {summary} }
                if chevron {
                    span { class: if open { "ui-xcard__chev ui-xcard__chev--open" } else { "ui-xcard__chev" },
                        Icon { name: IconName::ChevronDown, size: 18 }
                    }
                }
            }
            if ever_open.get() {
                div { class: if open { "ui-xcard__detail ui-xcard__detail--open" } else { "ui-xcard__detail" },
                    div { class: "ui-xcard__clip",
                        div { class: "ui-xcard__inner", {children} }
                    }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-xcard__summary{display:flex;align-items:center;gap:var(--space-md);padding:var(--space-lg);cursor:pointer}.ui-xcard__content{flex:1;min-width:0}.ui-xcard__chev{flex:none;color:var(--c-text-muted);transition:transform 420ms var(--ease-out)}.ui-xcard__chev--open{transform:rotate(180deg)}\
.ui-xcard__detail{display:grid;grid-template-rows:0fr;visibility:hidden;transition:grid-template-rows 330ms var(--ease-std),visibility 0s 330ms}\
.ui-xcard__detail--open{grid-template-rows:1fr;visibility:visible;transition:none;animation:ui-x-open 450ms var(--ease-out)}\
.ui-xcard__clip{min-height:0;overflow:hidden}\
.ui-xcard__inner{padding:0 var(--space-lg) var(--space-lg);opacity:0;transition:opacity 240ms var(--ease-std)}\
.ui-xcard__detail--open .ui-xcard__inner{opacity:1;animation:ui-x-fade 450ms var(--ease-out) 90ms backwards}\
@keyframes ui-x-open{from{grid-template-rows:0fr}}\
@keyframes ui-x-fade{from{opacity:0;transform:translateY(-4px)}}";
