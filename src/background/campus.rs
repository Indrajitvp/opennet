//! The campus geofence and background zone lookup.
//!
//! One circle around every mapped place (college, hostels, grounds), computed
//! from the bundled zone data, so it follows the map without hard-coded
//! coordinates. Android watches it; inside it, location updates are turned
//! into a grid spot (`campus_map::grid`), sent only when the 30 m square
//! changes, like the map screen does.

use serde::Serialize;

use crate::features::campus_map::grid::Spot;
use crate::features::campus_map::zones::{Match, ZoneIndex};

const CAMPUS_GEOJSON: &str = include_str!(concat!(env!("OUT_DIR"), "/campus.geojson"));
/// Metres per degree of latitude (close enough at campus scale).
const M_PER_DEG_LAT: f64 = 111_320.0;
/// Slack around the outermost mapped point, for GPS error at the edge.
const MARGIN_M: f64 = 150.0;
/// Fixes less accurate than this are ignored (same as the map's tracker).
pub const MAX_ACCURACY_M: f64 = 50.0;

/// A circle on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Circle {
    pub lat: f64,
    pub lon: f64,
    pub radius_m: f64,
}

/// The bundled zones, parsed once per process.
fn index() -> &'static ZoneIndex {
    static INDEX: std::sync::OnceLock<ZoneIndex> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| ZoneIndex::from_geojson(CAMPUS_GEOJSON).unwrap_or_default())
}

/// The smallest-ish circle (bounding-box centre) holding every mapped point,
/// plus [`MARGIN_M`]. Computed once per process.
pub fn geofence() -> Circle {
    static FENCE: std::sync::OnceLock<Circle> = std::sync::OnceLock::new();
    *FENCE.get_or_init(|| {
        bounding_circle(
            index()
                .zones()
                .iter()
                .flat_map(|z| z.rings().iter().flatten().copied()),
        )
    })
}

/// Inside the campus circle.
pub fn on_campus(lat: f64, lon: f64) -> bool {
    let fence = geofence();
    distance_m(&fence, lat, lon) <= fence.radius_m
}

/// The grid spot to share for a fix (see `campus_map::grid`): `None` when
/// too inaccurate to say, `Some(None)` off campus.
#[allow(clippy::option_option)] // ignore / clear / spot
pub fn grid_spot(lat: f64, lon: f64, accuracy_m: f64) -> Option<Option<Spot>> {
    if !(accuracy_m.is_finite() && accuracy_m <= MAX_ACCURACY_M) {
        return None;
    }
    Some(on_campus(lat, lon).then(|| Spot::at(lat, lon)))
}

/// What the background last sent, kept between job processes so it only
/// sends when the square changes (and a heartbeat).
const LAST_SENT_FILE: &str = "presence-last.json";

#[derive(Serialize, serde::Deserialize)]
struct LastSent {
    code: Option<String>,
    at: i64,
}

/// `(code, unix secs)` of the last background send, if any.
pub fn last_sent() -> Option<(Option<String>, i64)> {
    let dir = crate::ui::theme::prefs::data_dir()?;
    let text = std::fs::read_to_string(dir.join(LAST_SENT_FILE)).ok()?;
    let last: LastSent = serde_json::from_str(&text).ok()?;
    Some((last.code, last.at))
}

/// Remembers a successful background send.
pub fn save_last_sent(code: Option<&str>, at: i64) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        return;
    };
    let last = LastSent {
        code: code.map(str::to_owned),
        at,
    };
    let Ok(json) = serde_json::to_string(&last) else {
        return;
    };
    if let Err(e) =
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(LAST_SENT_FILE), json))
    {
        log::warn!("background: could not save the last shared place: {e}");
    }
}

/// Why the last background send failed, kept until a send succeeds (for
/// Settings → Check campus sharing).
const LAST_ERROR_FILE: &str = "presence-last-error.json";

#[derive(Serialize, serde::Deserialize)]
struct LastError {
    message: String,
    at: i64,
}

/// `(message, unix secs)` of the last failed background send, if the latest
/// attempt failed.
pub fn last_error() -> Option<(String, i64)> {
    let dir = crate::ui::theme::prefs::data_dir()?;
    let text = std::fs::read_to_string(dir.join(LAST_ERROR_FILE)).ok()?;
    let e: LastError = serde_json::from_str(&text).ok()?;
    Some((e.message, e.at))
}

/// Records a failed send (`Some`) or clears it after a success (`None`).
pub fn save_last_error(error: Option<(&str, i64)>) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        return;
    };
    let path = dir.join(LAST_ERROR_FILE);
    let result = match error {
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
        Some((message, at)) => {
            let json = serde_json::to_string(&LastError {
                message: message.to_owned(),
                at,
            })
            .unwrap_or_default();
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, json))
        }
    };
    if let Err(e) = result {
        log::warn!("background: could not save the last share error: {e}");
    }
}

/// Circle around `(lon, lat)` points; a 1 km circle at (0, 0) for none.
pub fn bounding_circle(points: impl Iterator<Item = (f64, f64)> + Clone) -> Circle {
    let (mut min_lat, mut max_lat, mut min_lon, mut max_lon) =
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for (lon, lat) in points.clone() {
        min_lat = min_lat.min(lat);
        max_lat = max_lat.max(lat);
        min_lon = min_lon.min(lon);
        max_lon = max_lon.max(lon);
    }
    if min_lat > max_lat {
        return Circle {
            lat: 0.0,
            lon: 0.0,
            radius_m: 1000.0,
        };
    }
    let (lat, lon) = (
        f64::midpoint(min_lat, max_lat),
        f64::midpoint(min_lon, max_lon),
    );
    let m_per_deg_lon = M_PER_DEG_LAT * lat.to_radians().cos();
    let radius = points
        .map(|(plon, plat)| ((plat - lat) * M_PER_DEG_LAT).hypot((plon - lon) * m_per_deg_lon))
        .fold(0.0, f64::max);
    Circle {
        lat,
        lon,
        radius_m: (radius + MARGIN_M).ceil(),
    }
}

/// What one background fix says about where the student is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    /// Too inaccurate to say anything; keep the last zone.
    Unknown,
    /// Outside the campus circle (a late update after leaving): clear the zone.
    OffCampus,
    /// On campus, in this zone (`None`: on campus but in no named place).
    Zone(Option<String>),
}

fn distance_m(a: &Circle, lat: f64, lon: f64) -> f64 {
    let m_per_deg_lon = M_PER_DEG_LAT * a.lat.to_radians().cos();
    ((lat - a.lat) * M_PER_DEG_LAT).hypot((lon - a.lon) * m_per_deg_lon)
}

/// Zone for one fix: smallest outline containing it, else the nearest within
/// [`snap_radius`](crate::features::campus_map::zones::snap_radius); the campus
/// outline itself counts as "no named place".
pub fn whereabouts(lat: f64, lon: f64, accuracy_m: f64) -> Whereabouts {
    if !(accuracy_m.is_finite() && accuracy_m <= MAX_ACCURACY_M) {
        return Whereabouts::Unknown;
    }
    if distance_m(&geofence(), lat, lon) > geofence().radius_m {
        return Whereabouts::OffCampus;
    }
    let index = index();
    let zone = index
        .locate(
            lat,
            lon,
            crate::features::campus_map::zones::snap_radius(accuracy_m),
        )
        .and_then(|m| {
            let z = match m {
                Match::Inside(z) | Match::Near(z, _) => z,
            };
            (z.kind != "campus").then(|| z.id.clone())
        });
    Whereabouts::Zone(zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_covers_every_point_with_margin() {
        let pts = [(79.0, 10.0), (79.01, 10.0), (79.0, 10.01)];
        let c = bounding_circle(pts.iter().copied());
        assert!((c.lat - 10.005).abs() < 1e-9 && (c.lon - 79.005).abs() < 1e-9);
        // Half-diagonal of a ~1.1 km square is ~780 m, plus the margin.
        assert!(c.radius_m > 900.0 && c.radius_m < 960.0, "{}", c.radius_m);
    }

    #[test]
    fn bundled_map_gives_a_real_circle() {
        let c = geofence();
        assert!(c.radius_m > MARGIN_M && c.radius_m < 5_000.0, "{c:?}");
    }

    #[test]
    fn inaccurate_fix_is_unknown() {
        assert_eq!(whereabouts(10.0, 79.0, 200.0), Whereabouts::Unknown);
        assert_eq!(whereabouts(10.0, 79.0, f64::NAN), Whereabouts::Unknown);
    }

    #[test]
    fn far_away_is_off_campus_and_centre_is_on() {
        assert_eq!(whereabouts(0.0, 0.0, 10.0), Whereabouts::OffCampus);
        let c = geofence();
        assert!(matches!(
            whereabouts(c.lat, c.lon, 10.0),
            Whereabouts::Zone(_)
        ));
        assert!(on_campus(c.lat, c.lon) && !on_campus(0.0, 0.0));
    }

    #[test]
    fn grid_spot_ignores_bad_fixes_and_clears_off_campus() {
        let c = geofence();
        assert_eq!(grid_spot(c.lat, c.lon, 200.0), None);
        assert_eq!(grid_spot(0.0, 0.0, 10.0), Some(None));
        assert!(matches!(grid_spot(c.lat, c.lon, 10.0), Some(Some(_))));
    }
}
