use std::time::Duration;

use dioxus::prelude::*;

use super::super::theme_draft::{groups, Draft};
use crate::ui::primitives::{
    Align, Axis, Badge, Banner, Button, Card, CardVariant, Chip, Icon, IconName, ListRow,
    ProgressRing, Sheet, Stack, TabItem, Tabs, TabsVariant, Text, TextVariant,
};
use crate::ui::theme::{use_theme, Appearance, Font, Scheme, Space, ThemeEntry, ThemeMode, Tone};

/// Whether the OS is in dark mode, asked of the webview; dark when it cannot
/// answer (the app's own default look).
pub async fn system_prefers_dark() -> bool {
    let mut eval =
        document::eval("dioxus.send(window.matchMedia('(prefers-color-scheme: dark)').matches)");
    tokio::time::timeout(Duration::from_secs(1), eval.recv::<bool>())
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(true)
}

/// Error text for a failed save, shown where the person is looking.
pub fn save_error(e: &std::io::Error) -> String {
    format!("Couldn't save the theme: {e}. Your previous choice is still in use.")
}

/// Small swatch of one theme, drawn in that theme's own `ui-theme-preview`
/// scope: background, accent and status colours plus "Aa" in its heading type.
#[component]
fn Swatch(id: &'static str) -> Element {
    rsx! {
        span { class: "ui-theme-preview ui-tgal__swatch", "data-pv": id, "aria-hidden": "true",
            span { class: "ui-tgal__aa", "Aa" }
            span { class: "ui-tgal__dot ui-tgal__dot--alt" }
            span { class: "ui-tgal__dot ui-tgal__dot--primary" }
            span { class: "ui-tgal__dot ui-tgal__dot--success" }
            span { class: "ui-tgal__dot ui-tgal__dot--warning" }
            span { class: "ui-tgal__dot ui-tgal__dot--danger" }
        }
    }
}

/// The swatches of the theme(s) in force, for the Appearance summary row.
#[component]
pub fn SwatchStrip(ids: Vec<&'static str>) -> Element {
    rsx! {
        div { class: "ui-tgal__strip",
            for id in ids {
                Swatch { key: "{id}", id }
            }
        }
    }
}

#[component]
fn ThemeTile(entry: &'static ThemeEntry, on: bool, onpick: EventHandler<&'static str>) -> Element {
    let id = entry.id;
    rsx! {
        button {
            r#type: "button",
            role: "radio",
            "aria-checked": if on { "true" } else { "false" },
            class: if on { "ui-tgal__tile ui-press ui-tgal__tile--on" } else { "ui-tgal__tile ui-press" },
            onclick: move |_| onpick.call(id),
            Swatch { id }
            span { class: "ui-tgal__name",
                span { "{entry.name}" }
                if on {
                    Icon { name: IconName::Check, size: 16 }
                }
            }
        }
    }
}

/// A miniature screen built from the real components with sample data, drawn
/// in its own `ui-theme-preview` scope: the theme's variables and typeface,
/// never the app's (and never `.ui-theme`, which is the fixed app root).
/// `Font::Auto` leaves the scope on the theme's own typeface.
#[component]
fn ThemePreview(id: &'static str, font: Font) -> Element {
    rsx! {
        div {
            class: "ui-theme-preview ui-tgal__preview",
            "data-pv": id,
            "data-font": (font != Font::Auto).then(|| font.attr()),
            "aria-hidden": "true",
            "inert": "true",
            Card {
                Stack { axis: Axis::Vertical, gap: Space::Md,
                    Stack { axis: Axis::Horizontal, gap: Space::Md, align: Align::Center,
                        ProgressRing { value: 82.0, size: 64, span { "82%" } }
                        Stack { axis: Axis::Vertical, gap: Space::Xs,
                            Text { variant: TextVariant::Heading, "Sample" }
                            Text { variant: TextVariant::Caption, "Above the 75% line" }
                        }
                    }
                    Card { variant: CardVariant::Tinted, padded: false,
                        ListRow {
                            title: "Data Structures",
                            subtitle: "Mon · 10:00",
                            leading: IconName::Book,
                            chevron: false,
                            trailing: rsx! {
                                Badge { label: "Present", tone: Tone::Success }
                            },
                        }
                    }
                    Stack { axis: Axis::Horizontal, gap: Space::Sm, wrap: true,
                        Badge { label: "Warning", tone: Tone::Warning }
                        Badge { label: "Absent", tone: Tone::Danger }
                        Badge { label: "Notice", tone: Tone::Info }
                        Badge { label: "Accent", tone: Tone::Primary }
                    }
                    Button { label: "Primary action", full_width: true }
                }
            }
        }
    }
}

/// "Change theme" sheet: browse Light or Dark themes by category, pick a
/// typeface and see a preview, all on a local draft. Only Apply saves (once,
/// through `ThemeHandle::apply`); dismissing in any way drops the draft.
/// - `open`: the caller resets `draft` and `error` before setting it.
#[component]
pub fn ThemeGallery(
    open: Signal<bool>,
    draft: Signal<Draft>,
    error: Signal<Option<String>>,
) -> Element {
    let mut theme = use_theme();
    let (mut open, mut error) = (open, error);
    let saved: Appearance = (theme.appearance)();
    let current = draft();
    let changed = current.is_changed(&saved);
    let scheme = current.scheme();
    let tab_items = vec![
        TabItem {
            key: "light".into(),
            label: "Light".into(),
        },
        TabItem {
            key: "dark".into(),
            label: "Dark".into(),
        },
    ];
    let message = error();
    let apply = move |_| {
        let saved = *theme.appearance.peek();
        let next = draft.peek().build(&saved);
        match theme.apply(next) {
            Ok(()) => {
                error.set(None);
                open.set(false);
            }
            Err(e) => {
                log::warn!("theme: could not save appearance: {e}");
                error.set(Some(save_error(&e)));
            }
        }
    };
    rsx! {
        Sheet {
            open: open(),
            title: "Change theme",
            on_close: move |()| open.set(false),
            footer: rsx! {
                div { class: "ui-tgal__footer",
                    if let Some(text) = message {
                        Banner {
                            tone: Tone::Danger,
                            message: text,
                            on_close: move |()| error.set(None),
                        }
                    }
                    Button {
                        label: "Apply",
                        full_width: true,
                        disabled: !changed,
                        onclick: apply,
                    }
                }
            },
            div { class: "ui-tgal",
                // A fixed mode only ever shows one scheme, so offering the other
                // would save a choice with no visible effect until the mode changes.
                if saved.mode == ThemeMode::Auto {
                    Tabs {
                        items: tab_items,
                        selected: if scheme == Scheme::Light { "light" } else { "dark" },
                        variant: TabsVariant::Pill,
                        equal_width: true,
                        onchange: move |key: String| {
                            error.set(None);
                            draft.write().browse(if key == "light" { Scheme::Light } else { Scheme::Dark });
                        },
                    }
                }
                ThemePreview { id: current.browsed_id(), font: current.font() }
                for (category , entries) in groups(scheme) {
                    div { key: "{category.label()}", class: "ui-tgal__group",
                        Text { variant: TextVariant::Label, "{category.label()}" }
                        div { class: "ui-tgal__grid", role: "radiogroup", "aria-label": "{category.label()} themes",
                            for entry in entries {
                                ThemeTile {
                                    key: "{entry.id}",
                                    entry,
                                    on: current.browsed_id() == entry.id,
                                    onpick: move |id: &'static str| {
                                        error.set(None);
                                        draft.write().pick(id);
                                    },
                                }
                            }
                        }
                    }
                }
                div { class: "ui-tgal__group",
                    Text { variant: TextVariant::Label, "Typeface" }
                    Stack { axis: Axis::Horizontal, gap: Space::Sm, wrap: true,
                        for font in Font::ALL {
                            Chip {
                                key: "{font.attr()}",
                                label: font.label().to_owned(),
                                selected: current.font() == font,
                                onclick: move |_| {
                                    error.set(None);
                                    draft.write().set_font(font);
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Gallery layout only; every colour comes from variables (the app's, or a
/// preview scope's), never from a literal.
pub(crate) const CSS: &str = "\
.ui-tgal{display:flex;flex-direction:column;gap:var(--space-lg)}\
.ui-tgal__group{display:flex;flex-direction:column;gap:var(--space-sm)}\
.ui-tgal__grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:var(--space-sm)}\
.ui-tgal__tile{display:flex;flex-direction:column;gap:var(--space-sm);min-width:0;padding:var(--space-sm);border-radius:var(--radius-md);border:2px solid var(--c-border);background:var(--c-surface);color:var(--c-text);text-align:start}\
.ui-tgal__tile--on{border-color:var(--c-primary);background:var(--c-surface-alt)}\
.ui-tgal__name{display:flex;align-items:center;justify-content:space-between;gap:var(--space-xs);padding:0 var(--space-xs);font-size:var(--fs-sm);font-weight:600}\
.ui-tgal__swatch{display:flex;align-items:center;gap:var(--space-xs);min-width:0;height:44px;padding:0 var(--space-sm);border-radius:var(--radius-sm);border:1px solid var(--c-border);overflow:hidden}\
.ui-tgal__aa{flex:none;margin-right:var(--space-xs);font-family:var(--theme-heading,Urbanist),system-ui,sans-serif;font-size:var(--fs-lg);font-weight:800;line-height:1}\
.ui-tgal__dot{flex:none;width:12px;height:12px;border-radius:var(--radius-full)}\
.ui-tgal__dot--alt{background:var(--c-surface-alt);border:1px solid var(--c-border)}\
.ui-tgal__dot--primary{background:var(--c-primary)}\
.ui-tgal__dot--success{background:var(--c-success)}\
.ui-tgal__dot--warning{background:var(--c-warning)}\
.ui-tgal__dot--danger{background:var(--c-danger)}\
.ui-tgal__strip{display:flex;flex-direction:column;gap:var(--space-xs)}\
.ui-tgal__strip .ui-tgal__swatch{height:32px}\
.ui-tgal__preview{padding:var(--space-md);border-radius:var(--radius-md);border:1px solid var(--c-border);pointer-events:none;user-select:none}\
.ui-tgal__footer{display:flex;flex-direction:column;gap:var(--space-sm);width:100%}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_css_uses_variables_only() {
        assert!(!CSS.contains('#'), "no colour literals");
        assert!(!CSS.contains("rgb"), "no colour literals");
        assert!(
            !CSS.contains("fixed"),
            "the sheet and the app root own fixed"
        );
        // Swatches and the preview read the scope they sit in.
        for needed in [
            ".ui-tgal__swatch",
            ".ui-tgal__preview",
            ".ui-tgal__tile--on",
        ] {
            assert!(CSS.contains(needed), "{needed}");
        }
        for class in ["alt", "primary", "success", "warning", "danger"] {
            assert!(CSS.contains(&format!(".ui-tgal__dot--{class}")), "{class}");
        }
    }

    #[test]
    fn gallery_css_is_balanced() {
        assert_eq!(CSS.matches('{').count(), CSS.matches('}').count());
    }

    #[test]
    fn save_error_names_the_reason_and_the_kept_choice() {
        let text = save_error(&std::io::Error::other("disk full"));
        assert!(text.contains("disk full"));
        assert!(text.contains("previous choice"));
    }
}
