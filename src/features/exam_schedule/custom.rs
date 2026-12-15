//! Exam dates the student sets. Only theory exams reach the portal's schedule:
//! lab, practical and other exams are announced by circular, so the student
//! types the date (and session) in. Stored per student in
//! `exam-dates-<student id>.json` in the app data folder, device only.
//!
//! The portal's own date always wins; a set date only fills a TBA row. A date
//! from a past semester is ignored ([`STALE_AFTER_DAYS`]), so an arrear exam
//! with the same course code starts out TBA again.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sastrakit::Sastrakit;
use serde::{Deserialize, Serialize};

use super::logic::{days_between, parse_date, weekday_of};
use super::model::{Exam, ExamKey, ExamKind, LocalDate, Session};

/// A set date older than this many days belongs to an earlier semester.
pub const STALE_AFTER_DAYS: i32 = 120;

/// Half-day session from the circular.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetSession {
    Forenoon,
    Afternoon,
}

/// One date the student set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetDate {
    /// `YYYY-MM-DD` (the date input's own format).
    pub date: String,
    #[serde(default)]
    pub session: Option<SetSession>,
}

impl SetDate {
    pub fn local_date(&self) -> Option<LocalDate> {
        parse_date(&self.date)
    }
}

/// Every set date, by [`key`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDates(pub BTreeMap<String, SetDate>);

/// Storage key: `CSE303:lab`.
pub fn key(exam: &ExamKey) -> String {
    let kind = match exam.kind {
        ExamKind::Cia => "cia",
        ExamKind::EndSem => "endsem",
        ExamKind::Lab => "lab",
        ExamKind::Other => "other",
    };
    format!("{}:{kind}", exam.course_code.trim().to_ascii_uppercase())
}

/// `YYYY-MM-DD` for a date input.
pub fn iso(date: LocalDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

/// The set date that applies to `exam` today, if any.
pub fn lookup<'a>(set: &'a CustomDates, exam: &ExamKey, today: LocalDate) -> Option<&'a SetDate> {
    set.0
        .get(&key(exam))
        .filter(|s| s.local_date().is_some_and(|d| !stale(d, today)))
}

fn stale(date: LocalDate, today: LocalDate) -> bool {
    days_between(date, today) > STALE_AFTER_DAYS
}

/// Fills TBA exams with the dates the student set. Exams the portal dated
/// keep the portal's date.
pub fn apply(exams: &mut [Exam], set: &CustomDates, today: LocalDate) {
    for exam in exams.iter_mut().filter(|e| e.date.is_none()) {
        let Some(s) = lookup(set, &exam.key, today) else {
            continue;
        };
        let Some(date) = s.local_date() else {
            continue;
        };
        exam.date = Some(date);
        exam.weekday = Some(weekday_of(date));
        if let Some(session) = s.session {
            exam.time.session = match session {
                SetSession::Forenoon => Session::Forenoon,
                SetSession::Afternoon => Session::Afternoon,
            };
        }
        exam.set_by_you = true;
    }
}

/// Checks a date typed in the sheet. `Err` is the message to show.
pub fn validate(raw: &str, today: LocalDate) -> Result<LocalDate, &'static str> {
    let date = parse_date(raw).ok_or("Pick the exam date.")?;
    let ahead = days_between(today, date);
    if ahead < -STALE_AFTER_DAYS {
        Err("That date is from an earlier semester.")
    } else if ahead > 366 {
        Err("That date is more than a year away.")
    } else {
        Ok(date)
    }
}

/// Copy with `key` set (or cleared with `None`) and stale entries dropped.
pub fn with(
    set: &CustomDates,
    key: String,
    value: Option<SetDate>,
    today: LocalDate,
) -> CustomDates {
    let mut next = set.clone();
    next.0
        .retain(|_, s| s.local_date().is_some_and(|d| !stale(d, today)));
    match value {
        Some(v) => {
            next.0.insert(key, v);
        }
        None => {
            next.0.remove(&key);
        }
    }
    next
}

// ── storage ───────────────────────────────────────────────────────────────

fn path(kit: &Sastrakit) -> Option<PathBuf> {
    let student = kit.student_id()?;
    Some(crate::ui::theme::prefs::data_dir()?.join(format!("exam-dates-{}.json", student.0)))
}

/// The signed-in student's set dates; empty when none or unreadable.
pub fn load(kit: &Sastrakit) -> CustomDates {
    path(kit)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Saves atomically (temp file + rename).
pub fn save(kit: &Sastrakit, set: &CustomDates) -> Result<(), String> {
    let path = path(kit).ok_or("Sign in to save exam dates.")?;
    let json = serde_json::to_vec(set).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not save the date: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| format!("Could not save the date: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::exam_schedule::model::ExamTime;

    fn d(year: i32, month: u8, day: u8) -> LocalDate {
        LocalDate { year, month, day }
    }

    fn tba(code: &str, kind: ExamKind) -> Exam {
        Exam {
            key: ExamKey {
                course_code: code.into(),
                kind,
            },
            course_name: code.into(),
            date: None,
            weekday: None,
            time: ExamTime {
                start: None,
                end: None,
                session: Session::Unknown,
                raw: String::new(),
            },
            venue: None,
            seat: None,
            portal_status: String::new(),
            set_by_you: false,
        }
    }

    fn set_one(k: &str, date: &str, session: Option<SetSession>) -> CustomDates {
        let mut set = CustomDates::default();
        set.0.insert(
            k.into(),
            SetDate {
                date: date.into(),
                session,
            },
        );
        set
    }

    #[test]
    fn fills_tba_rows_only() {
        let set = set_one("CSE303:lab", "2026-12-18", Some(SetSession::Afternoon));
        let mut exams = vec![
            tba("cse303", ExamKind::Lab),
            tba("CSE303", ExamKind::EndSem),
        ];
        let mut dated = tba("CSE303", ExamKind::Lab);
        dated.date = Some(d(2026, 12, 20));
        exams.push(dated);
        apply(&mut exams, &set, d(2026, 12, 15));
        assert_eq!(exams[0].date, Some(d(2026, 12, 18)));
        assert_eq!(exams[0].time.session, Session::Afternoon);
        assert!(exams[0].set_by_you);
        // Other kind of the same course: untouched.
        assert_eq!(exams[1].date, None);
        // The portal's date wins.
        assert_eq!(exams[2].date, Some(d(2026, 12, 20)));
        assert!(!exams[2].set_by_you);
    }

    #[test]
    fn last_semesters_dates_are_ignored_and_pruned() {
        let set = set_one("CSE303:lab", "2026-05-02", None);
        let mut exams = vec![tba("CSE303", ExamKind::Lab)];
        apply(&mut exams, &set, d(2026, 12, 15));
        assert_eq!(exams[0].date, None);
        let next = with(&set, "MAT101:lab".into(), None, d(2026, 12, 15));
        assert!(next.0.is_empty());
    }

    #[test]
    fn validates_typed_dates() {
        let today = d(2026, 12, 15);
        assert_eq!(validate("2026-12-20", today), Ok(d(2026, 12, 20)));
        assert!(validate("", today).is_err());
        assert!(validate("2026-02-30", today).is_err());
        assert!(validate("2028-01-01", today).is_err());
        assert!(validate("2026-01-01", today).is_err());
        // A few days back is fine (fixing a date after the exam).
        assert!(validate("2026-12-10", today).is_ok());
    }
}
