//! Settings control for the three appearance modes.

use dioxus::prelude::*;

use crate::ui::primitives::{Icon, IconName};
use crate::ui::theme::{use_theme, Scheme, ThemeEntry, ThemeMode, CATALOG};

const fn icon_for(mode: ThemeMode) -> IconName {
    match mode {
        ThemeMode::Light => IconName::Sun,
        ThemeMode::Dark => IconName::Moon,
        ThemeMode::Auto => IconName::Contrast,
    }
}

/// Segmented pill control over `ThemeMode::ALL` (Light · Dark · Auto),
/// bound to `use_theme()`; applies instantly. (Will sit on `Tabs { variant:
/// Pill, equal_width }` once that primitive exists.)
#[component]
pub fn ThemeModePicker() -> Element {
    let mut theme = use_theme();
    let current = theme.mode();
    rsx! {
        div { class: "ui-segmented", role: "radiogroup", "aria-label": "Appearance",
            for mode in ThemeMode::ALL {
                button {
                    key: "{mode.attr()}",
                    r#type: "button",
                    role: "radio",
                    "aria-checked": if mode == current { "true" } else { "false" },
                    class: if mode == current { "ui-segmented__item ui-segmented__item--on" } else { "ui-segmented__item" },
                    onclick: move |_| theme.set(mode),
                    Icon { name: icon_for(mode), size: 16 }
                    span { "{mode.label()}" }
                }
            }
        }
    }
}

/// Interim colour theme choice until the Appearance gallery: one flat tile per
/// catalogue theme with a small swatch. A theme with both a light and a dark
/// variant (Carbon Coral) sets both slots; any other sets the one it has.
#[component]
pub fn ThemeFamilyPicker() -> Element {
    let mut theme = use_theme();
    let current = (theme.appearance)();
    rsx! {
        div { class: "ui-family", role: "radiogroup", "aria-label": "Colour theme",
            // The dark variant stands for a theme that has both.
            for entry in CATALOG.iter().filter(|e| e.scheme == Scheme::Dark || !has_dark_variant(e)) {
                {
                    let (light, dark) = slots(entry);
                    let p = entry.palette();
                    let on = light == Some(current.light) || dark == Some(current.dark);
                    rsx! {
                        button {
                            key: "{entry.id}",
                            r#type: "button",
                            role: "radio",
                            "aria-checked": if on { "true" } else { "false" },
                            class: if on { "ui-family__item ui-family__item--on" } else { "ui-family__item" },
                            onclick: move |_| theme.set_themes(light, dark),
                            span { class: "ui-family__swatch",
                                span { style: "background:{p.bg}" }
                                span { style: "background:{p.surface}" }
                                span { style: "background:{p.primary}" }
                                span { style: "background:{p.emphasis}" }
                            }
                            span { "{entry.name}" }
                        }
                    }
                }
            }
        }
    }
}

/// True for a light theme whose dark twin (same base id) exists.
fn has_dark_variant(entry: &ThemeEntry) -> bool {
    entry.scheme == Scheme::Light
        && CATALOG
            .iter()
            .any(|e| e.scheme == Scheme::Dark && e.base_id() == entry.base_id())
}

/// The (light, dark) theme ids a tile sets; `None` for a slot it leaves alone.
fn slots(entry: &ThemeEntry) -> (Option<&'static str>, Option<&'static str>) {
    let twin = |scheme| {
        CATALOG
            .iter()
            .find(|e| e.scheme == scheme && e.base_id() == entry.base_id())
            .map(|e| e.id)
    };
    (twin(Scheme::Light), twin(Scheme::Dark))
}

pub(crate) const CSS: &str = ".ui-segmented{display:flex;gap:var(--space-xs);padding:var(--space-xs);border-radius:var(--radius-full);background:var(--c-surface-alt)}\
.ui-segmented__item{flex:1;display:flex;align-items:center;justify-content:center;gap:var(--space-xs);height:36px;border-radius:var(--radius-full);font-size:var(--fs-sm);font-weight:600;color:var(--c-text-secondary);transition:background 180ms ease,color 180ms ease}\
.ui-segmented__item--on{background:var(--c-primary-tint);color:var(--c-emphasis)}\
.ui-family{display:grid;grid-template-columns:1fr 1fr;gap:var(--space-sm)}\
.ui-family__item{display:flex;align-items:center;gap:var(--space-sm);padding:var(--space-sm) var(--space-md);min-height:48px;border-radius:var(--radius-md);border:2px solid var(--c-border);background:var(--c-surface);color:var(--c-text);font-size:var(--fs-md);font-weight:600;transition:border-color 180ms ease}\
.ui-family__item--on{border-color:var(--c-primary)}\
.ui-family__swatch{display:grid;grid-template-columns:repeat(4,10px);height:28px;border-radius:var(--radius-sm);overflow:hidden;border:1px solid var(--c-border);flex:none}";
