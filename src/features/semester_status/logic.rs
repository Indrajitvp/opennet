//! Pure rules: which semester is finished, when the next one starts, and the
//! notice text. No IO, no clock: `today` is passed in.

use std::collections::HashSet;

use crate::features::academic_calendar::logic::month::days_between;
use crate::features::academic_calendar::model::{LocalDate, Semester};
use crate::features::timetable::logic::short_date_label;

/// When the next semester's classes start, from the academic calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextTerm {
    /// Classes start on this date (today or later).
    StartsOn(LocalDate),
    /// Classes already started on this date.
    StartedOn(LocalDate),
}

/// Where the student is in the semester cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SemesterStatus {
    /// Highest semester whose teaching is over.
    pub finished: Option<u8>,
    /// Start of the semester after it (`None`: not in the calendar).
    pub next: Option<NextTerm>,
}

impl SemesterStatus {
    /// True when data tagged with `semester` belongs to a finished semester.
    pub fn is_finished(&self, semester: Option<u8>) -> bool {
        matches!((semester, self.finished), (Some(s), Some(f)) if s <= f)
    }
}

/// What a notice is about (picks the wording).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Courses,
    Attendance,
    Timetable,
}

/// Everything [`finished_semester`] looks at.
#[derive(Clone, Debug)]
pub struct Evidence<'a> {
    pub today: LocalDate,
    /// Latest registered semester and its course codes.
    pub courses: Option<(u8, Vec<String>)>,
    /// Dated end-semester theory and lab exams: (course code, date).
    pub end_sem_exams: Vec<(String, LocalDate)>,
    /// Semester of the latest attendance rows and the last date with a
    /// posted hour.
    pub attendance: Option<(u8, Option<LocalDate>)>,
    /// Academic calendar semesters, sorted by start.
    pub calendar: &'a [Semester],
    /// Finished semester remembered from an earlier check.
    pub remembered: Option<u8>,
}

/// Upper-cased, trimmed course code for comparisons.
pub fn norm(code: &str) -> String {
    code.trim().to_ascii_uppercase()
}

/// The highest finished semester (never lower than `remembered`).
///
/// 1. Exams: the day after the first dated end-sem exam of the latest
///    courses, those courses' semester is finished.
/// 2. Calendar, only when none of the latest courses has a dated end-sem
///    exam: the day after the last instructional day of the calendar
///    semester holding the last attendance date, the attendance semester is
///    finished.
pub fn finished_semester(ev: &Evidence) -> Option<u8> {
    let mut finished = ev.remembered;
    let mut raise = |s: u8| finished = Some(finished.map_or(s, |f| f.max(s)));

    let mut exam_matched = false;
    if let Some((semester, codes)) = &ev.courses {
        let codes: HashSet<String> = codes.iter().map(|c| norm(c)).collect();
        let first = ev
            .end_sem_exams
            .iter()
            .filter(|(code, _)| codes.contains(&norm(code)))
            .map(|(_, date)| *date)
            .min();
        if let Some(first) = first {
            exam_matched = true;
            if ev.today > first {
                raise(*semester);
            }
        }
    }

    if !exam_matched {
        if let Some((semester, Some(last_class))) = ev.attendance {
            let ended = ev
                .calendar
                .iter()
                .rev()
                .find(|s| s.instruction.start <= last_class)
                .map(|s| s.instruction.end);
            if ended.is_some_and(|end| ev.today > end && last_class <= end) {
                raise(semester);
            }
        }
    }
    finished
}

/// The next semester's start: the first calendar semester that starts after
/// `last_class` (the last attendance date) when known, otherwise the first
/// that hasn't ended by `today`.
pub fn next_term(
    calendar: &[Semester],
    today: LocalDate,
    last_class: Option<LocalDate>,
) -> Option<NextTerm> {
    let next = match last_class {
        Some(last) => calendar.iter().find(|s| s.instruction.start > last),
        None => calendar.iter().find(|s| s.instruction.end >= today),
    }?;
    let start = next.instruction.start;
    Some(if start >= today {
        NextTerm::StartsOn(start)
    } else {
        NextTerm::StartedOn(start)
    })
}

/// True when a timetable's course codes belong more to the finished semester
/// than to any newer registration.
pub fn timetable_is_old(
    timetable: &[String],
    finished_codes: &[String],
    newer_codes: &[String],
) -> bool {
    let set = |codes: &[String]| codes.iter().map(|c| norm(c)).collect::<HashSet<_>>();
    let (old, new) = (set(finished_codes), set(newer_codes));
    let tt = set(timetable);
    let hits = |s: &HashSet<String>| tt.iter().filter(|c| s.contains(*c)).count();
    let old_hits = hits(&old);
    old_hits > 0 && old_hits > hits(&new)
}

/// "Mon, 4 Jan (in 16 days)" / "today" / "tomorrow".
fn when(date: LocalDate, today: LocalDate) -> String {
    match days_between(today, date) {
        0 => "today".into(),
        1 => format!("tomorrow, {}", short_date_label(date)),
        n => format!("{} (in {n} days)", short_date_label(date)),
    }
}

/// Second sentence: when college starts, or a hint once it has.
fn start_line(next: Option<NextTerm>, today: LocalDate) -> String {
    match next {
        Some(NextTerm::StartsOn(date)) => format!("College starts {}.", on_or_bare(date, today)),
        Some(NextTerm::StartedOn(date)) => format!(
            "Classes started on {}. Pull down to check again.",
            short_date_label(date)
        ),
        None => "Pull down to check again later.".into(),
    }
}

/// "on Mon, 4 Jan (in 16 days)", "today", "tomorrow, Tue, 5 Jan".
fn on_or_bare(date: LocalDate, today: LocalDate) -> String {
    let w = when(date, today);
    if w == "today" || w.starts_with("tomorrow") {
        w
    } else {
        format!("on {w}")
    }
}

/// Notice for a screen whose data is still from `finished`.
pub fn notice(subject: Subject, finished: u8, next: Option<NextTerm>, today: LocalDate) -> String {
    let upcoming = finished.saturating_add(1);
    let first = match subject {
        Subject::Courses => format!(
            "Semester {finished} is over. Semester {upcoming} courses aren't on the portal yet."
        ),
        Subject::Attendance => format!(
            "Semester {finished} is over, so this attendance is final. Semester {upcoming} attendance isn't on the portal yet."
        ),
        Subject::Timetable => format!(
            "Timetable not updated for semester {upcoming} yet. This is the semester {finished} timetable."
        ),
    };
    format!("{first} {}", start_line(next, today))
}

/// Section heading for the courses list.
pub fn courses_heading(semester: Option<u8>, status: &SemesterStatus) -> String {
    match semester {
        Some(s) if status.is_finished(Some(s)) => format!("Semester {s} · completed"),
        Some(s) => format!("Semester {s}"),
        None => "This semester".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::academic_calendar::model::{SemesterBounds, Term};

    fn d(year: i32, month: u8, day: u8) -> LocalDate {
        LocalDate { year, month, day }
    }

    fn sem(start: LocalDate, end: LocalDate, term: Term) -> Semester {
        Semester {
            academic_year: "2026-27".into(),
            term,
            instruction: SemesterBounds { start, end },
        }
    }

    /// Odd sem 9 Jul–28 Oct 2026, even sem 4 Jan–23 Apr 2027.
    fn calendar() -> Vec<Semester> {
        vec![
            sem(d(2026, 7, 9), d(2026, 10, 28), Term::Odd),
            sem(d(2027, 1, 4), d(2027, 4, 23), Term::Even),
        ]
    }

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    fn evidence(today: LocalDate, cal: &[Semester]) -> Evidence<'_> {
        Evidence {
            today,
            courses: Some((5, codes(&["CSE301", "CSE302"]))),
            end_sem_exams: vec![
                ("cse302".into(), d(2026, 11, 20)),
                ("CSE301".into(), d(2026, 11, 17)),
            ],
            attendance: Some((5, Some(d(2026, 10, 28)))),
            calendar: cal,
            remembered: None,
        }
    }

    #[test]
    fn finished_the_day_after_the_first_end_sem_exam() {
        let cal = calendar();
        assert_eq!(finished_semester(&evidence(d(2026, 11, 16), &cal)), None);
        // Exam day itself: still running.
        assert_eq!(finished_semester(&evidence(d(2026, 11, 17), &cal)), None);
        assert_eq!(finished_semester(&evidence(d(2026, 11, 18), &cal)), Some(5));
    }

    #[test]
    fn upcoming_exams_hold_back_the_calendar_rule() {
        // Past the last class day but before the exams: not finished yet.
        let cal = calendar();
        assert_eq!(finished_semester(&evidence(d(2026, 11, 5), &cal)), None);
    }

    #[test]
    fn calendar_rule_without_exam_dates() {
        let cal = calendar();
        let mut ev = evidence(d(2026, 10, 28), &cal);
        ev.end_sem_exams.clear();
        assert_eq!(finished_semester(&ev), None);
        ev.today = d(2026, 10, 29);
        assert_eq!(finished_semester(&ev), Some(5));
    }

    #[test]
    fn new_registration_is_not_marked_finished() {
        // Semester 6 courses arrived; old exams no longer match them.
        let cal = calendar();
        let mut ev = evidence(d(2027, 1, 2), &cal);
        ev.courses = Some((6, codes(&["CSE351"])));
        ev.remembered = Some(5);
        assert_eq!(finished_semester(&ev), Some(5));
        let status = SemesterStatus {
            finished: Some(5),
            next: None,
        };
        assert!(!status.is_finished(Some(6)));
        assert!(status.is_finished(Some(5)));
    }

    #[test]
    fn remembered_semester_never_goes_down() {
        let cal = calendar();
        let mut ev = evidence(d(2026, 11, 10), &cal);
        ev.remembered = Some(5);
        ev.end_sem_exams.clear();
        ev.attendance = None;
        assert_eq!(finished_semester(&ev), Some(5));
    }

    #[test]
    fn next_term_from_last_class() {
        let cal = calendar();
        assert_eq!(
            next_term(&cal, d(2026, 12, 19), Some(d(2026, 10, 28))),
            Some(NextTerm::StartsOn(d(2027, 1, 4)))
        );
        assert_eq!(
            next_term(&cal, d(2027, 1, 6), Some(d(2026, 10, 28))),
            Some(NextTerm::StartedOn(d(2027, 1, 4)))
        );
        assert_eq!(
            next_term(&cal, d(2026, 12, 19), None),
            Some(NextTerm::StartsOn(d(2027, 1, 4)))
        );
        assert_eq!(next_term(&cal, d(2027, 5, 1), Some(d(2027, 4, 23))), None);
    }

    #[test]
    fn timetable_age() {
        let old = codes(&["CSE301", "CSE302"]);
        assert!(timetable_is_old(&codes(&["cse301", "CSE302"]), &old, &[]));
        assert!(!timetable_is_old(
            &codes(&["CSE351", "CSE352"]),
            &old,
            &codes(&["CSE351", "CSE352"])
        ));
        assert!(!timetable_is_old(&[], &old, &[]));
    }

    #[test]
    fn notice_text() {
        let today = d(2026, 12, 19);
        let next = Some(NextTerm::StartsOn(d(2027, 1, 4)));
        assert_eq!(
            notice(Subject::Timetable, 5, next, today),
            "Timetable not updated for semester 6 yet. This is the semester 5 timetable. \
             College starts on Mon, 4 Jan (in 16 days)."
        );
        assert_eq!(
            notice(Subject::Courses, 5, Some(NextTerm::StartsOn(today)), today),
            "Semester 5 is over. Semester 6 courses aren't on the portal yet. College starts today."
        );
        assert_eq!(
            notice(
                Subject::Attendance,
                5,
                Some(NextTerm::StartedOn(d(2027, 1, 4))),
                d(2027, 1, 6)
            ),
            "Semester 5 is over, so this attendance is final. Semester 6 attendance isn't on the \
             portal yet. Classes started on Mon, 4 Jan. Pull down to check again."
        );
        assert_eq!(
            notice(Subject::Courses, 5, None, today),
            "Semester 5 is over. Semester 6 courses aren't on the portal yet. Pull down to check \
             again later."
        );
    }

    #[test]
    fn headings() {
        let status = SemesterStatus {
            finished: Some(5),
            next: None,
        };
        assert_eq!(courses_heading(Some(5), &status), "Semester 5 · completed");
        assert_eq!(courses_heading(Some(6), &status), "Semester 6");
        assert_eq!(courses_heading(None, &status), "This semester");
    }
}
