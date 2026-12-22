//! Numeric − value + control (hours per weekday, day corrections).

use dioxus::prelude::*;

/// Bounded integer stepper; buttons are `TOUCH_MIN` squares and disable at bounds.
/// - `value`, `min`, `max`, `step` (default 1).
/// - `label`: accessible name (visible label usually in the surrounding ListRow).
/// - `format`: optional display override for the value (e.g. "+2").
/// - `vertical`: + on top, value, − below (fits narrow corners).
/// - `onchange(new_value)`.
#[component]
pub fn Stepper(
    value: i32,
    min: i32,
    max: i32,
    #[props(default = 1)] step: i32,
    label: String,
    format: Option<String>,
    #[props(default)] vertical: bool,
    onchange: EventHandler<i32>,
) -> Element {
    let class = if vertical {
        "ui-stepper ui-stepper--vertical"
    } else {
        "ui-stepper"
    };
    let shown = format.clone().unwrap_or_else(|| value.to_string());
    let can_dec = value > min;
    let can_inc = value < max;
    let step = step.max(1);
    rsx! {
        div { class, role: "group", "aria-label": "{label}",
            button {
                class: "ui-stepper__btn ui-press",
                disabled: !can_dec,
                "aria-label": "Decrease {label}",
                onclick: move |_| onchange.call((value - step).max(min)),
                "\u{2212}"
            }
            span { class: "ui-stepper__value", "{shown}" }
            button {
                class: "ui-stepper__btn ui-press",
                disabled: !can_inc,
                "aria-label": "Increase {label}",
                onclick: move |_| onchange.call((value + step).min(max)),
                "+"
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-stepper{display:inline-flex;align-items:center;gap:var(--space-xs)}.ui-stepper__btn{width:var(--m-touch-min);height:var(--m-touch-min);display:inline-flex;align-items:center;justify-content:center;border-radius:var(--radius-full);background:var(--c-surface-alt);color:var(--c-emphasis);font-size:var(--fs-lg);font-weight:600}.ui-stepper__btn:disabled{opacity:.4;cursor:default}.ui-stepper__value{min-width:32px;text-align:center;font-size:var(--fs-md);font-weight:600}.ui-stepper--vertical{flex-direction:column-reverse}";
