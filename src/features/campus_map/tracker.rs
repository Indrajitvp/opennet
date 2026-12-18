//! Turns a stream of noisy GPS fixes into a stable "current zone".
//!
//! Raw fixes jump between neighbouring buildings (old canopy vs SOC are ~30 m
//! apart). The tracker drops inaccurate fixes and only switches zone after the
//! same new zone is seen several times in a row.

use super::zones::{Match, ZoneIndex};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    pub lat: f64,
    pub lon: f64,
    /// Reported accuracy radius in metres.
    pub accuracy_m: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct TrackerConfig {
    /// Fixes worse than this are ignored entirely.
    pub max_accuracy_m: f64,
    /// How far outside an outline we still snap to it: the fix's accuracy,
    /// kept within `min_snap_m..=max_snap_m`.
    pub min_snap_m: f64,
    pub max_snap_m: f64,
    /// Consecutive fixes needed before switching to a new zone.
    pub confirmations: u32,
}

impl Default for TrackerConfig {
    fn default() -> Self {
        Self {
            max_accuracy_m: 50.0,
            min_snap_m: super::zones::MIN_SNAP_M,
            max_snap_m: super::zones::MAX_SNAP_M,
            confirmations: 2,
        }
    }
}

/// What one fix did to the tracker.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// Accuracy too poor; the fix was ignored.
    Rejected,
    /// Zone unchanged (or a switch is still being confirmed).
    Same,
    /// The confirmed zone changed. `None` means off campus.
    Changed(Option<String>),
}

#[derive(Debug, Default)]
pub struct ZoneTracker {
    config: TrackerConfig,
    current: Option<String>,
    /// Zone being confirmed; only meaningful while `streak > 0`.
    candidate: Option<String>,
    streak: u32,
    started: bool,
}

impl ZoneTracker {
    pub fn new(config: TrackerConfig) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    /// Id of the confirmed zone, `None` when off campus or unknown.
    #[cfg(all(test, real_map))]
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Feed one fix. The very first usable fix is accepted immediately.
    pub fn update(&mut self, index: &ZoneIndex, fix: Fix) -> Update {
        if fix.accuracy_m > self.config.max_accuracy_m {
            return Update::Rejected;
        }
        let snap = fix
            .accuracy_m
            .clamp(self.config.min_snap_m, self.config.max_snap_m);
        let seen = index
            .locate(fix.lat, fix.lon, snap)
            .map(|m: Match<'_>| m.zone().id.clone());

        if !self.started {
            self.started = true;
            self.current.clone_from(&seen);
            return Update::Changed(seen);
        }
        if seen == self.current {
            self.streak = 0;
            return Update::Same;
        }
        if self.streak > 0 && self.candidate == seen {
            self.streak += 1;
        } else {
            self.candidate.clone_from(&seen);
            self.streak = 1;
        }
        if self.streak >= self.config.confirmations {
            self.current.clone_from(&seen);
            self.streak = 0;
            return Update::Changed(seen);
        }
        Update::Same
    }
}

// Needs the real campus map (see build.rs); skipped with the sample.
#[cfg(all(test, real_map))]
mod tests {
    use super::*;

    fn index() -> ZoneIndex {
        ZoneIndex::from_geojson(include_str!(concat!(env!("OUT_DIR"), "/campus.geojson"))).unwrap()
    }

    const SOC: Fix = Fix {
        lat: 10.728_80,
        lon: 79.020_25,
        accuracy_m: 8.0,
    };
    const KC: Fix = Fix {
        lat: 10.727_22,
        lon: 79.019_96,
        accuracy_m: 8.0,
    };

    fn zone_name(idx: &ZoneIndex, t: &ZoneTracker) -> Option<String> {
        t.current()
            .and_then(|id| idx.get(id))
            .map(|z| z.name.clone())
    }

    #[test]
    fn first_fix_is_accepted_at_once() {
        let idx = index();
        let mut t = ZoneTracker::new(TrackerConfig::default());
        assert!(matches!(t.update(&idx, SOC), Update::Changed(Some(_))));
        assert_eq!(zone_name(&idx, &t).as_deref(), Some("SOC"));
    }

    #[test]
    fn a_single_jump_does_not_switch_zone() {
        let idx = index();
        let mut t = ZoneTracker::new(TrackerConfig::default());
        t.update(&idx, SOC);
        assert_eq!(t.update(&idx, KC), Update::Same);
        assert_eq!(t.update(&idx, SOC), Update::Same);
        assert_eq!(zone_name(&idx, &t).as_deref(), Some("SOC"));
    }

    #[test]
    fn repeated_fixes_switch_zone() {
        let idx = index();
        let mut t = ZoneTracker::new(TrackerConfig::default());
        t.update(&idx, SOC);
        t.update(&idx, KC);
        assert!(matches!(t.update(&idx, KC), Update::Changed(Some(_))));
        assert_eq!(
            zone_name(&idx, &t).as_deref(),
            Some("New Krishna Canteen (KC)")
        );
    }

    #[test]
    fn inaccurate_fixes_are_ignored() {
        let idx = index();
        let mut t = ZoneTracker::new(TrackerConfig::default());
        t.update(&idx, SOC);
        let bad = Fix {
            accuracy_m: 120.0,
            ..KC
        };
        assert_eq!(t.update(&idx, bad), Update::Rejected);
        assert_eq!(t.update(&idx, bad), Update::Rejected);
        assert_eq!(zone_name(&idx, &t).as_deref(), Some("SOC"));
    }
}
