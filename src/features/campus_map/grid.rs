//! The campus grid: what the app shares about where you are.
//!
//! Campus is covered by 30 m squares from a fixed origin, so anyone anywhere
//! on campus (a road, a lawn, a parking lot) is in exactly one square, not
//! only inside the named buildings. What is shared is the square plus the
//! spot inside it rounded to 10 m (a 3 × 3 grid in the square):
//! `g30:<col>:<row>:<dx><dy>`, e.g. `g30:41:17:21`. Never coordinates.
//!
//! Sending happens only when the square changes ([`GridTracker`]), with a
//! little hysteresis so GPS jitter on an edge doesn't flip squares; the 10 m
//! spot is whatever the fix that crossed the edge said. A heartbeat re-sends
//! the last value unchanged, because the server forgets a place after 30 min.
//!
//! The origin and sizes are constants on purpose: every phone, and every
//! future version of the map data, must cut the same squares.

use super::zones::ZoneIndex;

/// Prefix (and version) of a shared grid spot.
pub const PREFIX: &str = "g30";
/// Edge of one square, in metres.
pub const CELL_M: f64 = 30.0;
/// Resolution of the spot inside a square, in metres.
pub const STEP_M: f64 = 10.0;
/// Spots per square edge (`CELL_M / STEP_M`).
const STEPS: u8 = 3;
/// South-west corner of the grid, a few hundred metres outside campus.
pub const ORIGIN_LAT: f64 = 10.7225;
pub const ORIGIN_LON: f64 = 79.0110;
/// How far past a square's edge you must be before the square changes.
pub const HYSTERESIS_M: f64 = 8.0;
/// Fixes worse than this are ignored.
pub const MAX_ACCURACY_M: f64 = 50.0;
/// Fixes in a row in a new square before it counts.
pub const CONFIRMATIONS: u32 = 2;
/// Re-send the last value this often, even when nothing changed.
pub const HEARTBEAT_SECS: i64 = 600;

const M_PER_DEG_LAT: f64 = 111_320.0;

fn m_per_deg_lon() -> f64 {
    M_PER_DEG_LAT * ORIGIN_LAT.to_radians().cos()
}

/// Metres east / north of the origin.
pub fn to_xy(lat: f64, lon: f64) -> (f64, f64) {
    (
        (lon - ORIGIN_LON) * m_per_deg_lon(),
        (lat - ORIGIN_LAT) * M_PER_DEG_LAT,
    )
}

/// `(lat, lon)` of a point `x` m east and `y` m north of the origin.
pub fn from_xy(x: f64, y: f64) -> (f64, f64) {
    (
        ORIGIN_LAT + y / M_PER_DEG_LAT,
        ORIGIN_LON + x / m_per_deg_lon(),
    )
}

/// One 30 m square.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub col: i32,
    pub row: i32,
}

impl Cell {
    /// The square holding `(x, y)`.
    pub fn at_xy(x: f64, y: f64) -> Self {
        #[allow(clippy::cast_possible_truncation)] // campus-sized numbers
        Self {
            col: (x / CELL_M).floor() as i32,
            row: (y / CELL_M).floor() as i32,
        }
    }

    /// How far `(x, y)` lies outside this square (0 inside it).
    pub fn outside_by(self, x: f64, y: f64) -> f64 {
        let (x0, y0) = (f64::from(self.col) * CELL_M, f64::from(self.row) * CELL_M);
        let dx = (x0 - x).max(x - (x0 + CELL_M)).max(0.0);
        let dy = (y0 - y).max(y - (y0 + CELL_M)).max(0.0);
        dx.hypot(dy)
    }
}

/// A square plus the 10 m spot inside it: what gets shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub cell: Cell,
    /// Spot column / row inside the square, `0..STEPS`.
    pub dx: u8,
    pub dy: u8,
}

impl Spot {
    /// The spot holding `(lat, lon)`.
    pub fn at(lat: f64, lon: f64) -> Self {
        let (x, y) = to_xy(lat, lon);
        let cell = Cell::at_xy(x, y);
        let step = |v: f64, origin: i32| {
            let inside = v - f64::from(origin) * CELL_M;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..3
            let s = (inside / STEP_M).floor().clamp(0.0, f64::from(STEPS - 1)) as u8;
            s
        };
        Self {
            cell,
            dx: step(x, cell.col),
            dy: step(y, cell.row),
        }
    }

    /// `g30:<col>:<row>:<dx><dy>`.
    pub fn code(self) -> String {
        format!(
            "{PREFIX}:{}:{}:{}{}",
            self.cell.col, self.cell.row, self.dx, self.dy
        )
    }

    /// The spot in a shared code; `None` for anything else (an older zone id).
    pub fn parse(code: &str) -> Option<Self> {
        let mut parts = code.split(':');
        if parts.next()? != PREFIX {
            return None;
        }
        let col = parts.next()?.parse().ok()?;
        let row = parts.next()?.parse().ok()?;
        let sub = parts.next()?.as_bytes();
        if parts.next().is_some() || sub.len() != 2 {
            return None;
        }
        let digit = |b: u8| (b'0'..b'0' + STEPS).contains(&b).then(|| b - b'0');
        Some(Self {
            cell: Cell { col, row },
            dx: digit(sub[0])?,
            dy: digit(sub[1])?,
        })
    }

    /// `(lat, lon)` of the middle of the 10 m spot: where a friend is drawn.
    pub fn center(self) -> (f64, f64) {
        let x = f64::from(self.cell.col) * CELL_M + (f64::from(self.dx) + 0.5) * STEP_M;
        let y = f64::from(self.cell.row) * CELL_M + (f64::from(self.dy) + 0.5) * STEP_M;
        from_xy(x, y)
    }
}

/// What one fix did.
#[derive(Clone, Debug, PartialEq)]
pub enum GridUpdate {
    /// Too inaccurate; ignored.
    Rejected,
    /// Still in the same square (or a change is being confirmed): send nothing.
    Same,
    /// The square changed: share this (`None` = off campus, clear it).
    Changed(Option<Spot>),
}

/// Turns fixes into "share now" decisions: only when the square changes.
#[derive(Debug, Default)]
pub struct GridTracker {
    started: bool,
    /// Confirmed square; `None` = off campus.
    current: Option<Cell>,
    #[allow(clippy::option_option)] // not seen yet / off campus / a square
    candidate: Option<Option<Cell>>,
    streak: u32,
}

impl GridTracker {
    /// Feed one fix. `on_campus`: inside the campus circle. The first usable
    /// fix is shared at once.
    pub fn update(&mut self, lat: f64, lon: f64, accuracy_m: f64, on_campus: bool) -> GridUpdate {
        if !(accuracy_m.is_finite() && accuracy_m <= MAX_ACCURACY_M) {
            return GridUpdate::Rejected;
        }
        let (x, y) = to_xy(lat, lon);
        let spot = on_campus.then(|| Spot::at(lat, lon));
        let seen = spot.map(|s| s.cell);
        if !self.started {
            self.started = true;
            self.current = seen;
            return GridUpdate::Changed(spot);
        }
        // Same square, or only just over the edge: no change.
        let stays = match (self.current, seen) {
            (Some(c), Some(_)) => c.outside_by(x, y) < HYSTERESIS_M,
            (a, b) => a == b,
        };
        if stays {
            self.streak = 0;
            return GridUpdate::Same;
        }
        if self.streak > 0 && self.candidate == Some(seen) {
            self.streak += 1;
        } else {
            self.candidate = Some(seen);
            self.streak = 1;
        }
        if self.streak >= CONFIRMATIONS {
            self.current = seen;
            self.streak = 0;
            return GridUpdate::Changed(spot);
        }
        GridUpdate::Same
    }
}

/// Background sending, where each fix runs in a fresh process: given what
/// was sent last (`(code, unix secs)`), what to send for this fix, if
/// anything. `new` is `None` off campus. Sends when the square changes (with
/// the same hysteresis), or the last value again once the heartbeat is due.
#[allow(clippy::option_option)] // nothing / clear / this spot
pub fn background_send(
    last: Option<&(Option<String>, i64)>,
    new: Option<Spot>,
    x: f64,
    y: f64,
    now: i64,
) -> Option<Option<String>> {
    let Some((last_code, at)) = last else {
        return Some(new.map(Spot::code));
    };
    let last_cell = last_code.as_deref().and_then(Spot::parse).map(|s| s.cell);
    let changed = match (last_cell, new) {
        (Some(c), Some(_)) => c.outside_by(x, y) >= HYSTERESIS_M,
        (None, None) => false,
        _ => true,
    };
    if changed {
        Some(new.map(Spot::code))
    } else if last_code.is_some() && now - at >= HEARTBEAT_SECS {
        Some(last_code.clone())
    } else {
        None
    }
}

/// Words for a spot, from the viewer's own map: the building it is in,
/// "near X" within 150 m of a named place, else "On campus".
pub fn label_at(index: &ZoneIndex, lat: f64, lon: f64) -> String {
    use super::zones::Match;
    match index.locate(lat, lon, 150.0) {
        Some(Match::Inside(z)) if !z.is_campus() => z.name.clone(),
        Some(Match::Near(z, _)) => format!("near {}", z.name),
        _ => "On campus".to_owned(),
    }
}

/// Where a friend is, from what they shared: a grid spot (drawn at its
/// centre) or, from an older app, a zone id (drawn at the zone).
#[derive(Clone, Debug, PartialEq)]
pub enum SharedPlace {
    Spot { lat: f64, lon: f64, label: String },
    Zone { id: String, label: String },
}

impl SharedPlace {
    pub fn from_code(index: &ZoneIndex, code: &str) -> Option<Self> {
        if let Some(spot) = Spot::parse(code) {
            let (lat, lon) = spot.center();
            return Some(Self::Spot {
                lat,
                lon,
                label: label_at(index, lat, lon),
            });
        }
        index.get(code).map(|z| Self::Zone {
            id: z.id.clone(),
            label: z.place_label(),
        })
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Spot { label, .. } | Self::Zone { label, .. } => label,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip_and_reject_junk() {
        let s = Spot {
            cell: Cell { col: 41, row: 17 },
            dx: 2,
            dy: 1,
        };
        assert_eq!(s.code(), "g30:41:17:21");
        assert_eq!(Spot::parse("g30:41:17:21"), Some(s));
        assert_eq!(Spot::parse("g30:-1:3:00").map(|s| s.cell.col), Some(-1));
        for bad in [
            "w133144257",
            "g30:1:2",
            "g30:1:2:3",
            "g30:1:2:30",
            "g30:a:2:00",
            "g31:1:2:00",
            "g30:1:2:00:9",
        ] {
            assert_eq!(Spot::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn spot_centre_is_within_ten_metres_of_the_fix() {
        let (lat, lon) = (10.7301, 79.0187);
        let (clat, clon) = Spot::at(lat, lon).center();
        let (x, y) = to_xy(lat, lon);
        let (cx, cy) = to_xy(clat, clon);
        assert!((x - cx).abs() <= STEP_M / 2.0 + 1e-6 && (y - cy).abs() <= STEP_M / 2.0 + 1e-6);
    }

    /// A fix `east`/`north` metres from the south-west corner of square (40, 20).
    fn at(east: f64, north: f64) -> (f64, f64) {
        from_xy(40.0 * CELL_M + east, 20.0 * CELL_M + north)
    }

    #[test]
    fn sends_only_when_the_square_changes() {
        let mut t = GridTracker::default();
        let (lat, lon) = at(15.0, 15.0);
        assert!(matches!(
            t.update(lat, lon, 5.0, true),
            GridUpdate::Changed(Some(_))
        ));
        // Walking around inside the square: nothing to send.
        for (e, n) in [(2.0, 3.0), (28.0, 27.0), (10.0, 20.0)] {
            let (lat, lon) = at(e, n);
            assert_eq!(t.update(lat, lon, 5.0, true), GridUpdate::Same);
        }
        // 4 m over the edge: within the hysteresis, still the same square.
        let (lat, lon) = at(34.0, 15.0);
        assert_eq!(t.update(lat, lon, 5.0, true), GridUpdate::Same);
        // 12 m over: needs two fixes in a row, then sends the new square.
        let (lat, lon) = at(42.0, 15.0);
        assert_eq!(t.update(lat, lon, 5.0, true), GridUpdate::Same);
        match t.update(lat, lon, 5.0, true) {
            GridUpdate::Changed(Some(s)) => assert_eq!(s.cell, Cell { col: 41, row: 20 }),
            other => panic!("{other:?}"),
        }
        // Inaccurate fixes are ignored; leaving campus clears after two fixes.
        assert_eq!(t.update(lat, lon, 80.0, true), GridUpdate::Rejected);
        assert_eq!(t.update(lat, lon, 5.0, false), GridUpdate::Same);
        assert_eq!(t.update(lat, lon, 5.0, false), GridUpdate::Changed(None));
    }

    #[test]
    fn background_sends_changes_and_heartbeats_only() {
        let (lat, lon) = at(15.0, 15.0);
        let here = Spot::at(lat, lon);
        let (x, y) = to_xy(lat, lon);
        // Nothing sent yet: send.
        assert_eq!(
            background_send(None, Some(here), x, y, 1000),
            Some(Some(here.code()))
        );
        let sent = (Some(here.code()), 1000);
        // Same square, 5 min later: nothing.
        let (lat2, lon2) = at(25.0, 5.0);
        let (x2, y2) = to_xy(lat2, lon2);
        assert_eq!(
            background_send(Some(&sent), Some(Spot::at(lat2, lon2)), x2, y2, 1300),
            None
        );
        // 10 min later: the sent value again (heartbeat), not the new spot.
        assert_eq!(
            background_send(Some(&sent), Some(Spot::at(lat2, lon2)), x2, y2, 1600),
            Some(sent.0.clone())
        );
        // A new square: send it.
        let (lat3, lon3) = at(45.0, 15.0);
        let (x3, y3) = to_xy(lat3, lon3);
        let far = Spot::at(lat3, lon3);
        assert_eq!(
            background_send(Some(&sent), Some(far), x3, y3, 1100),
            Some(Some(far.code()))
        );
        // Off campus: clear once, then nothing.
        assert_eq!(background_send(Some(&sent), None, x3, y3, 1100), Some(None));
        assert_eq!(
            background_send(Some(&(None, 1100)), None, x3, y3, 2000),
            None
        );
    }
}
