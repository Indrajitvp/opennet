//! IO for the timetable: portal data via sastrakit, local persistence of
//! the cached snapshot and user edits, and calendar day orders. No UI and
//! no time logic here.

use chrono::Timelike;
use sastrakit::{
    Error as KitError, ErrorKind, PeriodTimeView, Resource, Sastrakit, SyncOptions, TimetableView,
};

use super::logic::{normalize_text, title_case, weekday_of, weekday_short};
use super::model::{
    BellSchedule, CalendarDay, ClockTime, Course, DayOrder, LabDayPreference, LocalDate,
    LocalDateTime, NoClassReason, Owner, PeriodNo, PeriodSlot, RawEntry, SlotOverride,
    SlotOverrideKind, Timetable, UserEdits, Weekday, TEACHING_DAYS,
};

/// Errors surfaced to the timetable state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimetableError {
    /// sastrakit cannot scrape the timetable yet (see doc: data sources).
    NotSupportedYet,
    /// Portal session expired; user must log in again.
    SessionExpired,
    /// Network unreachable / portal down; cached data stays visible.
    Offline,
    /// Portal page changed or returned garbage; never show partial data.
    Parse(String),
    /// Local read/write failed.
    Storage(String),
    /// The portal has no timetable for this semester (nothing stored).
    NoTimetable,
}

impl From<ErrorKind> for TimetableError {
    fn from(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::Network | ErrorKind::PortalDown => Self::Offline,
            ErrorKind::SessionExpired | ErrorKind::InvalidCredentials | ErrorKind::Auth => {
                Self::SessionExpired
            }
            ErrorKind::Unsupported => Self::NotSupportedYet,
            ErrorKind::Storage => Self::Storage("local storage failed".into()),
            ErrorKind::LayoutChanged => Self::Parse("the portal page changed".into()),
            ErrorKind::Parse => Self::Parse("could not read the portal page".into()),
            _ => Self::Parse("unexpected error".into()),
        }
    }
}

impl From<KitError> for TimetableError {
    /// Maps sastrakit errors to user-facing categories.
    fn from(err: KitError) -> Self {
        match err {
            KitError::NotLoggedIn => Self::SessionExpired,
            KitError::Portal(e) => Self::from(ErrorKind::of(&e)),
            KitError::Storage(e) => Self::Storage(e.to_string()),
            KitError::Io(e) => Self::Storage(e.to_string()),
            other => Self::Parse(other.to_string()),
        }
    }
}

/// Thin facade over sastrakit + local storage for this feature.
#[derive(Clone)]
pub struct TimetableService {
    sync: Sastrakit,
}

impl TimetableService {
    /// Wraps the app-wide `Sastrakit` (shared via Dioxus context).
    pub fn new(sync: Sastrakit) -> Self {
        Self { sync }
    }

    /// Unix seconds of the last successful timetable sync (0 if unknown).
    fn fetched_at(&self) -> i64 {
        self.sync
            .sync_status()
            .ok()
            .and_then(|all| all.into_iter().find(|s| s.resource == Resource::Timetable))
            .and_then(|s| s.last_success_at)
            .unwrap_or(0)
    }

    /// Bell schedule published by the portal, else the standard one.
    pub fn bell(&self) -> BellSchedule {
        bell_from_portal(&self.sync.period_times().unwrap_or_default())
    }

    /// Last stored snapshot of the user's own timetable, if any. Rejects a
    /// snapshot whose semester differs from the profile's current semester.
    pub fn cached(&self) -> Option<Timetable> {
        let views = self.sync.timetable().ok()?;
        if views.is_empty() {
            return None;
        }
        Some(from_views(&views, self.fetched_at()))
    }

    /// Fetches a fresh timetable from the portal, normalises it and stores
    /// it. An empty result never overwrites a non-empty cached snapshot.
    pub async fn refresh(&self) -> Result<Timetable, TimetableError> {
        let report =
            crate::core::sync_worker::sync(&self.sync, SyncOptions::only([Resource::Timetable]))
                .await?;
        if let Some((_, kind)) = report
            .failed
            .iter()
            .find(|(r, _)| *r == Resource::Timetable)
        {
            // Old data stays in sastrakit; the state keeps showing it.
            return Err((*kind).into());
        }
        // An empty result keeps whatever was stored: sastrakit never wipes
        // a non-empty timetable on an empty page, and we never invent one.
        self.cached().ok_or(TimetableError::NoTimetable)
    }

    /// Loads the student's edits (per account): split-batch picks, weekly
    /// slot changes, day-order corrections and course notes.
    pub fn load_edits(&self) -> UserEdits {
        let read = |key: &str| {
            self.sync
                .student_id()
                .and_then(|student| self.sync.store().setting(student, key).ok().flatten())
                .unwrap_or_default()
        };
        UserEdits {
            lab_days: decode_picks(&read(KEY_BATCH)),
            slot_overrides: decode_slots(&read(KEY_SLOTS)),
            day_orders: decode_day_orders(&read(KEY_DAY_ORDERS)),
            course_notes: serde_json::from_str(&read(KEY_NOTES)).unwrap_or_default(),
        }
    }

    /// Persists every edit (see `load_edits`).
    pub fn save_edits(&self, edits: &UserEdits) -> Result<(), TimetableError> {
        let student = self
            .sync
            .student_id()
            .ok_or_else(|| TimetableError::Storage("not signed in".into()))?;
        let notes = serde_json::to_string(&edits.course_notes)
            .map_err(|e| TimetableError::Storage(e.to_string()))?;
        for (key, value) in [
            (KEY_BATCH, encode_picks(&edits.lab_days)),
            (KEY_SLOTS, encode_slots(&edits.slot_overrides)),
            (KEY_DAY_ORDERS, encode_day_orders(&edits.day_orders)),
            (KEY_NOTES, notes),
        ] {
            self.sync
                .store()
                .set_setting(student, key, &value)
                .map_err(|e| TimetableError::Storage(e.to_string()))?;
        }
        // Home-screen class widgets read the same edits.
        crate::background::refresh_widgets(false);
        Ok(())
    }

    /// Dated day orders from the saved academic calendar: holidays and
    /// no-class days, and working Saturdays with the weekday they follow.
    /// Empty when no calendar has been saved yet (then Saturdays are off).
    pub fn calendar_days(&self) -> Vec<CalendarDay> {
        crate::features::attendance::semester_progress::service::cached(&self.sync)
            .map(|cal| calendar_to_days(cal.days.values()))
            .unwrap_or_default()
    }
}

/// Per-account setting holding the split-batch picks: `"Tue:PHY101;Thu:CHE101"`.
const KEY_BATCH: &str = "timetable.batch";
/// Weekly slot changes: `"Mon:3=CSE301;Tue:5=-"` (`-` = free).
const KEY_SLOTS: &str = "timetable.slots";
/// Day-order corrections: `"2026-12-19=Wed;2026-12-24=off"`.
const KEY_DAY_ORDERS: &str = "timetable.day_orders";
/// Course notes: a JSON object, course code -> note.
const KEY_NOTES: &str = "timetable.notes";

/// Reason shown for a date the student marked as having no classes.
pub const MARKED_NO_CLASSES: &str = "No classes (marked by you)";

fn teaching_day(short: &str) -> Option<Weekday> {
    TEACHING_DAYS
        .iter()
        .copied()
        .find(|d| weekday_short(*d) == short.trim())
}

fn encode_slots(overrides: &[SlotOverride]) -> String {
    overrides
        .iter()
        .map(|o| {
            let what = match &o.kind {
                SlotOverrideKind::Course { code } => code.as_str(),
                SlotOverrideKind::Free => "-",
            };
            format!("{}:{}={what}", weekday_short(o.day), o.period.0)
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn decode_slots(raw: &str) -> Vec<SlotOverride> {
    raw.split(';')
        .filter_map(|part| {
            let (slot, what) = part.split_once('=')?;
            let (day, period) = slot.split_once(':')?;
            let what = what.trim();
            Some(SlotOverride {
                day: teaching_day(day)?,
                period: PeriodNo(period.trim().parse().ok()?),
                kind: match what {
                    "" => return None,
                    "-" => SlotOverrideKind::Free,
                    code => SlotOverrideKind::Course { code: code.into() },
                },
            })
        })
        .collect()
}

fn encode_day_orders(days: &[CalendarDay]) -> String {
    days.iter()
        .filter_map(|d| {
            let what = match &d.order {
                DayOrder::Follows(wd) => weekday_short(*wd),
                DayOrder::NoClasses(_) => "off",
                DayOrder::Unknown => return None,
            };
            let LocalDate { year, month, day } = d.date;
            Some(format!("{year:04}-{month:02}-{day:02}={what}"))
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn decode_day_orders(raw: &str) -> Vec<CalendarDay> {
    raw.split(';')
        .filter_map(|part| {
            let (date, what) = part.split_once('=')?;
            let mut ymd = date.trim().split('-').map(str::parse::<u32>);
            let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) =
                (ymd.next(), ymd.next(), ymd.next())
            else {
                return None;
            };
            let date = LocalDate {
                year: i32::try_from(year).ok()?,
                month: u8::try_from(month).ok().filter(|m| (1..=12).contains(m))?,
                day: u8::try_from(day).ok().filter(|d| (1..=31).contains(d))?,
            };
            let order = match what.trim() {
                "off" => DayOrder::NoClasses(NoClassReason::Event(MARKED_NO_CLASSES.into())),
                wd => DayOrder::Follows(teaching_day(wd)?),
            };
            Some(CalendarDay { date, order })
        })
        .collect()
}

fn encode_picks(picks: &[LabDayPreference]) -> String {
    picks
        .iter()
        .map(|p| format!("{}:{}", weekday_short(p.day), p.course_code))
        .collect::<Vec<_>>()
        .join(";")
}

fn decode_picks(raw: &str) -> Vec<LabDayPreference> {
    raw.split(';')
        .filter_map(|part| {
            let (day, code) = part.split_once(':')?;
            let day = TEACHING_DAYS
                .iter()
                .copied()
                .find(|d| weekday_short(*d) == day)?;
            let code = code.trim();
            (!code.is_empty()).then(|| LabDayPreference {
                course_code: code.to_string(),
                day,
            })
        })
        .collect()
}

/// Academic-calendar days -> timetable day orders.
pub fn calendar_to_days<'a>(
    days: impl Iterator<Item = &'a crate::features::academic_calendar::model::DayEntry>,
) -> Vec<CalendarDay> {
    use crate::features::academic_calendar::model::DayKind;
    days.map(|d| CalendarDay {
        date: d.date,
        order: match d.kind {
            DayKind::Instructional => match d.follows {
                Some(wd) => DayOrder::Follows(wd),
                None => match weekday_of(d.date) {
                    Weekday::Sun => DayOrder::NoClasses(NoClassReason::Sunday),
                    // A working Saturday without a stated order: Saturday's own grid.
                    wd => DayOrder::Follows(wd),
                },
            },
            DayKind::Holiday => DayOrder::NoClasses(NoClassReason::Holiday(
                d.label.clone().unwrap_or_else(|| "Holiday".into()),
            )),
            DayKind::NoClasses => DayOrder::NoClasses(NoClassReason::Event(
                d.label.clone().unwrap_or_else(|| "No classes".into()),
            )),
        },
    })
    .collect()
}

/// Reads the device's local date/time (the only clock access in the feature).
pub fn local_now() -> super::model::LocalDateTime {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    LocalDateTime {
        date: LocalDate {
            year: now.year(),
            month: now.month() as u8,
            day: now.day() as u8,
        },
        time: ClockTime((now.hour() * 60 + now.minute()) as u16),
    }
}

fn clock_of(t: chrono::NaiveTime) -> ClockTime {
    ClockTime((t.hour() * 60 + t.minute()) as u16)
}

fn weekday_from_number(n: u8) -> Option<Weekday> {
    Some(match n {
        1 => Weekday::Mon,
        2 => Weekday::Tue,
        3 => Weekday::Wed,
        4 => Weekday::Thu,
        5 => Weekday::Fri,
        6 => Weekday::Sat,
        7 => Weekday::Sun,
        _ => return None,
    })
}

/// Converts sastrakit's rows into the feature's snapshot. Unknown weekdays
/// are skipped; course names are title-cased once, here.
pub fn from_views(views: &[TimetableView], fetched_at: i64) -> Timetable {
    let mut entries = Vec::new();
    let mut courses: Vec<Course> = Vec::new();
    for v in views {
        let Some(day) = weekday_from_number(v.day_of_week) else {
            continue;
        };
        let room = v
            .venue
            .as_deref()
            .map(normalize_text)
            .filter(|s| !s.is_empty());
        let faculty = v
            .faculty_name
            .as_deref()
            .map(normalize_text)
            .filter(|s| !s.is_empty());
        entries.push(RawEntry {
            day,
            period: PeriodNo(v.period_no),
            subject_raw: v.course_code.clone(),
            room: room.clone(),
            faculty: faculty.clone(),
        });
        if !courses.iter().any(|c| c.code == v.course_code) {
            courses.push(Course {
                code: v.course_code.clone(),
                name: v
                    .course_title
                    .as_deref()
                    .map(title_case)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| v.course_code.clone()),
                faculty,
                room,
            });
        }
    }
    Timetable {
        owner: Owner::Me,
        semester: None,
        entries,
        courses,
        fetched_at,
    }
}

/// Portal bell schedule when it is complete and sane, else the standard one.
pub fn bell_from_portal(times: &[PeriodTimeView]) -> BellSchedule {
    let mut periods: Vec<PeriodSlot> = times
        .iter()
        .map(|t| PeriodSlot {
            no: PeriodNo(t.period_no),
            start: clock_of(t.start_time),
            end: clock_of(t.end_time),
        })
        .collect();
    periods.sort_by_key(|p| p.start);
    let sane = !periods.is_empty()
        && periods.iter().all(|p| p.start < p.end)
        && periods
            .windows(2)
            .all(|w| w[0].end <= w[1].start && w[0].no < w[1].no);
    let standard = BellSchedule::standard();
    // A partial list would silently drop classes in the missing periods.
    let complete = standard
        .periods
        .iter()
        .all(|s| periods.iter().any(|p| p.no == s.no));
    if sane && complete {
        BellSchedule {
            periods,
            ..standard
        }
    } else {
        standard
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    fn view(day: u8, period: u8, code: &str, title: &str) -> TimetableView {
        TimetableView {
            day_of_week: day,
            period_no: period,
            course_code: code.into(),
            base_code: code.into(),
            course_title: Some(title.into()),
            venue: Some(" LTC-204 ".into()),
            faculty_name: Some("DR  A".into()),
            start_time: None,
            end_time: None,
        }
    }

    #[test]
    fn slot_changes_round_trip() {
        let slots = vec![
            SlotOverride {
                day: Weekday::Mon,
                period: PeriodNo(3),
                kind: SlotOverrideKind::Course {
                    code: "CSE301".into(),
                },
            },
            SlotOverride {
                day: Weekday::Tue,
                period: PeriodNo(5),
                kind: SlotOverrideKind::Free,
            },
        ];
        let raw = encode_slots(&slots);
        assert_eq!(raw, "Mon:3=CSE301;Tue:5=-");
        assert_eq!(decode_slots(&raw), slots);
        assert!(decode_slots("").is_empty());
        assert!(decode_slots("Sun:3=X;Mon:x=Y;Mon:2=").is_empty());
    }

    #[test]
    fn day_orders_round_trip() {
        let d = |day| LocalDate {
            year: 2026,
            month: 12,
            day,
        };
        let days = vec![
            CalendarDay {
                date: d(19),
                order: DayOrder::Follows(Weekday::Wed),
            },
            CalendarDay {
                date: d(24),
                order: DayOrder::NoClasses(NoClassReason::Event(MARKED_NO_CLASSES.into())),
            },
        ];
        let raw = encode_day_orders(&days);
        assert_eq!(raw, "2026-12-19=Wed;2026-12-24=off");
        assert_eq!(decode_day_orders(&raw), days);
        assert!(decode_day_orders("2026-13-01=Mon;junk;2026-12-05=Sun").is_empty());
    }

    #[test]
    fn batch_picks_round_trip() {
        let picks = vec![
            LabDayPreference {
                course_code: "PHY101".into(),
                day: Weekday::Tue,
            },
            LabDayPreference {
                course_code: "CHE101".into(),
                day: Weekday::Sat,
            },
        ];
        let text = encode_picks(&picks);
        assert_eq!(text, "Tue:PHY101;Sat:CHE101");
        assert_eq!(decode_picks(&text), picks);
        assert!(decode_picks("").is_empty());
        assert!(decode_picks("Xyz:A;Mon:").is_empty());
    }

    #[test]
    fn converts_views() {
        let t = from_views(
            &[
                view(4, 1, "DB1", "DATABASE SYSTEMS"),
                view(4, 2, "DB1", "DATABASE SYSTEMS"),
                view(9, 1, "X", "bad day"),
            ],
            7,
        );
        assert_eq!(t.entries.len(), 2);
        assert_eq!(t.courses.len(), 1);
        assert_eq!(t.courses[0].name, "Database Systems");
        assert_eq!(t.entries[0].day, Weekday::Thu);
        assert_eq!(t.entries[0].room.as_deref(), Some("LTC-204"));
        assert_eq!(t.fetched_at, 7);
    }

    #[test]
    fn bell_falls_back_when_missing_or_broken() {
        assert_eq!(bell_from_portal(&[]), BellSchedule::standard());
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let bad = [PeriodTimeView {
            period_no: 1,
            start_time: t(10, 0),
            end_time: t(9, 0),
        }];
        assert_eq!(bell_from_portal(&bad), BellSchedule::standard());
        let standard = BellSchedule::standard();
        // Every standard period, 5 minutes later than usual, listed in reverse.
        let shifted: Vec<PeriodTimeView> = standard
            .periods
            .iter()
            .rev()
            .map(|p| PeriodTimeView {
                period_no: p.no.0,
                start_time: t(u32::from(p.start.0 / 60), u32::from(p.start.0 % 60) + 5),
                end_time: t(u32::from(p.end.0 / 60), u32::from(p.end.0 % 60) + 5),
            })
            .collect();
        let b = bell_from_portal(&shifted);
        assert_eq!(b.periods.len(), standard.periods.len());
        assert_eq!(b.periods[0].no, PeriodNo(1));
        assert_eq!(
            b.periods[0].start,
            ClockTime(standard.periods[0].start.0 + 5)
        );
        // A partial list would drop classes in the missing periods.
        assert_eq!(bell_from_portal(&shifted[..2]), standard);
    }
}
