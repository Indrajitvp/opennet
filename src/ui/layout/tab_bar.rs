//! Bottom navigation bar.

use super::app_tab::AppTab;
use crate::ui::primitives::Icon;
use dioxus::prelude::*;

/// Bottom bar on `surface` with a top hairline border; height 60px +
/// bottom safe-area inset. Sits in flow under the routed screen.
/// - `tabs`: visible tabs (from `TabVisibility::visible_tabs`).
/// - `active`: highlighted tab (from `Route::tab`).
/// - `onselect(tab)`: navigate to `tab.root()`; re-selecting the active tab
///   pops that tab back to its root (and scrolls to top).
#[component]
pub fn TabBar(
    tabs: Vec<AppTab>,
    active: Option<AppTab>,
    onselect: EventHandler<AppTab>,
) -> Element {
    // One indicator slides between slots instead of each tab filling its own.
    let slot = active.and_then(|a| tabs.iter().position(|t| *t == a));
    let indicator = match slot {
        Some(k) => format!("--n:{};--k:{k}", tabs.len()),
        None => format!("--n:{};opacity:0", tabs.len().max(1)),
    };
    rsx! {
        nav { class: "ui-tabbar", role: "tablist",
            span { class: "ui-tabbar__indicator", style: indicator, "aria-hidden": "true",
                span { class: "ui-tabbar__indicator-pill" }
            }
            for tab in tabs {
                TabBarItem { key: "{tab:?}", tab, active: active == Some(tab), onselect }
            }
        }
    }
}

/// One tab: icon + caption; active = on-primary text over the sliding
/// indicator (CSS, disabled under reduced motion).
#[component]
fn TabBarItem(tab: AppTab, active: bool, onselect: EventHandler<AppTab>) -> Element {
    let class = if active {
        "ui-tabbar__item ui-tabbar__item--active"
    } else {
        "ui-tabbar__item"
    };
    rsx! {
        button {
            class,
            r#type: "button",
            role: "tab",
            "aria-selected": if active { "true" } else { "false" },
            onclick: move |_| onselect.call(tab),
            span { class: "ui-tabbar__pill",
                Icon { name: tab.icon(), size: 22 }
                span { class: "ui-tabbar__label", "{tab.label()}" }
            }
        }
    }
}

/// The indicator spans one slot (`--n` slots, at slot `--k`) and moves with a
/// soft spring (cubic fallback where `linear()` is unsupported).
pub(crate) const CSS: &str = ".ui-tabbar{flex:none;display:flex;background:var(--c-surface);border-top:1px solid var(--c-border);padding:0 var(--safe-right) var(--safe-bottom) var(--safe-left);position:relative;z-index:3}\
.ui-tabbar__indicator{position:absolute;top:0;left:var(--safe-left);height:var(--m-tab-bar-h);width:calc((100% - var(--safe-left) - var(--safe-right)) / var(--n));display:flex;align-items:center;justify-content:center;pointer-events:none;transform:translateX(calc(var(--k,0) * 100%));transition:transform 570ms var(--ease-out),opacity 240ms var(--ease-std);transition-timing-function:linear(0,.06 2%,.24 6%,.5 12%,.75 20%,.92 30%,1.015 42%,1.02 50%,1.006 65%,1),var(--ease-std)}\
.ui-tabbar__indicator-pill{width:min(calc(100% - 8px),84px);height:48px;border-radius:var(--radius-full);background:var(--c-primary)}\
.ui-tabbar__item{position:relative;flex:1;min-width:0;height:var(--m-tab-bar-h);min-height:44px;display:flex;align-items:center;justify-content:center;color:var(--c-text);transition:color 300ms var(--ease-std)}\
.ui-tabbar__pill{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:2px;min-width:44px;min-height:48px;max-width:100%;padding:4px var(--space-sm);box-sizing:border-box;border-radius:var(--radius-full);transition:transform 160ms var(--ease-std)}\
.ui-tabbar__item:active .ui-tabbar__pill{transform:scale(0.94)}\
.ui-tabbar__item--active{color:var(--c-on-primary)}\
.ui-tabbar__label{font-size:var(--fs-xs);font-weight:600;line-height:1;letter-spacing:0.01em;white-space:nowrap}";
