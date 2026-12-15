//! Screen header.

use dioxus::prelude::*;

use super::route::Route;
use crate::ui::primitives::{Button, ButtonVariant, IconName};

/// Pops the history, or (deep link / fresh start) goes to the parent tab root.
pub(crate) fn go_back() {
    let nav = navigator();
    if nav.can_go_back() {
        nav.go_back();
    } else {
        let route = router().current::<Route>();
        let target = route.tab().map_or(Route::Home {}, |t| t.root());
        nav.replace(target);
    }
}

/// Top bar, padded by the top safe-area inset. `Screen` keeps it fixed above
/// the scrolling body and gives it a surface + hairline once content scrolls.
/// - `title`: screen title (truncated to one line).
/// - `subtitle`: optional second line (e.g. "Updated 5 min ago").
/// - `back`: show a Back button that pops the router (detail screens).
/// - `leading`: custom left element; ignored when `back` is true.
/// - `actions`: right-aligned elements (icon-only `Button`s), on the title's row.
#[component]
pub fn TopBar(
    title: String,
    subtitle: Option<String>,
    #[props(default)] back: bool,
    leading: Option<Element>,
    actions: Option<Element>,
) -> Element {
    let class = if back {
        "ui-topbar ui-topbar--detail"
    } else {
        "ui-topbar"
    };
    let titles = rsx! {
        div { class: "ui-topbar__titles",
            h1 { class: "ui-topbar__title", "{title}" }
            if let Some(s) = &subtitle {
                p { class: "ui-topbar__subtitle", "{s}" }
            }
        }
    };
    let actions_el = actions.map(|a| {
        rsx! {
            div { class: "ui-topbar__actions", {a} }
        }
    });
    rsx! {
        header { class,
            if back {
                // Detail: back button, title and actions share one row.
                div { class: "ui-topbar__row",
                    div { class: "ui-topbar__leading",
                        Button {
                            icon: IconName::Back,
                            aria_label: "Back",
                            variant: ButtonVariant::Ghost,
                            onclick: move |_| go_back(),
                        }
                    }
                    {titles}
                    {actions_el}
                }
            } else {
                // Tab root: the title and the actions share one fixed-height
                // row, so the title sits in the same place on every tab
                // whether or not it has actions; the subtitle hangs below.
                div { class: "ui-topbar__row",
                    if let Some(l) = leading {
                        div { class: "ui-topbar__leading", {l} }
                    }
                    div { class: "ui-topbar__titles",
                        h1 { class: "ui-topbar__title", "{title}" }
                    }
                    {actions_el}
                }
                if let Some(s) = &subtitle {
                    p { class: "ui-topbar__subtitle", "{s}" }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-topbar{display:flex;flex-direction:column;gap:var(--space-xs);padding:var(--space-sm) max(var(--space-lg),var(--safe-right)) var(--space-xs) max(var(--space-lg),var(--safe-left));background:var(--c-bg)}\
.ui-topbar--detail{padding-left:max(var(--space-md),var(--safe-left));padding-right:max(var(--space-md),var(--safe-right))}\
.ui-topbar__row{display:flex;align-items:center;gap:var(--space-sm);min-height:48px}\
.ui-topbar__leading{flex:none;display:flex;align-items:center}\
.ui-topbar__titles{flex:1;min-width:0;display:flex;flex-direction:column;justify-content:center}\
.ui-topbar__title{margin:0;font-size:var(--fs-xl);font-weight:700;line-height:1.2;letter-spacing:-0.01em;color:var(--c-text);overflow:hidden;text-overflow:ellipsis;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical}\
.ui-topbar--detail .ui-topbar__title{font-size:var(--fs-lg);font-weight:600;white-space:nowrap;display:block}\
.ui-topbar__subtitle{margin:0;font-size:var(--fs-sm);line-height:1.3;color:var(--c-text-secondary);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}\
.ui-topbar>.ui-topbar__subtitle{margin-top:calc(-1 * var(--space-xs))}\
.ui-topbar__actions{flex:none;display:flex;align-items:center;gap:var(--space-sm)}\
.ui-topbar .ui-btn.ui-btn--icon{width:48px;height:48px;min-width:48px;padding:0;border-radius:var(--radius-full);background:var(--c-surface);color:var(--c-text);border:0}";
