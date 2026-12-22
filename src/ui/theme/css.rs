//! Converts tokens and palettes into CSS custom properties.

use std::fmt::Write as _;

use super::metrics::metric_vars;
use super::palette::{self, Palette, Scheme, ThemeEntry, DEFAULT_DARK};
use super::tokens::{Elevation, FontSize, Radius, Space};

/// Tint alpha for tinted backgrounds (Badge, Banner, active tab pill).
const TINT_DARK: f32 = 0.15;
const TINT_LIGHT: f32 = 0.12;

/// Renders one palette as `--c-bg: ..; --c-surface: ..;` declarations.
pub fn palette_vars(p: &Palette) -> String {
    palette_block(p, TINT_DARK)
}

fn palette_block(p: &Palette, tint: f32) -> String {
    let roles = [
        ("bg", p.bg),
        ("surface", p.surface),
        ("surface-alt", p.surface_alt),
        ("primary", p.primary),
        ("on-primary", p.on_primary),
        ("emphasis", p.emphasis),
        ("text", p.text),
        ("text-secondary", p.text_secondary),
        ("text-muted", p.text_muted),
        ("border", p.border),
        ("success", p.success),
        ("warning", p.warning),
        ("danger", p.danger),
        ("info", p.info),
        ("scrim", p.scrim),
    ];
    let mut out = String::new();
    for (name, value) in roles {
        let _ = write!(out, "--c-{name}:{value};");
    }
    // Pre-computed translucent tints so no CSS colour functions are needed.
    for (name, value) in [
        ("primary", p.primary),
        ("success", p.success),
        ("warning", p.warning),
        ("danger", p.danger),
        ("info", p.info),
        ("text", p.text),
    ] {
        if let Some(rgba) = tint_of(value, tint) {
            let _ = write!(out, "--c-{name}-tint:{rgba};");
        }
    }
    out
}

/// `#rrggbb` → `rgba(r, g, b, alpha)`; `None` for any other notation.
fn tint_of(hex: &str, alpha: f32) -> Option<String> {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
    let channel = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(format!(
        "rgba({},{},{},{alpha})",
        channel(0)?,
        channel(2)?,
        channel(4)?
    ))
}

/// Renders spacing/radius/font/elevation scales as `--space-*`, `--radius-*`,
/// `--fs-*`, `--shadow-*` declarations (mode-independent).
pub fn token_vars() -> String {
    let mut out = String::new();
    for s in Space::ALL {
        let _ = write!(out, "--space-{}:{}px;", s.key(), s.px());
    }
    for r in Radius::ALL {
        let _ = write!(out, "--radius-{}:{};", r.key(), r.css());
    }
    for f in FontSize::ALL {
        let _ = write!(out, "--fs-{}:{}px;", f.key(), f.px());
    }
    out.push_str(&metric_vars());
    out
}

fn shadow_vars(on: bool) -> String {
    let pick = |e: Elevation| if on { e.css() } else { Elevation::None.css() };
    format!(
        "--shadow-low:{};--shadow-high:{};",
        pick(Elevation::Low),
        pick(Elevation::High)
    )
}

/// Declarations a theme rule carries: palette, shadows, the scheme and the
/// theme's own typeface. A typeface override (`data-font`) is applied later by
/// `fonts::append_css`, so it wins at equal specificity.
fn theme_block(entry: &ThemeEntry) -> String {
    let (tint, shadows, scheme) = match entry.scheme {
        Scheme::Dark => (TINT_DARK, shadow_vars(false), "dark"),
        Scheme::Light => (TINT_LIGHT, shadow_vars(true), "light"),
    };
    format!(
        "{}{shadows}{}color-scheme:{scheme};",
        palette_block(&entry.palette(), tint),
        entry.font.vars()
    )
}

fn carbon_coral_dark() -> &'static ThemeEntry {
    palette::find(DEFAULT_DARK).expect("default dark theme is in the catalogue")
}

/// Full theme block:
/// - `:root` carries the tokens and Carbon Coral dark (the default look).
/// - Every dark theme: `[data-dark=id][data-theme=dark]`, and for Auto the
///   same palette on `[data-dark=id][data-theme=auto]` as the base.
/// - Every light theme, after all dark rules: `[data-light=id][data-theme=light]`
///   and, under `prefers-color-scheme: light`, `[data-light=id][data-theme=auto]`.
/// - `.ui-theme-preview[data-pv=id]` for every theme (legacy included, so a
///   preview of a saved Sage or Blue never inherits the app's colours):
///   explicit variables and typeface, independent of the app's own theme. The
///   scope is a plain block, never `.ui-theme` (position:fixed) and never Auto.
pub fn theme_css() -> String {
    let mut css = format!(
        ":root{{{}{}}}",
        token_vars(),
        theme_block(carbon_coral_dark())
    );
    for entry in palette::all().filter(|e| e.scheme == Scheme::Dark) {
        let (id, block) = (entry.id, theme_block(entry));
        let _ = write!(
            css,
            "[data-dark=\"{id}\"][data-theme=\"dark\"],[data-dark=\"{id}\"][data-theme=\"auto\"]{{{block}}}"
        );
    }
    for entry in palette::all().filter(|e| e.scheme == Scheme::Light) {
        let (id, block) = (entry.id, theme_block(entry));
        let _ = write!(
            css,
            "[data-light=\"{id}\"][data-theme=\"light\"]{{{block}}}\
             @media (prefers-color-scheme: light){{[data-light=\"{id}\"][data-theme=\"auto\"]{{{block}}}}}"
        );
    }
    for entry in palette::all() {
        let _ = write!(
            css,
            ".ui-theme-preview[data-pv=\"{}\"]{{{}}}",
            entry.id,
            theme_block(entry)
        );
    }
    css.push_str(".ui-theme-preview{background:var(--c-bg);color:var(--c-text)}");
    css
}

#[cfg(test)]
mod tests {
    use super::super::fonts::{self, Font};
    use super::super::palette::{CATALOG, LEGACY};
    use super::super::selection_tests::contrast;
    use super::*;

    #[test]
    fn tint_parses_hex() {
        assert_eq!(
            tint_of("#ff0080", 0.5).as_deref(),
            Some("rgba(255,0,128,0.5)")
        );
        assert_eq!(tint_of("rgba(0,0,0,1)", 0.5), None);
    }

    /// The `{...}` body of the first rule that starts with `selector`.
    fn rule<'a>(css: &'a str, selector: &str) -> &'a str {
        let start = css
            .find(selector)
            .unwrap_or_else(|| panic!("no rule {selector}"));
        let open = start + css[start..].find('{').unwrap() + 1;
        &css[open..open + css[open..].find('}').unwrap()]
    }

    /// Value of `--c-name` inside a rule body.
    fn var<'a>(body: &'a str, name: &str) -> &'a str {
        let key = format!("--c-{name}:");
        let start = body.find(&key).unwrap_or_else(|| panic!("no {key}")) + key.len();
        &body[start..start + body[start..].find(';').unwrap()]
    }

    #[test]
    fn root_carries_tokens_and_carbon_coral_dark() {
        let css = theme_css();
        let root = rule(&css, ":root{");
        assert!(root.contains("--space-lg:16px"));
        assert!(root.contains("--m-tab-bar-h:60px"));
        assert_eq!(var(root, "bg"), "#000000");
        assert_eq!(var(root, "primary"), "#E95D57");
        assert!(root.contains("color-scheme:dark"));
    }

    #[test]
    fn every_theme_has_its_rules_and_emphasis() {
        let css = theme_css();
        for entry in CATALOG.iter().chain(LEGACY) {
            let (id, p) = (entry.id, entry.palette());
            let selector = match entry.scheme {
                Scheme::Dark => format!("[data-dark=\"{id}\"][data-theme=\"dark\"]"),
                Scheme::Light => format!("[data-light=\"{id}\"][data-theme=\"light\"]"),
            };
            let body = rule(&css, &selector);
            assert_eq!(var(body, "bg"), p.bg, "{id}");
            assert_eq!(var(body, "emphasis"), p.emphasis, "{id}");
            assert!(body.contains(entry.font.vars()), "{id} font");
            assert!(css.contains(&format!(
                "[data-{}=\"{id}\"][data-theme=\"auto\"]",
                match entry.scheme {
                    Scheme::Dark => "dark",
                    Scheme::Light => "light",
                }
            )));
        }
        for entry in CATALOG.iter().chain(LEGACY) {
            let body = rule(
                &css,
                &format!(".ui-theme-preview[data-pv=\"{}\"]", entry.id),
            );
            assert_eq!(var(body, "primary"), entry.palette().primary);
            assert!(body.contains(entry.font.vars()));
        }
    }

    #[test]
    fn preview_scope_is_self_contained_for_every_theme() {
        let css = theme_css();
        for entry in CATALOG.iter().chain(LEGACY) {
            let (id, p) = (entry.id, entry.palette());
            let body = rule(&css, &format!(".ui-theme-preview[data-pv=\"{id}\"]"));
            // Every colour role, the tints and the scheme come from the scope
            // itself, so nothing is inherited from the app's theme.
            for (role, value) in [
                ("bg", p.bg),
                ("surface", p.surface),
                ("surface-alt", p.surface_alt),
                ("primary", p.primary),
                ("on-primary", p.on_primary),
                ("emphasis", p.emphasis),
                ("text", p.text),
                ("text-secondary", p.text_secondary),
                ("text-muted", p.text_muted),
                ("border", p.border),
                ("success", p.success),
                ("warning", p.warning),
                ("danger", p.danger),
                ("info", p.info),
                ("scrim", p.scrim),
            ] {
                assert_eq!(var(body, role), value, "{id} --c-{role}");
            }
            for tint in ["primary", "success", "warning", "danger", "info", "text"] {
                assert!(body.contains(&format!("--c-{tint}-tint:")), "{id} {tint}");
            }
            assert!(body.contains("--shadow-low:") && body.contains("--shadow-high:"));
            assert!(body.contains("color-scheme:"), "{id}");
            assert!(!body.contains("position"), "{id}");
        }
        // Never the fixed app root, never Auto (which depends on the OS).
        assert!(!css.contains("ui-theme-preview[data-theme"));
        assert!(!css.contains(".ui-theme.ui-theme-preview"));
        assert!(!css.contains("ui-theme-preview.ui-theme"));
        let base = rule(&css, ".ui-theme-preview{");
        assert!(!base.contains("position"));
        assert!(base.contains("background:var(--c-bg)") && base.contains("color:var(--c-text)"));
    }

    #[test]
    fn preview_typeface_override_wins_over_the_theme_font() {
        let mut css = theme_css();
        fonts::append_css(&mut css);
        let last_theme_rule = css.rfind("[data-pv=").unwrap();
        for font in Font::ALL.into_iter().filter(|f| *f != Font::Auto) {
            let selector = format!(".ui-theme-preview[data-font='{}']", font.attr());
            let at = css
                .find(&selector)
                .unwrap_or_else(|| panic!("no preview override for {}", font.attr()));
            assert!(
                at > last_theme_rule,
                "{} override precedes the preview theme rules",
                font.attr()
            );
        }
    }

    #[test]
    fn auto_mode_lets_the_light_theme_win_in_a_light_os() {
        let css = theme_css();
        let last_dark = css.rfind("[data-dark=").unwrap();
        let first_light = css.find("[data-light=").unwrap();
        assert!(
            last_dark < first_light,
            "dark rules must precede light rules"
        );
        for entry in CATALOG
            .iter()
            .chain(LEGACY)
            .filter(|e| e.scheme == Scheme::Light)
        {
            let auto = format!(
                "@media (prefers-color-scheme: light){{[data-light=\"{}\"][data-theme=\"auto\"]",
                entry.id
            );
            let dark_auto = css.find("[data-theme=\"auto\"]").unwrap();
            assert!(css.find(&auto).unwrap() > dark_auto, "{}", entry.id);
        }
        // Dark themes are the unconditional base for Auto.
        assert!(css.contains(
            "[data-dark=\"midas-dark\"][data-theme=\"dark\"],[data-dark=\"midas-dark\"][data-theme=\"auto\"]{"
        ));
    }

    #[test]
    fn typeface_override_comes_after_every_theme_rule() {
        let mut css = theme_css();
        let theme_end = css.len();
        fonts::append_css(&mut css);
        for font in Font::ALL.into_iter().filter(|f| *f != Font::Auto) {
            let at = css
                .find(&format!(".ui-theme[data-font='{}']", font.attr()))
                .unwrap_or_else(|| panic!("no override for {}", font.attr()));
            assert!(
                at >= theme_end,
                "{} override precedes theme CSS",
                font.attr()
            );
        }
        assert!(css.rfind("[data-pv=").unwrap() < css.find(".ui-theme[data-font=").unwrap());
        // The provider sets data-font only for an override, so a theme rule
        // alone must already carry its own typeface.
        assert!(
            rule(&css, "[data-dark=\"midas-dark\"]").contains("--theme-heading:'Barlow Condensed'")
        );
    }

    #[test]
    fn generated_css_keeps_text_readable_in_every_catalogue_theme() {
        let css = theme_css();
        for entry in CATALOG {
            let selector = match entry.scheme {
                Scheme::Dark => format!("[data-dark=\"{}\"][data-theme=\"dark\"]", entry.id),
                Scheme::Light => format!("[data-light=\"{}\"][data-theme=\"light\"]", entry.id),
            };
            let body = rule(&css, &selector);
            for bg in ["bg", "surface", "surface-alt"] {
                for fg in [
                    "text",
                    "text-secondary",
                    "text-muted",
                    "emphasis",
                    "success",
                    "warning",
                    "danger",
                    "info",
                ] {
                    let ratio = contrast(var(body, fg), var(body, bg));
                    assert!(ratio >= 4.5, "{} {fg} on {bg}: {ratio:.2}", entry.id);
                }
            }
            assert!(
                contrast(var(body, "on-primary"), var(body, "primary")) >= 4.5,
                "{}",
                entry.id
            );
        }
    }
}
