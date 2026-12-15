//! Exam reminders, decided in the evening job (5:30-6 PM, see `prefs`): the
//! exams tomorrow, else the exams three days away. Covers the portal's dates
//! and the ones the student set for exams announced by circular
//! (`features::exam_schedule::custom`). Pure; `jobs` reads the store.

use super::notice::{Channel, Notice, EXAM_ID};
use crate::features::exam_schedule::logic::{days_between, session_label, time_range_label};
use crate::features::exam_schedule::model::{Exam, LocalDate};

/// Days ahead that get a reminder: the evening before, and a heads-up.
pub const AHEAD: [i32; 2] = [1, 3];

/// "10:00–13:00 · FN", "FN", or "time not announced".
fn when(exam: &Exam) -> String {
    let range = time_range_label(&exam.time);
    let session = session_label(exam.time.session);
    match (range.is_empty(), session.is_empty()) {
        (false, false) => format!("{range} \u{b7} {session}"),
        (false, true) => range,
        (true, false) => session.to_owned(),
        (true, true) => "time not announced".to_owned(),
    }
}

/// The reminder for `today`'s evening, if an exam is 1 (else 3) days away.
pub fn reminder(exams: &[Exam], today: LocalDate) -> Option<Notice> {
    AHEAD.iter().find_map(|&ahead| {
        let mut due: Vec<&Exam> = exams
            .iter()
            .filter(|e| e.date.is_some_and(|d| days_between(today, d) == ahead))
            .collect();
        if due.is_empty() {
            return None;
        }
        // Earliest first; exams without a time after those with one.
        due.sort_by_key(|e| (e.time.start.is_none(), e.time.start, e.time.session));
        let day = if ahead == 1 {
            "tomorrow".to_owned()
        } else {
            format!("in {ahead} days")
        };
        let (title, body) = match due.as_slice() {
            [one] => (
                format!("Exam {day}: {}", one.course_name),
                format!("{} \u{b7} {}", one.key.course_code, when(one)),
            ),
            many => (
                format!("{} exams {day}", many.len()),
                many.iter()
                    .map(|e| format!("{} ({})", e.course_name, when(e)))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
        };
        Some(Notice {
            id: EXAM_ID,
            channel: Channel::Exams,
            title,
            body,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::exam_schedule::model::{ClockTime, ExamKey, ExamKind, ExamTime, Session};

    fn d(day: u8) -> LocalDate {
        LocalDate {
            year: 2026,
            month: 12,
            day,
        }
    }

    fn exam(code: &str, day: Option<u8>, start: Option<u16>, session: Session) -> Exam {
        Exam {
            key: ExamKey {
                course_code: code.into(),
                kind: ExamKind::Lab,
            },
            course_name: format!("{code} Lab"),
            date: day.map(d),
            weekday: None,
            time: ExamTime {
                start: start.map(ClockTime),
                end: None,
                session,
                raw: String::new(),
            },
            venue: None,
            seat: None,
            portal_status: String::new(),
            set_by_you: true,
        }
    }

    #[test]
    fn tomorrow_first() {
        let exams = vec![
            exam("CSE303", Some(16), None, Session::Afternoon),
            exam("CSE325", Some(18), None, Session::Unknown),
        ];
        let n = reminder(&exams, d(15)).unwrap();
        assert_eq!(n.title, "Exam tomorrow: CSE303 Lab");
        assert_eq!(n.body, "CSE303 \u{b7} AN");
        assert_eq!(n.channel, Channel::Exams);
        assert_eq!(n.id, EXAM_ID);
    }

    #[test]
    fn three_days_ahead_when_nothing_tomorrow() {
        let exams = vec![
            exam("CSE325", Some(18), None, Session::Unknown),
            exam("CSE303", Some(18), Some(570), Session::Forenoon),
        ];
        let n = reminder(&exams, d(15)).unwrap();
        assert_eq!(n.title, "2 exams in 3 days");
        assert_eq!(
            n.body,
            "CSE303 Lab (09:30 \u{b7} FN), CSE325 Lab (time not announced)"
        );
    }

    #[test]
    fn quiet_otherwise() {
        let exams = vec![
            exam("A", Some(15), None, Session::Unknown), // today
            exam("B", Some(17), None, Session::Unknown), // 2 days
            exam("C", None, None, Session::Unknown),     // TBA
        ];
        assert_eq!(reminder(&exams, d(15)), None);
    }
}
