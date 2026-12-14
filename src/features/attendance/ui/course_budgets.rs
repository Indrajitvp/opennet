//! Per-course semester bunk budgets, shown under the bunk planner card.

use dioxus::prelude::*;

use crate::features::attendance::bunk_planner::model::{CourseBunkPlan, CoursePlanGap};
use crate::features::attendance::logic::normalize_course_code;
use crate::features::attendance::model::CourseView;
use crate::features::timetable::logic::weekday_short;
use crate::ui::primitives::{Card, ListRow, Stack, Text, TextVariant};
use crate::ui::theme::{Space, Tone};

/// "4 missed out of 9": hours missed so far out of the hours this course
/// lets you miss over the semester at your target.
fn missed_line(plan: &CourseBunkPlan) -> String {
    format!("{} missed out of {}", plan.used, plan.max_bunkable)
}

/// Second line, right-hand value and its colour for one course.
pub fn budget_line(plan: &CourseBunkPlan) -> (String, String, Tone) {
    match &plan.gap {
        Some(CoursePlanGap::NoCalendar) => (
            "Needs the academic calendar".into(),
            "-".into(),
            Tone::Neutral,
        ),
        Some(CoursePlanGap::NotInTimetable) => {
            ("Not in your timetable".into(), "-".into(), Tone::Neutral)
        }
        Some(CoursePlanGap::NeedsLabDay { options }) => {
            let days: Vec<&str> = options.iter().map(|d| weekday_short(*d)).collect();
            (
                format!("Tap to pick your lab day ({})", days.join(" or ")),
                "-".into(),
                Tone::Neutral,
            )
        }
        None if plan.over_by > 0 => (
            missed_line(plan),
            format!("{} over", plan.over_by),
            Tone::Danger,
        ),
        None => (
            missed_line(plan),
            format!("{} left", plan.remaining),
            if plan.remaining <= 2 {
                Tone::Warning
            } else {
                Tone::Success
            },
        ),
    }
}

/// One row per course, in portal order; names come from `courses` (matched
/// by normalised code). Rows of labs waiting for a day pick are tappable and
/// hand their course code to `on_pick_lab`.
#[component]
pub fn CourseBudgets(
    plans: Vec<CourseBunkPlan>,
    courses: Vec<CourseView>,
    on_pick_lab: EventHandler<String>,
) -> Element {
    if plans.is_empty() {
        return rsx! {};
    }
    let name_of = |code: &str| {
        let key = normalize_course_code(code);
        courses
            .iter()
            .find(|c| normalize_course_code(&c.record.course_code) == key)
            .and_then(|c| c.record.course_title.clone())
            .unwrap_or_else(|| code.to_string())
    };
    rsx! {
        Stack { gap: Space::Sm,
            Text { variant: TextVariant::Label, "Per course this semester" }
            Card { padded: false,
                for plan in plans.iter() {
                    {
                        let name = name_of(&plan.course_code);
                        let initial = name.chars().next().unwrap_or('?').to_uppercase().to_string();
                        let (line, value, tone) = budget_line(plan);
                        let needs_day = matches!(plan.gap, Some(CoursePlanGap::NeedsLabDay { .. }));
                        let code = plan.course_code.clone();
                        rsx! {
                            ListRow {
                                key: "{plan.course_code}",
                                title: name,
                                subtitle: line,
                                initial,
                                value,
                                status_tone: tone,
                                onclick: needs_day.then(|| {
                                    EventHandler::new(move |_| on_pick_lab.call(code.clone()))
                                }),
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::attendance::model::Weekday;

    fn plan(periods: u32, max: u32, used: u32, gap: Option<CoursePlanGap>) -> CourseBunkPlan {
        CourseBunkPlan {
            course_code: "MAT201".into(),
            semester_periods: periods,
            max_bunkable: max,
            used,
            remaining: max.saturating_sub(used),
            over_by: used.saturating_sub(max),
            gap,
        }
    }

    #[test]
    fn budget_line_reads_naturally() {
        assert_eq!(
            budget_line(&plan(37, 9, 4, None)),
            ("4 missed out of 9".into(), "5 left".into(), Tone::Success)
        );
        assert_eq!(budget_line(&plan(37, 9, 7, None)).2, Tone::Warning);
        assert_eq!(
            budget_line(&plan(37, 9, 10, None)),
            ("10 missed out of 9".into(), "1 over".into(), Tone::Danger)
        );
        let lab = CoursePlanGap::NeedsLabDay {
            options: vec![Weekday::Thu, Weekday::Fri],
        };
        assert_eq!(
            budget_line(&plan(0, 0, 0, Some(lab))).0,
            "Tap to pick your lab day (Thu or Fri)"
        );
        assert_eq!(
            budget_line(&plan(0, 0, 2, Some(CoursePlanGap::NotInTimetable))).0,
            "Not in your timetable"
        );
    }
}
