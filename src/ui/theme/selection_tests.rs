use super::palette::{find, Category, Scheme, CATALOG, DEFAULT_DARK, DEFAULT_LIGHT, LEGACY};
use crate::ui::theme::fonts::Font;

fn channel_value(hex: &str, start: usize) -> u8 {
    u8::from_str_radix(&hex[start..start + 2], 16).unwrap()
}

fn luminance(hex: &str) -> f64 {
    let channel = |start| {
        let v = f64::from(channel_value(hex, start)) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055_f64).powf(2.4)
        }
    };
    0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
}

/// WCAG contrast ratio between two `#rrggbb` colours.
pub(super) fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn assert_readable(id: &str, text: &str, background: &str) {
    assert!(
        contrast(text, background) >= 4.5,
        "{id}: {text} on {background}"
    );
}

/// Straight-line distance between two `#rrggbb` colours in sRGB space.
fn distance(a: &str, b: &str) -> f64 {
    [1, 3, 5]
        .into_iter()
        .map(|start| {
            let d = f64::from(channel_value(a, start)) - f64::from(channel_value(b, start));
            d * d
        })
        .sum::<f64>()
        .sqrt()
}

#[test]
fn named_themes_have_readable_labels_on_cards_and_buttons() {
    for entry in CATALOG {
        let p = entry.palette();
        for bg in [p.bg, p.surface, p.surface_alt] {
            for fg in [
                p.text,
                p.text_secondary,
                p.text_muted,
                p.emphasis,
                p.success,
                p.warning,
                p.danger,
                p.info,
            ] {
                assert_readable(entry.id, fg, bg);
            }
        }
        assert_readable(entry.id, p.on_primary, p.primary);
    }
}

#[test]
fn catalogue_has_fifteen_dark_and_seven_light_themes() {
    let count = |scheme| CATALOG.iter().filter(|e| e.scheme == scheme).count();
    assert_eq!(count(Scheme::Dark), 15);
    assert_eq!(count(Scheme::Light), 7);
    let in_category = |category| CATALOG.iter().filter(|e| e.category == category).count();
    assert_eq!(in_category(Category::Signature), 3);
    assert_eq!(in_category(Category::Bold), 5);
    assert_eq!(in_category(Category::Calm), 4);
    assert_eq!(in_category(Category::Neutral), 3);
    assert_eq!(in_category(Category::Light), 7);
}

#[test]
fn ids_are_unique_and_match_their_scheme() {
    let mut seen = std::collections::HashSet::new();
    for entry in CATALOG.iter().chain(LEGACY) {
        assert!(seen.insert(entry.id), "duplicate id {}", entry.id);
        let suffix = match entry.scheme {
            Scheme::Light => "-light",
            Scheme::Dark => "-dark",
        };
        assert!(
            entry.id.ends_with(suffix),
            "{} is {:?}",
            entry.id,
            entry.scheme
        );
    }
}

#[test]
fn every_theme_has_its_own_bundled_typeface() {
    for entry in CATALOG.iter().chain(LEGACY) {
        assert_ne!(entry.font, Font::Auto, "{}", entry.id);
        assert!(!entry.font.vars().is_empty(), "{}", entry.id);
    }
}

#[test]
fn defaults_are_carbon_coral_with_inter_and_plex() {
    let light = find(DEFAULT_LIGHT).unwrap();
    let dark = find(DEFAULT_DARK).unwrap();
    assert_eq!((light.name, light.scheme), ("Carbon Coral", Scheme::Light));
    assert_eq!((dark.name, dark.scheme), ("Carbon Coral", Scheme::Dark));
    assert_eq!(light.font, Font::InterPlex);
    assert_eq!(dark.font, Font::InterPlex);
    assert_eq!(dark.palette().primary, "#E95D57");
}

#[test]
fn legacy_sage_and_blue_are_hidden_and_use_primary_as_emphasis() {
    let ids: Vec<_> = LEGACY.iter().map(|e| e.id).collect();
    assert_eq!(ids, ["sage-light", "sage-dark", "blue-light", "blue-dark"]);
    for entry in LEGACY {
        assert_eq!(entry.category, Category::Legacy);
        assert_eq!(entry.palette().emphasis, entry.palette().primary);
        assert!(CATALOG.iter().all(|c| c.id != entry.id));
    }
}

#[test]
fn overlapping_pairs_are_visibly_different_themes() {
    let pairs = [
        ("midas-dark", "champagne-dark"),
        ("ignition-dark", "graphite-dark"),
        ("afterparty-dark", "neon-kyoto-dark"),
    ];
    for (a, b) in pairs {
        let (a, b) = (find(a).unwrap().palette(), find(b).unwrap().palette());
        assert!(distance(a.bg, b.bg) >= 15.0, "{} vs {}", a.bg, b.bg);
        assert!(
            distance(a.surface, b.surface) >= 20.0,
            "{} vs {}",
            a.surface,
            b.surface
        );
        assert!(
            distance(a.primary, b.primary) >= 60.0,
            "{} vs {}",
            a.primary,
            b.primary
        );
    }
}
