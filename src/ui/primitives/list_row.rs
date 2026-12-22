//! Standard row for lists and menus (settings, feature links, key/value info).
//! Replaces separate "list card", "info row" and "menu item" components.

use super::icon::{Icon, IconName};
use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// A single row: [leading icon] title/subtitle … [trailing] [chevron].
/// - `title`: primary text.
/// - `subtitle`: secondary line.
/// - `value`: right-aligned value text (key/value rows, e.g. "Hostel: A-Block").
/// - `leading`: icon in a circle.
/// - `initial`: text (e.g. first letter) in the 48px circle instead of an icon.
/// - `status_tone`: colours `value` (trailing status text, semibold).
/// - `trailing`: custom right element (Badge, Switch); overrides `value`.
/// - `chevron`: show a ›; defaults to `true` when `onclick` is set.
/// - `disabled`.
/// - `onclick`: makes the row pressable.
/// Rows placed in a `Card { padded: false }` get hairline dividers between them.
#[component]
pub fn ListRow(
    title: String,
    subtitle: Option<String>,
    value: Option<String>,
    leading: Option<IconName>,
    initial: Option<String>,
    status_tone: Option<Tone>,
    trailing: Option<Element>,
    chevron: Option<bool>,
    #[props(default)] disabled: bool,
    onclick: Option<EventHandler<MouseEvent>>,
) -> Element {
    let pressable = onclick.is_some() && !disabled;
    let show_chevron = chevron.unwrap_or(onclick.is_some());
    let mut class = String::from("ui-row");
    if subtitle.is_some() {
        class.push_str(" ui-row--two-line");
    }
    if leading.is_some() || initial.is_some() {
        class.push_str(" ui-row--leading");
    }
    if pressable {
        class.push_str(" ui-press ui-row--pressable");
    }
    if disabled {
        class.push_str(" ui-row--disabled");
    }
    rsx! {
        div {
            class,
            role: if pressable { "button" },
            "aria-disabled": if disabled { "true" },
            onclick: move |e| {
                if disabled {
                    return;
                }
                if let Some(h) = &onclick {
                    h.call(e);
                }
            },
            if let Some(ch) = &initial {
                span { class: "ui-row__leading ui-row__leading--text", "{ch}" }
            } else if let Some(icon) = leading {
                span { class: "ui-row__leading",
                    Icon { name: icon, size: 18 }
                }
            }
            div { class: "ui-row__text",
                span { class: "ui-row__title", "{title}" }
                if let Some(sub) = &subtitle {
                    span { class: "ui-row__subtitle", "{sub}" }
                }
            }
            if let Some(t) = trailing {
                div { class: "ui-row__trailing", {t} }
            } else if let Some(v) = &value {
                span {
                    class: if status_tone.is_some() { "ui-row__value ui-row__value--status" } else { "ui-row__value" },
                    style: if let Some(t) = status_tone { "color:{t.text_var()}" },
                    "{v}"
                }
            }
            if show_chevron {
                span { class: "ui-row__chevron",
                    Icon { name: IconName::ChevronRight, size: 18 }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-row{position:relative;display:flex;align-items:center;gap:var(--space-md);min-height:var(--m-row-h-compact);padding:var(--space-sm) var(--space-lg)}.ui-row--two-line{min-height:64px}.ui-row+.ui-row::before{content:'';position:absolute;top:0;right:0;left:var(--space-lg);border-top:1px solid var(--c-border)}.ui-row--leading+.ui-row--leading::before{left:calc(var(--space-lg) + 48px + var(--space-md))}.ui-row--pressable{cursor:pointer}.ui-row--pressable:active{background:var(--c-surface-alt)}.ui-row--disabled{opacity:0.45}.ui-row__leading{flex:none;display:flex;align-items:center;justify-content:center;width:48px;height:48px;border-radius:var(--radius-full);background:var(--c-surface-alt);color:var(--c-primary)}.ui-row__leading--text{font-size:var(--fs-lg);font-weight:600;color:var(--c-text)}.ui-row__text{flex:1;min-width:0;display:flex;flex-direction:column;gap:2px}.ui-row__title{font-size:17px;font-weight:600;line-height:1.35;color:var(--c-text);overflow:hidden;text-overflow:ellipsis}.ui-row__subtitle{font-size:var(--fs-md);line-height:1.35;color:var(--c-text-secondary)}.ui-row__value--status{font-weight:600}.ui-row__value{flex:none;font-size:var(--fs-md);color:var(--c-text-secondary);text-align:end}.ui-row__trailing{flex:none;display:flex;align-items:center}.ui-row__chevron{flex:none;color:var(--c-text-muted);margin-inline-end:calc(-1 * var(--space-xs))}";
