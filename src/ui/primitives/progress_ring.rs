//! Circular percentage indicator (SVG stroke-dasharray).

use crate::ui::theme::Tone;
use dioxus::prelude::*;

/// Ring with centred content.
/// - `value`: 0.0..=100.0 (clamped).
/// - `size`: px diameter (default 64).
/// - `tone`: stroke colour role.
/// - `children`: centre content (usually a `Text` with the percentage);
///   when empty, the rounded percentage is shown.
#[component]
pub fn ProgressRing(
    value: f32,
    #[props(default = 64)] size: u16,
    #[props(default = Tone::Primary)] tone: Tone,
    children: Element,
) -> Element {
    let v = value.clamp(0.0, 100.0);
    let stroke = (f32::from(size) * 0.115).max(4.0);
    let r = (f32::from(size) - stroke) / 2.0;
    let centre = f32::from(size) / 2.0;
    rsx! {
        div {
            class: "ui-ring",
            style: "--t:{tone.var()};width:{size}px;height:{size}px;font-size:{f32::from(size) * 0.27}px",
            role: "progressbar",
            "aria-valuemin": "0",
            "aria-valuemax": "100",
            "aria-valuenow": "{v}",
            svg {
                class: "ui-ring__svg",
                width: "{size}",
                height: "{size}",
                view_box: "0 0 {size} {size}",
                circle {
                    cx: "{centre}",
                    cy: "{centre}",
                    r: "{r}",
                    fill: "none",
                    stroke: "var(--c-surface-alt)",
                    stroke_width: "{stroke}",
                }
                // Normalised length: the dash is the percentage itself.
                circle {
                    class: "ui-ring__val",
                    cx: "{centre}",
                    cy: "{centre}",
                    r: "{r}",
                    fill: "none",
                    stroke: "var(--t)",
                    stroke_width: "{stroke}",
                    stroke_linecap: "round",
                    "pathLength": "100",
                    stroke_dasharray: "{v} 100",
                    transform: "rotate(-90 {centre} {centre})",
                }
            }
            div { class: "ui-ring__centre",
                {children}
                span { class: "ui-ring__pct",
                    crate::ui::motion::CountUp { value: format!("{}%", v.round()) }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-ring{position:relative;flex:none}.ui-ring__svg{position:absolute;inset:0}.ui-ring__centre{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;font-weight:800;line-height:1;color:var(--c-text)}.ui-ring__centre:has(>:not(.ui-ring__pct)) .ui-ring__pct{display:none}.ui-ring__val{transition:stroke-dasharray 750ms var(--ease-std)}.ui-enter .ui-ring__val{animation:ui-ring-fill 1500ms var(--ease-std) 180ms backwards}@keyframes ui-ring-fill{from{stroke-dasharray:0 100}}";
