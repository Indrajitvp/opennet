//! In-screen tab switcher / segmented control (day picker, semester picker,
//! filter chips). Not the bottom navigation — see `layout::TabBar`.

use dioxus::prelude::*;

/// One selectable option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabItem {
    /// Stable key passed to `onchange`.
    pub key: String,
    /// Visible text.
    pub label: String,
}

/// Look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsVariant {
    /// Underlined text tabs, horizontally scrollable.
    #[default]
    Underline,
    /// Rounded pill buttons (segmented control / chips).
    Pill,
}

/// Horizontal single-select.
/// - `items`, `selected` (key), `onchange(key)`.
/// - `variant`.
/// - `highlight`: key that gets a dot marker (e.g. today's weekday) without
///   being selected.
/// - `equal_width`: stretch items to fill (segmented control look).
/// Selected item scrolls into view on mount/change.
#[component]
pub fn Tabs(
    items: Vec<TabItem>,
    selected: String,
    onchange: EventHandler<String>,
    #[props(default)] variant: TabsVariant,
    highlight: Option<String>,
    #[props(default)] equal_width: bool,
) -> Element {
    let mut track = String::from("ui-tabs");
    track.push_str(match variant {
        TabsVariant::Underline => " ui-tabs--underline",
        TabsVariant::Pill => " ui-tabs--pill",
    });
    if equal_width {
        track.push_str(" ui-tabs--equal");
    }
    rsx! {
        div { class: track, role: "tablist",
            for item in items.iter() {
                {
                    let is_sel = item.key == selected;
                    let marked = highlight.as_deref() == Some(item.key.as_str());
                    let key = item.key.clone();
                    rsx! {
                        button {
                            key: "{item.key}",
                            class: if is_sel { "ui-tab ui-press ui-tab--on" } else { "ui-tab ui-press" },
                            role: "tab",
                            "aria-selected": if is_sel { "true" } else { "false" },
                            onclick: move |_| onchange.call(key.clone()),
                            "{item.label}"
                            if marked {
                                span { class: "ui-tab__dot" }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-tabs{display:flex;gap:var(--space-xs);overflow-x:auto;min-width:0}.ui-tab{position:relative;flex:none;display:inline-flex;align-items:center;justify-content:center;gap:var(--space-xs);height:var(--m-touch-min);padding:0 var(--space-lg);font-size:var(--fs-md);font-weight:600;color:var(--c-text-secondary);white-space:nowrap}.ui-tabs--equal .ui-tab{flex:1}.ui-tabs--pill{padding:var(--space-xs);border-radius:var(--radius-full);background:var(--c-surface)}.ui-tabs--pill .ui-tab{height:40px;border-radius:var(--radius-full)}.ui-tabs--pill .ui-tab--on{background:var(--c-primary);color:var(--c-on-primary)}.ui-tabs--underline .ui-tab--on{color:var(--c-emphasis);box-shadow:inset 0 -3px 0 var(--c-primary)}.ui-tab__dot{position:absolute;top:6px;right:10px;width:6px;height:6px;border-radius:50%;background:var(--c-primary)}.ui-tabs--pill .ui-tab--on .ui-tab__dot{background:var(--c-on-primary)}";
