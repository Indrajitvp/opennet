//! Button. Covers primary/secondary/ghost/danger actions and icon-only buttons.

use super::icon::{Icon, IconName};
use super::spinner::Spinner;
use dioxus::prelude::*;

/// Visual emphasis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// Filled with `primary`.
    #[default]
    Primary,
    /// Transparent, 1px `border` outline, semibold primary text.
    Secondary,
    /// Transparent, primary-coloured text (toolbar/inline actions).
    Ghost,
    /// Filled with `danger` (logout, delete).
    Danger,
}

/// Height/padding preset. `Md` meets the 44px touch target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// Pressable button.
/// - `label`: text; `None` + `icon` = icon-only (then `aria_label` is required).
/// - `icon`: leading icon.
/// - `loading`: shows a Spinner in place of the icon and blocks presses.
/// - `disabled`, `full_width`.
/// - `onclick`: press handler (not called while loading/disabled).
#[component]
pub fn Button(
    label: Option<String>,
    icon: Option<IconName>,
    aria_label: Option<String>,
    #[props(default)] variant: ButtonVariant,
    #[props(default)] size: ButtonSize,
    #[props(default)] loading: bool,
    #[props(default)] disabled: bool,
    #[props(default)] full_width: bool,
    onclick: Option<EventHandler<MouseEvent>>,
) -> Element {
    let variant_class = match variant {
        ButtonVariant::Primary => "ui-btn--primary",
        ButtonVariant::Secondary => "ui-btn--secondary",
        ButtonVariant::Ghost => "ui-btn--ghost",
        ButtonVariant::Danger => "ui-btn--danger",
    };
    let size_class = match size {
        ButtonSize::Sm => "ui-btn--sm",
        ButtonSize::Md => "ui-btn--md",
        ButtonSize::Lg => "ui-btn--lg",
    };
    let icon_only = label.is_none() && icon.is_some();
    let mut class = format!("ui-btn ui-press {variant_class} {size_class}");
    if icon_only {
        class.push_str(" ui-btn--icon");
    }
    if full_width {
        class.push_str(" ui-btn--full");
    }
    let blocked = loading || disabled;
    let icon_px = if size == ButtonSize::Sm { 16 } else { 20 };
    rsx! {
        button {
            class,
            r#type: "button",
            disabled: blocked,
            "aria-label": aria_label.clone(),
            "aria-busy": if loading { "true" },
            onclick: move |e| {
                if blocked {
                    return;
                }
                if let Some(h) = &onclick {
                    h.call(e);
                }
            },
            if loading {
                Spinner { size: icon_px }
            } else if let Some(name) = icon {
                Icon { name, size: icon_px }
            }
            if let Some(l) = &label {
                span { class: "ui-btn__label", "{l}" }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-btn{display:inline-flex;align-items:center;justify-content:center;gap:var(--space-sm);border-radius:var(--radius-full);font-weight:600;white-space:nowrap;transition:transform 120ms ease,background 160ms ease,opacity 160ms ease}.ui-btn:disabled{opacity:0.5;cursor:default}.ui-btn--sm{height:32px;padding:0 var(--space-md);font-size:var(--fs-sm)}.ui-btn--md{height:48px;padding:0 var(--space-lg);font-size:var(--fs-md)}.ui-btn--lg{height:56px;padding:0 var(--space-xl);font-size:var(--fs-md)}.ui-btn--icon{padding:0;width:48px;height:48px}.ui-btn--full{display:flex;width:100%}.ui-btn--primary{background:var(--c-primary);color:var(--c-on-primary)}.ui-btn--secondary{background:transparent;color:var(--c-emphasis);border:1px solid var(--c-border)}.ui-btn--ghost{background:transparent;color:var(--c-emphasis)}.ui-btn--ghost.ui-btn--icon{color:var(--c-text)}.ui-btn--ghost:active:not(:disabled){background:var(--c-text-tint)}.ui-btn--danger{background:var(--c-danger);color:var(--c-bg)}.ui-btn .ui-spinner__ring{border-color:currentColor;border-top-color:transparent}";
