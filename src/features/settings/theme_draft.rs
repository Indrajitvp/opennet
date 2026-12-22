//! Appearance gallery logic with no UI: the draft a person edits while
//! browsing themes, how it turns into one saved `Appearance`, and how the
//! catalogue is grouped for the gallery. Nothing here touches disk.

use crate::ui::theme::{palette, Appearance, Category, Font, Scheme, ThemeEntry, ThemeMode};

/// Gallery group order. Dark themes use the first four, light themes the last.
/// `Category::Legacy` is deliberately absent: Sage and Blue stay out of the
/// gallery.
const ORDER: [Category; 5] = [
    Category::Signature,
    Category::Bold,
    Category::Calm,
    Category::Neutral,
    Category::Light,
];

/// Every gallery theme of `scheme`, grouped by category in gallery order
/// (catalogue order inside a group). Empty groups are left out; each
/// non-legacy theme appears exactly once.
pub fn groups(scheme: Scheme) -> Vec<(Category, Vec<&'static ThemeEntry>)> {
    ORDER
        .into_iter()
        .filter_map(|category| {
            let entries: Vec<_> = palette::CATALOG
                .iter()
                .filter(|e| e.scheme == scheme && e.category == category)
                .collect();
            (!entries.is_empty()).then_some((category, entries))
        })
        .collect()
}

/// What the gallery sheet is editing: the scheme being browsed, a theme for
/// each slot and the typeface. It starts as the saved choice, so a slot that
/// is never touched stays exactly as saved (a legacy Sage slot included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draft {
    scheme: Scheme,
    light: &'static str,
    dark: &'static str,
    font: Font,
}

impl Draft {
    /// The saved choice, browsing the scheme in force (`system_dark` only
    /// matters in Auto mode).
    pub fn new(saved: &Appearance, system_dark: bool) -> Self {
        Self {
            scheme: saved.resolved(system_dark).scheme,
            light: saved.light,
            dark: saved.dark,
            font: saved.font,
        }
    }

    pub const fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Switches the scheme being browsed; the drafted slots stay as they are.
    pub fn browse(&mut self, scheme: Scheme) {
        self.scheme = scheme;
    }

    /// Theme id drafted for the browsed scheme.
    pub const fn browsed_id(&self) -> &'static str {
        match self.scheme {
            Scheme::Light => self.light,
            Scheme::Dark => self.dark,
        }
    }

    pub const fn font(&self) -> Font {
        self.font
    }

    pub fn set_font(&mut self, font: Font) {
        self.font = font;
    }

    /// Chooses a gallery theme for its own scheme's slot. Unknown ids and
    /// legacy entries are refused (`false`) and change nothing.
    pub fn pick(&mut self, id: &str) -> bool {
        let Some(entry) = palette::find(id).filter(|e| e.category != Category::Legacy) else {
            return false;
        };
        match entry.scheme {
            Scheme::Light => self.light = entry.id,
            Scheme::Dark => self.dark = entry.id,
        }
        true
    }

    /// The one `Appearance` Apply saves: the mode stays as saved, the slots and
    /// the typeface come from the draft.
    pub fn build(&self, saved: &Appearance) -> Appearance {
        Appearance {
            mode: saved.mode,
            light: self.light,
            dark: self.dark,
            font: self.font,
        }
    }

    /// False when Apply would save what is already saved.
    pub fn is_changed(&self, saved: &Appearance) -> bool {
        self.build(saved) != *saved
    }
}

/// Theme swatches the Appearance section shows for `appearance`: the theme in
/// force for a fixed mode, both slots (light then dark) in Auto, as the
/// system decides which applies.
pub fn shown_themes(appearance: &Appearance) -> Vec<&'static ThemeEntry> {
    let light = palette::resolve(appearance.light, Scheme::Light);
    let dark = palette::resolve(appearance.dark, Scheme::Dark);
    match appearance.mode {
        ThemeMode::Light => vec![light],
        ThemeMode::Dark => vec![dark],
        ThemeMode::Auto => vec![light, dark],
    }
}

/// "Midas", or in Auto with two different names "Rosé Dawn (light) · Midas (dark)".
pub fn theme_summary(appearance: &Appearance) -> String {
    match shown_themes(appearance).as_slice() {
        [light, dark] if light.name != dark.name => {
            format!("{} (light) · {} (dark)", light.name, dark.name)
        }
        [first, ..] => first.name.to_owned(),
        [] => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> Appearance {
        Appearance {
            mode: ThemeMode::Auto,
            light: "swiss-light",
            dark: "midas-dark",
            font: Font::Auto,
        }
    }

    #[test]
    fn untouched_draft_is_a_no_op() {
        let saved = saved();
        for system_dark in [false, true] {
            let draft = Draft::new(&saved, system_dark);
            assert_eq!(draft.build(&saved), saved);
            assert!(!draft.is_changed(&saved));
        }
        // Browsing the other scheme or re-picking the saved theme changes nothing.
        let mut draft = Draft::new(&saved, true);
        draft.browse(Scheme::Light);
        assert!(draft.pick("swiss-light"));
        assert!(!draft.is_changed(&saved));
    }

    #[test]
    fn draft_starts_on_the_scheme_in_force() {
        let mut saved = saved();
        assert_eq!(Draft::new(&saved, true).scheme(), Scheme::Dark);
        assert_eq!(Draft::new(&saved, false).scheme(), Scheme::Light);
        saved.mode = ThemeMode::Light;
        assert_eq!(Draft::new(&saved, true).scheme(), Scheme::Light);
        saved.mode = ThemeMode::Dark;
        assert_eq!(Draft::new(&saved, false).scheme(), Scheme::Dark);
        assert_eq!(Draft::new(&saved, false).browsed_id(), "midas-dark");
    }

    #[test]
    fn a_pick_changes_only_the_slot_of_its_scheme() {
        let saved = saved();
        let mut draft = Draft::new(&saved, true);
        assert!(draft.pick("voltage-dark"));
        let built = draft.build(&saved);
        assert_eq!(built.dark, "voltage-dark");
        assert_eq!(built.light, saved.light);
        assert_eq!((built.mode, built.font), (saved.mode, saved.font));
        assert!(draft.is_changed(&saved));

        let mut draft = Draft::new(&saved, true);
        assert!(draft.pick("delft-light"));
        let built = draft.build(&saved);
        assert_eq!(built.light, "delft-light");
        assert_eq!(built.dark, saved.dark);
    }

    #[test]
    fn browsing_does_not_edit_either_slot() {
        let saved = saved();
        let mut draft = Draft::new(&saved, true);
        draft.browse(Scheme::Light);
        assert_eq!(draft.browsed_id(), "swiss-light");
        draft.browse(Scheme::Dark);
        assert_eq!(draft.browsed_id(), "midas-dark");
        assert!(!draft.is_changed(&saved));
    }

    #[test]
    fn the_mode_is_kept_as_saved() {
        for mode in ThemeMode::ALL {
            let saved = Appearance { mode, ..saved() };
            let mut draft = Draft::new(&saved, false);
            draft.pick("voltage-dark");
            assert_eq!(draft.build(&saved).mode, mode);
        }
    }

    #[test]
    fn font_auto_stays_auto_until_chosen() {
        let saved = saved();
        let mut draft = Draft::new(&saved, true);
        draft.pick("voltage-dark");
        assert_eq!(draft.build(&saved).font, Font::Auto);
        assert_eq!(draft.font(), Font::Auto);

        draft.set_font(Font::Geist);
        assert_eq!(draft.build(&saved).font, Font::Geist);
        assert!(draft.is_changed(&saved));

        // Going back to Auto on a saved override is a change; on Auto it is not.
        let overridden = Appearance {
            font: Font::Geist,
            ..saved
        };
        let mut draft = Draft::new(&overridden, true);
        assert!(!draft.is_changed(&overridden));
        draft.set_font(Font::Auto);
        assert_eq!(draft.build(&overridden).font, Font::Auto);
        assert!(draft.is_changed(&overridden));
        let mut draft = Draft::new(&saved, true);
        draft.set_font(Font::Auto);
        assert!(!draft.is_changed(&saved));
    }

    #[test]
    fn legacy_slots_survive_when_not_touched() {
        let sage = Appearance {
            mode: ThemeMode::Auto,
            light: "sage-light",
            dark: "sage-dark",
            font: Font::Auto,
        };
        let mut draft = Draft::new(&sage, true);
        assert!(!draft.is_changed(&sage));
        draft.pick("midas-dark");
        let built = draft.build(&sage);
        assert_eq!((built.light, built.dark), ("sage-light", "midas-dark"));
    }

    #[test]
    fn unknown_and_legacy_ids_are_refused() {
        let saved = saved();
        let mut draft = Draft::new(&saved, true);
        for id in ["nope", "", "sage-dark", "blue-light"] {
            assert!(!draft.pick(id), "{id}");
        }
        assert!(!draft.is_changed(&saved));
    }

    #[test]
    fn every_gallery_theme_appears_exactly_once() {
        let listed: Vec<&str> = [Scheme::Dark, Scheme::Light]
            .into_iter()
            .flat_map(groups)
            .flat_map(|(_, entries)| entries.into_iter().map(|e| e.id))
            .collect();
        let mut expected: Vec<&str> = palette::CATALOG
            .iter()
            .filter(|e| e.category != Category::Legacy)
            .map(|e| e.id)
            .collect();
        assert_eq!(listed.len(), expected.len());
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        expected.sort_unstable();
        assert_eq!(sorted, expected);
        sorted.dedup();
        assert_eq!(sorted.len(), expected.len(), "a theme is listed twice");
        assert!(!listed
            .iter()
            .any(|id| id.starts_with("sage") || id.starts_with("blue")));
    }

    #[test]
    fn groups_are_in_a_stable_order_and_match_their_scheme() {
        let dark = groups(Scheme::Dark);
        let names: Vec<_> = dark.iter().map(|(c, _)| c.label()).collect();
        assert_eq!(names, ["Signature", "Bold", "Calm", "Neutral"]);
        let light = groups(Scheme::Light);
        assert_eq!(light.len(), 1, "light has one list");
        assert_eq!(light[0].0, Category::Light);
        for (scheme, set) in [(Scheme::Dark, dark), (Scheme::Light, light)] {
            for (category, entries) in set {
                assert!(!entries.is_empty());
                assert!(entries
                    .iter()
                    .all(|e| e.scheme == scheme && e.category == category));
            }
        }
        // Inside a group, catalogue order.
        let signature = &groups(Scheme::Dark)[0].1;
        let ids: Vec<_> = signature.iter().map(|e| e.id).collect();
        assert_eq!(ids, ["carbon-coral-dark", "midas-dark", "afterparty-dark"]);
        assert_eq!(groups(Scheme::Dark), groups(Scheme::Dark));
    }

    #[test]
    fn summary_names_the_theme_in_force() {
        let mut a = saved();
        assert_eq!(theme_summary(&a), "Swiss (light) · Midas (dark)");
        assert_eq!(shown_themes(&a).len(), 2);
        a.mode = ThemeMode::Dark;
        assert_eq!(theme_summary(&a), "Midas");
        a.mode = ThemeMode::Light;
        assert_eq!(theme_summary(&a), "Swiss");
        let coral = Appearance::default();
        assert_eq!(theme_summary(&coral), "Carbon Coral");
        let sage = Appearance {
            light: "sage-light",
            dark: "sage-dark",
            ..coral
        };
        assert_eq!(theme_summary(&sage), "Sage");
    }
}
