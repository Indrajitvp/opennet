//! Countdown hero at the top of the schedule: a big "8 days" next to the
//! next exam's course, date and time, or every exam when one is today.

use dioxus::prelude::*;

use crate::features::exam_schedule::logic;
use crate::features::exam_schedule::model::{Exam, ExamHint};
use crate::features::exam_schedule::state::use_exam_schedule;

/// Big figure and its unit: `(Today, "")`, `(1, "day")`, `(8, "days")`.
pub fn countdown_parts(days_left: i32) -> (String, &'static str) {
    match days_left {
        d if d <= 0 => ("Today".to_string(), ""),
        1 => ("1".to_string(), "day"),
        d => (d.to_string(), "days"),
    }
}

/// "Mon 08 Dec · 10:00–13:00 FN" (parts that are missing are left out).
pub fn when_line(exam: &Exam) -> String {
    let mut parts = Vec::new();
    if let Some(d) = exam.date {
        parts.push(logic::date_label(d));
    }
    let range = logic::time_range_label(&exam.time);
    let session = logic::session_label(exam.time.session);
    let time = match (range.is_empty(), session.is_empty()) {
        (false, false) => format!("{range} {session}"),
        (false, true) => range,
        (true, false) => session.to_string(),
        (true, true) => String::new(),
    };
    if !time.is_empty() {
        parts.push(time);
    }
    parts.join(" \u{b7} ")
}

/// Hidden when nothing is upcoming.
#[component]
pub fn NextExamHero() -> Element {
    let (_, derived) = use_exam_schedule();
    let hint = (derived.hint)();
    let (days, eyebrow, exams) = match hint {
        ExamHint::None => return rsx! {},
        ExamHint::Today(exams) => {
            let n = exams.len();
            let eyebrow = if n == 1 {
                "Exam today".to_string()
            } else {
                format!("{n} exams today")
            };
            (0, eyebrow, exams)
        }
        ExamHint::Next { exam, days_left } => (days_left, "Next exam".to_string(), vec![exam]),
    };
    let (figure, unit) = countdown_parts(days);
    let today_class = if days <= 0 { " ex-hero--today" } else { "" };
    rsx! {
        div { class: "ex-hero{today_class}",
            div { class: "ex-hero__count",
                span { class: "ex-hero__figure", "{figure}" }
                if !unit.is_empty() {
                    span { class: "ex-hero__unit", "{unit}" }
                }
            }
            div { class: "ex-hero__body",
                span { class: "ex-hero__eyebrow", "{eyebrow}" }
                for exam in exams {
                    div { key: "{logic::row_key(&exam)}", class: "ex-hero__exam",
                        span { class: "ex-hero__title", "{exam.course_name}" }
                        span { class: "ex-hero__meta",
                            "{exam.key.course_code} \u{b7} {logic::kind_label(exam.key.kind)}"
                        }
                        span { class: "ex-hero__meta", "{when_line(&exam)}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::exam_schedule::model::{
        ClockTime, ExamKey, ExamKind, ExamTime, LocalDate, Session,
    };

    #[test]
    fn countdown_figures() {
        assert_eq!(countdown_parts(0), ("Today".to_string(), ""));
        assert_eq!(countdown_parts(1), ("1".to_string(), "day"));
        assert_eq!(countdown_parts(8), ("8".to_string(), "days"));
    }

    #[test]
    fn when_line_joins_date_and_time() {
        let exam = Exam {
            key: ExamKey {
                course_code: "MA101".into(),
                kind: ExamKind::EndSem,
            },
            course_name: "Calculus".into(),
            date: Some(LocalDate {
                year: 2026,
                month: 12,
                day: 8,
            }),
            weekday: None,
            time: ExamTime {
                start: Some(ClockTime(600)),
                end: Some(ClockTime(780)),
                session: Session::Forenoon,
                raw: String::new(),
            },
            venue: None,
            seat: None,
            portal_status: String::new(),
            set_by_you: false,
        };
        assert_eq!(when_line(&exam), "Tue 08 Dec \u{b7} 10:00\u{2013}13:00 FN");
    }
}
