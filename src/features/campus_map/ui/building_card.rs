//! The words on the info card for a tapped building (pure: no UI, no map data).
//!
//! The card names the place, says what it is, how big it is and how far it is
//! from the user's last fix. A missing or off-campus fix reads "Distance
//! unknown", never a huge or zero number.

use crate::features::campus_map::sim::haversine_m;

/// A path on foot is longer than the straight line between two points.
const WALK_DETOUR: f64 = 1.3;
/// A relaxed walking pace.
const WALK_M_PER_MIN: f64 = 80.0;
/// A fix farther than this from a building is not a walk across campus; show
/// "unknown" rather than a distance that would only confuse (campus is ~1 km).
const MAX_CARD_DISTANCE_M: f64 = 3_000.0;
/// Under this the building is next to you.
const NEXT_TO_YOU_M: f64 = 10.0;

/// A tapped place, as the card needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceInfo {
    pub name: String,
    /// Zone kind from the map data (`building`, `area`, ...).
    pub zone_kind: String,
    /// Class from the map data (`academic`, `food`, `park`, ...), when known.
    pub class: Option<String>,
    pub levels: Option<f64>,
    pub height: Option<f64>,
    /// Optional description from the map data.
    pub about: Option<String>,
    /// Footprint in square metres, from the zone index.
    pub area_m2: Option<f64>,
    /// A `(lat, lon)` point inside the place, to measure the walk to.
    pub at: Option<(f64, f64)>,
}

/// What the card shows, ready to print.
#[derive(Clone, Debug, PartialEq)]
pub struct CardLines {
    pub title: String,
    /// `Academic building · 3 floors · 1,240 m² footprint`.
    pub facts: String,
    /// `120 m · 2 min walk`, or `Distance unknown`.
    pub distance: String,
    pub about: Option<String>,
}

/// What kind of place this is, in words.
pub fn kind_label(zone_kind: &str, class: Option<&str>) -> &'static str {
    match (zone_kind, class) {
        (_, Some("academic")) => "Academic building",
        (_, Some("food")) => "Food and canteen",
        (_, Some("hostel")) => "Hostel",
        (_, Some("worship")) => "Place of worship",
        (_, Some("shop")) => "Shop",
        (_, Some("tier")) => "Seating tier",
        (_, Some("stage")) => "Stage",
        (_, Some("column")) => "Columns",
        (_, Some("pitch" | "sports")) => "Sports ground",
        (_, Some("park")) => "Park",
        (_, Some("trees")) => "Tree cover",
        (_, Some("water")) => "Water",
        (_, Some("parking")) => "Parking",
        (_, Some("farm")) => "Farm",
        (_, Some("garden")) => "Garden",
        (_, Some("paved")) => "Paved area",
        (_, Some("track")) => "Track",
        (_, Some("construction")) => "Construction site",
        ("building", _) => "Building",
        ("area", _) => "Open area",
        _ => "Place",
    }
}

/// `3 floors`, `1 floor · ~12 m`, `~6 m tall`; `None` when the data says neither.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked finite and positive
pub fn floors_text(levels: Option<f64>, height: Option<f64>) -> Option<String> {
    let floors = levels
        .filter(|l| l.is_finite() && *l >= 0.5)
        .map(|l| l.round() as u32);
    let metres = height
        .filter(|h| h.is_finite() && *h >= 0.5)
        .map(|h| h.round() as u32);
    match (floors, metres) {
        (Some(f), Some(m)) => Some(format!("{} · ~{m} m", floors_word(f))),
        (Some(f), None) => Some(floors_word(f)),
        (None, Some(m)) => Some(format!("~{m} m tall")),
        (None, None) => None,
    }
}

fn floors_word(n: u32) -> String {
    if n == 1 {
        "1 floor".to_owned()
    } else {
        format!("{n} floors")
    }
}

/// `1,240 m²` under a hectare, `1.4 ha` above; `None` for a missing area.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked finite and >= 1
pub fn area_text(m2: f64) -> Option<String> {
    if !m2.is_finite() || m2 < 1.0 {
        return None;
    }
    if m2 >= 10_000.0 {
        return Some(format!("{:.1} ha", m2 / 10_000.0));
    }
    Some(format!("{} m²", with_commas(m2.round() as u64)))
}

/// `1240` becomes `1,240`.
fn with_commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Whole minutes to walk `straight_m` metres: the straight line times 1.3 at
/// 80 m/min, rounded up, at least 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // non-negative, small
pub fn walk_minutes(straight_m: f64) -> u32 {
    let m = if straight_m.is_finite() {
        straight_m.max(0.0)
    } else {
        0.0
    };
    ((m * WALK_DETOUR / WALK_M_PER_MIN).ceil() as u32).max(1)
}

/// The distance from the user's last fix to a place, in metres, or `None` when
/// it cannot be said: no fix, no point in the place, an invalid coordinate, a
/// fix off campus, or a result too far to be a walk on campus.
pub fn distance_to_place(
    fix: Option<(f64, f64)>,
    place: Option<(f64, f64)>,
    fix_on_campus: bool,
) -> Option<f64> {
    let (fix, place) = (fix?, place?);
    let valid = |p: (f64, f64)| {
        p.0.is_finite() && p.1.is_finite() && p.0.abs() <= 90.0 && p.1.abs() <= 180.0
    };
    if !fix_on_campus || !valid(fix) || !valid(place) {
        return None;
    }
    let d = haversine_m(fix, place);
    (d.is_finite() && d <= MAX_CARD_DISTANCE_M).then_some(d)
}

/// `120 m · 2 min walk`, `1.5 km · 25 min walk`, `Right next to you`, or
/// `Distance unknown`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // non-negative, <= 3 km
pub fn distance_text(distance_m: Option<f64>) -> String {
    let Some(d) = distance_m.filter(|d| d.is_finite() && *d >= 0.0) else {
        return "Distance unknown".to_owned();
    };
    if d < NEXT_TO_YOU_M {
        return "Right next to you".to_owned();
    }
    // Round the number shown, but work out the walk from the real distance.
    let step = if d < 100.0 { 5.0 } else { 10.0 };
    let shown = (d / step).round() * step;
    let how_far = if shown >= 1000.0 {
        format!("{:.1} km", shown / 1000.0)
    } else {
        format!("{} m", shown as u32)
    };
    format!("{how_far} · {} min walk", walk_minutes(d))
}

/// Everything the card prints for a place and a distance.
pub fn card_lines(place: &PlaceInfo, distance_m: Option<f64>) -> CardLines {
    let class = place.class.as_deref();
    // Seating tiers, stages and columns have no floors worth naming.
    let plain = matches!(class, Some("tier" | "stage" | "column"));
    let mut facts = vec![kind_label(&place.zone_kind, class).to_owned()];
    if place.zone_kind == "building" {
        let levels = if plain { None } else { place.levels };
        facts.extend(floors_text(levels, place.height));
    }
    if let Some(a) = place.area_m2.and_then(area_text) {
        facts.push(format!("{a} footprint"));
    }
    CardLines {
        title: place.name.clone(),
        facts: facts.join(" · "),
        distance: distance_text(distance_m),
        about: place
            .about
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(zone_kind: &str, class: Option<&str>) -> PlaceInfo {
        PlaceInfo {
            name: "Library".into(),
            zone_kind: zone_kind.into(),
            class: class.map(str::to_owned),
            levels: Some(3.0),
            height: None,
            about: None,
            area_m2: Some(1240.4),
            at: Some((10.7289, 79.0147)),
        }
    }

    #[test]
    fn walk_is_the_straight_line_times_1_3_at_80_m_a_minute() {
        assert_eq!(walk_minutes(0.0), 1, "at least a minute");
        assert_eq!(walk_minutes(60.0), 1); // 78 m of path
        assert_eq!(walk_minutes(80.0), 2); // 104 m of path
        assert_eq!(walk_minutes(400.0), 7); // 520 m of path = 6.5 min
        assert_eq!(walk_minutes(f64::NAN), 1);
        assert_eq!(walk_minutes(-5.0), 1);
    }

    #[test]
    fn distance_wording() {
        assert_eq!(distance_text(None), "Distance unknown");
        assert_eq!(distance_text(Some(f64::NAN)), "Distance unknown");
        assert_eq!(distance_text(Some(-1.0)), "Distance unknown");
        assert_eq!(distance_text(Some(4.0)), "Right next to you");
        assert_eq!(distance_text(Some(42.0)), "40 m · 1 min walk");
        assert_eq!(distance_text(Some(120.0)), "120 m · 2 min walk");
        assert_eq!(distance_text(Some(1500.0)), "1.5 km · 25 min walk");
        // 996 m rounds up to a whole kilometre, never "1000 m".
        assert_eq!(distance_text(Some(996.0)), "1.0 km · 17 min walk");
    }

    #[test]
    fn area_wording() {
        assert_eq!(area_text(0.0), None);
        assert_eq!(area_text(f64::NAN), None);
        assert_eq!(area_text(f64::INFINITY), None);
        assert_eq!(area_text(86.4).as_deref(), Some("86 m²"));
        assert_eq!(area_text(1240.4).as_deref(), Some("1,240 m²"));
        assert_eq!(area_text(9999.0).as_deref(), Some("9,999 m²"));
        assert_eq!(area_text(14_000.0).as_deref(), Some("1.4 ha"));
    }

    #[test]
    fn floors_wording() {
        assert_eq!(floors_text(Some(3.0), None).as_deref(), Some("3 floors"));
        assert_eq!(floors_text(Some(1.0), None).as_deref(), Some("1 floor"));
        assert_eq!(
            floors_text(Some(1.0), Some(12.0)).as_deref(),
            Some("1 floor · ~12 m")
        );
        assert_eq!(floors_text(None, Some(6.2)).as_deref(), Some("~6 m tall"));
        assert_eq!(floors_text(None, None), None);
        assert_eq!(floors_text(Some(0.0), Some(f64::NAN)), None);
    }

    #[test]
    fn kinds_in_words() {
        assert_eq!(
            kind_label("building", Some("academic")),
            "Academic building"
        );
        assert_eq!(kind_label("building", Some("other")), "Building");
        assert_eq!(kind_label("building", None), "Building");
        assert_eq!(kind_label("area", Some("pitch")), "Sports ground");
        assert_eq!(kind_label("area", Some("something-new")), "Open area");
        assert_eq!(kind_label("poi", None), "Place");
    }

    // Two points ~35 m apart on campus.
    const HERE: (f64, f64) = (10.7289, 79.0147);
    const THERE: (f64, f64) = (10.7292, 79.0149);

    #[test]
    fn distance_needs_a_usable_fix_on_campus() {
        let d = distance_to_place(Some(HERE), Some(THERE), true).expect("a distance");
        assert!((30.0..45.0).contains(&d), "{d}");
        assert_eq!(distance_to_place(None, Some(THERE), true), None, "no fix");
        assert_eq!(distance_to_place(Some(HERE), None, true), None, "no place");
        assert_eq!(
            distance_to_place(Some(HERE), Some(THERE), false),
            None,
            "off campus"
        );
        // A fix in another city is off campus, whatever the flag says.
        assert_eq!(
            distance_to_place(Some((13.08, 80.27)), Some(THERE), true),
            None,
            "too far to be a campus walk"
        );
        assert_eq!(
            distance_to_place(Some((f64::NAN, 79.0)), Some(THERE), true),
            None
        );
        assert_eq!(
            distance_to_place(Some((95.0, 79.0)), Some(THERE), true),
            None
        );
    }

    #[test]
    fn card_for_a_building() {
        let lines = card_lines(&place("building", Some("academic")), Some(120.0));
        assert_eq!(lines.title, "Library");
        assert_eq!(
            lines.facts,
            "Academic building · 3 floors · 1,240 m² footprint"
        );
        assert_eq!(lines.distance, "120 m · 2 min walk");
        assert_eq!(lines.about, None);
    }

    #[test]
    fn card_for_plain_structures_and_areas() {
        let tier = card_lines(&place("building", Some("tier")), None);
        assert_eq!(tier.facts, "Seating tier · 1,240 m² footprint");
        assert_eq!(tier.distance, "Distance unknown");

        let mut ground = place("area", Some("pitch"));
        ground.levels = None;
        ground.area_m2 = None;
        assert_eq!(card_lines(&ground, None).facts, "Sports ground");
    }

    #[test]
    fn about_text_is_trimmed_and_empty_is_dropped() {
        let mut p = place("building", None);
        p.about = Some("  Open to all students.  ".into());
        assert_eq!(
            card_lines(&p, None).about.as_deref(),
            Some("Open to all students.")
        );
        p.about = Some("   ".into());
        assert_eq!(card_lines(&p, None).about, None);
    }
}
