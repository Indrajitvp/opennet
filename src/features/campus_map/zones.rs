//! Campus zones: which named place a GPS position falls in.
//!
//! Zones come from `assets/map/campus.geojson` (private map data, fetched by
//! `tools/fetch-map.sh`; `build.rs` falls back to `campus.sample.geojson`).
//! Matching is done on-device; only the resulting zone id would ever leave the phone.

use serde::Deserialize;

/// Metres per degree of latitude (close enough at campus scale).
const M_PER_DEG_LAT: f64 = 111_320.0;

/// A named place on campus: a building, ground, canteen or the campus itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Outer rings as `(lon, lat)`; a multipolygon has several.
    rings: Vec<Vec<(f64, f64)>>,
    /// Approximate area in square metres; smaller zones win when nested.
    pub area_m2: f64,
}

/// Snap radius bounds. Outside every building, the nearest named place this
/// close still counts ("near Canopy"). A floor, not just the GPS accuracy: a
/// sharp ±3 m fix a few metres outside a building used to snap to nothing and
/// report the whole campus.
pub const MIN_SNAP_M: f64 = 30.0;
pub const MAX_SNAP_M: f64 = 40.0;

/// How far outside an outline a fix with this accuracy still snaps to it.
pub fn snap_radius(accuracy_m: f64) -> f64 {
    accuracy_m.clamp(MIN_SNAP_M, MAX_SNAP_M)
}

impl Zone {
    /// The campus outline: "somewhere on campus", not a place to pin.
    pub fn is_campus(&self) -> bool {
        self.kind == "campus"
    }

    /// What to call someone's place: the zone name, or "On campus" for the
    /// outline (its name, the university's, reads like a building).
    pub fn place_label(&self) -> String {
        if self.is_campus() {
            "On campus".to_owned()
        } else {
            self.name.clone()
        }
    }
}

/// Every zone on the map, ready for point lookups.
#[derive(Debug, Clone, Default)]
pub struct ZoneIndex {
    zones: Vec<Zone>,
}

/// How a position was matched to a zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Match<'a> {
    /// The position is inside the zone's outline.
    Inside(&'a Zone),
    /// Outside every outline but within the snap distance of this zone's edge.
    Near(&'a Zone, f64),
}

impl Zone {
    /// Outer rings as `(lon, lat)`; a multipolygon has several.
    pub fn rings(&self) -> &[Vec<(f64, f64)>] {
        &self.rings
    }
}

impl<'a> Match<'a> {
    pub fn zone(self) -> &'a Zone {
        match self {
            Match::Inside(z) | Match::Near(z, _) => z,
        }
    }
}

#[derive(Deserialize)]
struct Collection {
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    properties: Props,
    geometry: Geometry,
}

#[derive(Deserialize)]
struct Props {
    id: String,
    #[serde(default)]
    name: String,
    kind: String,
    #[serde(default)]
    zone: bool,
}

#[derive(Deserialize)]
struct Geometry {
    #[serde(rename = "type")]
    kind: String,
    /// Shape depends on `kind`; only polygons are decoded further.
    coordinates: serde_json::Value,
}

impl ZoneIndex {
    /// Parse the campus `GeoJSON`, keeping only features marked `zone: true`.
    pub fn from_geojson(text: &str) -> Result<Self, serde_json::Error> {
        let fc: Collection = serde_json::from_str(text)?;
        let zones = fc
            .features
            .into_iter()
            .filter(|f| f.properties.zone)
            .filter_map(|f| {
                let Geometry { kind, coordinates } = f.geometry;
                let rings: Vec<Vec<(f64, f64)>> = match kind.as_str() {
                    "Polygon" => serde_json::from_value::<Vec<Vec<[f64; 2]>>>(coordinates)
                        .ok()?
                        .into_iter()
                        .take(1)
                        .map(to_ring)
                        .collect(),
                    "MultiPolygon" => {
                        serde_json::from_value::<Vec<Vec<Vec<[f64; 2]>>>>(coordinates)
                            .ok()?
                            .into_iter()
                            .filter_map(|p| p.into_iter().next())
                            .map(to_ring)
                            .collect()
                    }
                    _ => return None,
                };
                if rings.is_empty() {
                    return None;
                }
                let area_m2 = rings.iter().map(|r| ring_area_m2(r)).sum();
                Some(Zone {
                    id: f.properties.id,
                    name: f.properties.name,
                    kind: f.properties.kind,
                    rings,
                    area_m2,
                })
            })
            .collect();
        Ok(Self { zones })
    }

    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    pub fn get(&self, id: &str) -> Option<&Zone> {
        self.zones.iter().find(|z| z.id == id)
    }

    /// Find the zone for a position.
    ///
    /// The smallest zone containing the point wins, so "SOC" beats the campus
    /// outline around it. If no building/area contains it, the nearest one within
    /// `snap_m` metres is used (GPS drift outside a small canteen); the campus
    /// outline is only the last resort.
    pub fn locate(&self, lat: f64, lon: f64, snap_m: f64) -> Option<Match<'_>> {
        let inside = self
            .zones
            .iter()
            .filter(|z| z.rings.iter().any(|r| contains(r, lon, lat)))
            .min_by(|a, b| a.area_m2.total_cmp(&b.area_m2));

        if let Some(z) = inside.filter(|z| z.kind != "campus") {
            return Some(Match::Inside(z));
        }

        let near = self
            .zones
            .iter()
            .filter(|z| z.kind != "campus")
            .map(|z| {
                (
                    z,
                    z.rings
                        .iter()
                        .map(|r| ring_distance_m(r, lon, lat))
                        .fold(f64::INFINITY, f64::min),
                )
            })
            .filter(|(_, d)| *d <= snap_m)
            .min_by(|a, b| a.1.total_cmp(&b.1));

        match (near, inside) {
            (Some((z, d)), _) => Some(Match::Near(z, d)),
            (None, Some(campus)) => Some(Match::Inside(campus)),
            (None, None) => None,
        }
    }
}

fn to_ring(r: Vec<[f64; 2]>) -> Vec<(f64, f64)> {
    r.into_iter().map(|[lon, lat]| (lon, lat)).collect()
}

/// Even-odd ray casting in lon/lat space (fine at campus scale).
fn contains(ring: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut inside = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (xi, yi) = ring[i];
        let (xj, yj) = ring[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Project to local metres around `lat0` (equirectangular).
fn to_m(lon: f64, lat: f64, lat0: f64) -> (f64, f64) {
    (
        lon * M_PER_DEG_LAT * lat0.to_radians().cos(),
        lat * M_PER_DEG_LAT,
    )
}

fn ring_area_m2(ring: &[(f64, f64)]) -> f64 {
    let lat0 = ring.first().map_or(0.0, |p| p.1);
    let pts: Vec<_> = ring.iter().map(|&(x, y)| to_m(x, y, lat0)).collect();
    let twice: f64 = pts
        .windows(2)
        .map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1)
        .sum();
    twice.abs() / 2.0
}

/// Distance in metres from a point to the nearest edge of a ring.
fn ring_distance_m(ring: &[(f64, f64)], lon: f64, lat: f64) -> f64 {
    let p = to_m(lon, lat, lat);
    ring.windows(2)
        .map(|w| {
            let a = to_m(w[0].0, w[0].1, lat);
            let b = to_m(w[1].0, w[1].1, lat);
            segment_distance(p, a, b)
        })
        .fold(f64::INFINITY, f64::min)
}

fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

// Needs the real campus map (see build.rs); skipped with the sample.
#[cfg(all(test, real_map))]
mod tests {
    use super::*;

    fn index() -> ZoneIndex {
        ZoneIndex::from_geojson(include_str!(concat!(env!("OUT_DIR"), "/campus.geojson"))).unwrap()
    }

    fn name_at(idx: &ZoneIndex, lat: f64, lon: f64) -> Option<String> {
        idx.locate(lat, lon, 12.0).map(|m| m.zone().name.clone())
    }

    #[test]
    fn loads_the_zones_we_care_about() {
        let idx = index();
        for name in [
            "SOC",
            "New Krishna Canteen (KC)",
            "Old Canopy",
            "New Canopy",
            "Southern Canopy",
            "Shanmugha Canteen",
            "Vela Cafe",
            "Open Auditorium",
            "Students Welfare",
            "City Union Bank",
        ] {
            assert!(idx.zones().iter().any(|z| z.name == name), "missing {name}");
        }
    }

    #[test]
    fn point_inside_building_beats_campus() {
        let idx = index();
        // Centre of the SOC outline.
        assert_eq!(name_at(&idx, 10.728_80, 79.020_25).as_deref(), Some("SOC"));
        assert_eq!(
            name_at(&idx, 10.727_22, 79.019_96).as_deref(),
            Some("New Krishna Canteen (KC)")
        );
        assert_eq!(
            name_at(&idx, 10.729_07, 79.019_58).as_deref(),
            Some("New Canopy")
        );
    }

    #[test]
    fn drift_just_outside_a_building_snaps_to_it() {
        let idx = index();
        // ~5 m north of KC's northern edge (10.727431).
        let m = idx
            .locate(10.727_431 + 5.0 / M_PER_DEG_LAT, 79.019_96, 12.0)
            .unwrap();
        assert!(
            matches!(m, Match::Near(z, d) if z.name.contains("KC") && d < 6.0),
            "{m:?}"
        );
    }

    #[test]
    fn open_ground_inside_campus_falls_back_to_campus() {
        let idx = index();
        let m = idx
            .locate(10.7262, 79.0230, 5.0)
            .map(|m| m.zone().kind.clone());
        assert_eq!(m.as_deref(), Some("campus"));
    }

    #[test]
    fn far_away_is_nowhere() {
        assert!(index().locate(10.80, 79.14, 12.0).is_none());
    }
}

#[cfg(test)]
mod snap_tests {
    use super::*;

    #[test]
    fn sharp_gps_still_snaps_to_a_nearby_building() {
        // The bug: ±3 m GPS a few metres outside a building reported campus.
        assert_eq!(snap_radius(3.0), MIN_SNAP_M);
        assert_eq!(snap_radius(35.0), 35.0);
        assert_eq!(snap_radius(50.0), MAX_SNAP_M);
    }

    #[test]
    fn campus_outline_reads_on_campus() {
        let zone = |kind: &str| Zone {
            id: "z".into(),
            name: "Sastra Deemed University".into(),
            kind: kind.into(),
            rings: Vec::new(),
            area_m2: 0.0,
        };
        assert_eq!(zone("campus").place_label(), "On campus");
        assert_eq!(zone("building").place_label(), "Sastra Deemed University");
    }
}
