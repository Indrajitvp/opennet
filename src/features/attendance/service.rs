//! IO for attendance: reads sastrakit portal data, fetches what sastrakit
//! does not expose yet, and persists small per-user settings on device.

use sastrakit::{Freshness, Resource, Sastrakit, SyncOptions};

use super::model::{AttendanceRecord, DayRecord, Target, ViewMode};

/// Error surfaced to the UI (maps to banner copy).
#[derive(Clone, Debug, PartialEq)]
pub enum AttendanceError {
    NoSession,       // portal session missing/expired -> show captcha/login
    Network(String), // transport failure; keep showing cached snapshot
    Parse(String),   // portal markup changed
    NotAvailable,    // portal says "details not found" (start of semester)
}

/// Cached hour-wise grid from sastrakit's local store (no network), one
/// `DayRecord` per date, newest first. sastrakit fills it from the portal's
/// "Hour Wise Attendance" page when `sync` runs.
pub fn read_days(kit: &Sastrakit) -> Result<Vec<DayRecord>, AttendanceError> {
    let rows = kit.attendance_logs().map_err(map_error)?;
    let mut days = super::logic::days_from_logs(&rows);
    // Course names, times and free/lunch slots come from the cached timetable.
    if let Some(week) = timetable_week(kit) {
        let courses = kit.attendance_summary().unwrap_or_default();
        super::logic::attach_courses(&mut days, &week, &courses);
    }
    Ok(days)
}

/// One resolved week of the cached timetable (Mon..Sat), or `None` while the
/// timetable hasn't been synced yet. Every week has the same weekday slots,
/// so the current one stands in for every past date.
pub(crate) fn timetable_week(
    kit: &Sastrakit,
) -> Option<Vec<crate::features::timetable::model::DaySchedule>> {
    use crate::features::timetable::logic::{build_week, teaching_week_start};
    use crate::features::timetable::service::{local_now, TimetableService};

    let service = TimetableService::new(kit.clone());
    let data = service.cached()?;
    let week = build_week(
        &service.bell(),
        &data,
        &service.load_edits(),
        &service.calendar_days(),
        teaching_week_start(local_now().date),
    );
    Some(week.days)
}

const TARGET_FILE: &str = "attendance-target";

/// Whole percent from the saved file; junk or out-of-range text is ignored.
fn parse_target(text: &str) -> Option<Target> {
    text.trim()
        .parse::<u8>()
        .ok()
        .filter(|n| (1..=100).contains(n))
        .map(Target)
}

/// Loads the user's target percentage (default 75).
pub fn load_target() -> Target {
    crate::ui::theme::prefs::data_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(TARGET_FILE)).ok())
        .and_then(|text| parse_target(&text))
        .unwrap_or(super::logic::DEFAULT_TARGET)
}

/// Saves the user's target percentage (clamped to 1..=100).
pub fn save_target(target: Target) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        log::warn!("attendance: no data dir; target not saved");
        return;
    };
    let value = target.0.clamp(1, 100);
    let result = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(TARGET_FILE), value.to_string()));
    if let Err(e) = result {
        log::warn!("attendance: could not save target: {e}");
    }
}

const VIEW_FILE: &str = "attendance-view";

/// "course" / "hour" in the saved file; anything else is the default.
fn parse_view_mode(text: &str) -> ViewMode {
    match text.trim() {
        "hour" => ViewMode::Hourwise,
        _ => ViewMode::Coursewise,
    }
}

/// Loads the last chosen list mode (course-wise by default).
pub fn load_view_mode() -> ViewMode {
    crate::ui::theme::prefs::data_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(VIEW_FILE)).ok())
        .map_or_else(ViewMode::default, |text| parse_view_mode(&text))
}

/// Saves the chosen list mode.
pub fn save_view_mode(mode: ViewMode) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        return;
    };
    let value = match mode {
        ViewMode::Coursewise => "course",
        ViewMode::Hourwise => "hour",
    };
    let result =
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(VIEW_FILE), value));
    if let Err(e) = result {
        log::warn!("attendance: could not save the list mode: {e}");
    }
}

/// How the last attempt to refresh course-wise attendance went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortalStatus {
    /// Unix seconds of the last successful sync, if any.
    pub last_success_at: Option<i64>,
    /// The latest attempt failed (cached data, if any, is kept).
    pub failed: bool,
}

/// Cached course-wise rows from sastrakit's local store (no network).
pub fn read_courses(kit: &Sastrakit) -> Result<Vec<AttendanceRecord>, AttendanceError> {
    kit.attendance_summary().map_err(map_error)
}

/// Sync state of the course-wise table.
pub fn portal_status(kit: &Sastrakit) -> PortalStatus {
    kit.sync_status()
        .ok()
        .and_then(|rows| {
            rows.into_iter()
                .find(|s| s.resource == Resource::AttendanceSummary)
        })
        .map(|s| PortalStatus {
            last_success_at: s.last_success_at,
            failed: s.freshness == Freshness::Failed,
        })
        .unwrap_or_default()
}

/// Asks sastrakit to refresh the course-wise table and the hour-wise grid.
/// `force` also refreshes data that is still fresh (Retry / pull-to-refresh).
/// Only a course-wise failure is reported: the hour-wise view keeps showing
/// its cached days if its own refresh fails.
pub async fn sync(kit: &Sastrakit, force: bool) -> Result<(), AttendanceError> {
    let options = SyncOptions {
        resources: Some(vec![Resource::AttendanceSummary, Resource::AttendanceLogs]),
        force,
    };
    let report = crate::core::sync_worker::sync(kit, options)
        .await
        .map_err(map_error)?;
    match report
        .failed
        .iter()
        .find(|(r, _)| *r == Resource::AttendanceSummary)
    {
        Some((_, kind)) => Err(AttendanceError::Network(format!("{kind:?}"))),
        None => Ok(()),
    }
}

fn map_error(e: sastrakit::Error) -> AttendanceError {
    match e {
        sastrakit::Error::NotLoggedIn => AttendanceError::NoSession,
        other => AttendanceError::Network(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_mode_file_parses() {
        assert_eq!(parse_view_mode("hour\n"), ViewMode::Hourwise);
        assert_eq!(parse_view_mode("course"), ViewMode::Coursewise);
        assert_eq!(parse_view_mode("junk"), ViewMode::Coursewise);
    }

    #[test]
    fn target_file_parses_whole_percent_and_rejects_junk() {
        assert_eq!(parse_target("80\n"), Some(Target(80)));
        assert_eq!(parse_target("100"), Some(Target(100)));
        assert_eq!(parse_target("0"), None);
        assert_eq!(parse_target("101"), None);
        assert_eq!(parse_target("abc"), None);
    }
}
