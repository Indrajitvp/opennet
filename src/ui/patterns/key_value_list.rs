//! Card of label → value rows (profile details, streak details, portal vs
//! adjusted numbers, hostel info).

use crate::ui::primitives::{Card, SectionHeader};
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// One pair.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyValue {
    pub label: String,
    pub value: String,
    /// Colour of the value (e.g. Danger for "Below 75%").
    pub tone: Tone,
    /// Copy-on-long-press (register number, email).
    pub copyable: bool,
}

/// Card (`padded: false`) of compact rows: label muted on the left, value
/// right-aligned, wrapping under the label when too long.
/// - `items`, `title` (optional SectionHeader above), `dense` (ROW_H_COMPACT).
#[component]
pub fn KeyValueList(
    items: Vec<KeyValue>,
    title: Option<String>,
    #[props(default = true)] dense: bool,
) -> Element {
    rsx! {
        div { class: "ui-kv-wrap",
            if let Some(t) = title {
                SectionHeader { title: t }
            }
            Card { padded: false,
                for (i , item) in items.iter().enumerate() {
                    {
                        let colour = if item.tone == Tone::Neutral { "var(--c-text)" } else { item.tone.text_var() };
                        let copy = item.copyable.then(|| item.value.clone());
                        rsx! {
                            div {
                                key: "{i}",
                                class: if dense { "ui-kv ui-kv--dense" } else { "ui-kv" },
                                oncontextmenu: move |e| {
                                    if let Some(v) = &copy {
                                        e.prevent_default();
                                        copy_text(v);
                                    }
                                },
                                span { class: "ui-kv__label", "{item.label}" }
                                span { class: "ui-kv__value", style: "color:{colour}", "{item.value}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Best-effort clipboard write (webview `navigator.clipboard`).
fn copy_text(text: &str) {
    if let Ok(json) = serde_json::to_string(text) {
        document::eval(&format!(
            "navigator.clipboard&&navigator.clipboard.writeText({json})"
        ));
    }
}

pub(crate) const CSS: &str = ".ui-kv-wrap{display:flex;flex-direction:column;gap:var(--space-sm);min-width:0}.ui-kv{position:relative;display:flex;flex-wrap:wrap;align-items:baseline;justify-content:space-between;gap:var(--space-xs) var(--space-lg);min-height:var(--m-row-h);padding:var(--space-md) var(--space-lg)}.ui-kv--dense{min-height:var(--m-row-h-compact);padding:var(--space-sm) var(--space-lg)}.ui-kv+.ui-kv::before{content:'';position:absolute;top:0;right:0;left:var(--space-lg);border-top:1px solid var(--c-border)}.ui-kv__label{font-size:var(--fs-sm);color:var(--c-text-muted)}.ui-kv__value{margin-left:auto;min-width:0;font-size:var(--fs-md);font-weight:600;text-align:right;overflow-wrap:anywhere;user-select:text;-webkit-user-select:text}";
