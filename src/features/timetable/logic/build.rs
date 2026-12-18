//! Schedule pipeline: slot overrides -> split-batch pick -> resolve each
//! day -> week. Plus lab setup detection.

use crate::features::timetable::model::{
    BellSchedule, CalendarDay, ClassInfo, Course, DayOrder, DaySchedule, LabChoice,
    LabDayPreference, LocalDate, PeriodNo, RawEntry, ResolvedSlot, SlotKind, SlotOverride,
    SlotOverrideKind, SlotSource, Timetable, UserEdits, WeekSchedule, Weekday, TEACHING_DAYS,
};

use super::dates::{add_days, day_order_for, weekday_of};
use super::resolve::{course_color_index, is_lab_course, is_placeholder_subject, normalize_text};

fn bell_has(bell: &BellSchedule, p: PeriodNo) -> bool {
    bell.periods.iter().any(|s| s.no == p)
}

/// Applies the student's weekly slot overrides (they always win): the
/// slot's portal entries are replaced by the chosen course, or removed for
/// "Free".
pub fn apply_slot_overrides(
    mut entries: Vec<RawEntry>,
    overrides: &[SlotOverride],
) -> Vec<RawEntry> {
    for o in overrides {
        entries.retain(|e| !(e.day == o.day && e.period == o.period));
        if let SlotOverrideKind::Course { code } = &o.kind {
            entries.push(RawEntry {
                day: o.day,
                period: o.period,
                subject_raw: code.clone(),
                room: None,
                faculty: None,
            });
        }
    }
    entries
}

/// Lunch period for a day given which periods hold classes *after* all
/// resolution: the first free lunch candidate, or `None` if all are taken.
pub fn lunch_period(bell: &BellSchedule, occupied: &[PeriodNo]) -> Option<PeriodNo> {
    bell.lunch_candidates
        .iter()
        .copied()
        .find(|c| !occupied.contains(c))
}

/// Resolves one weekday's slots: applies the student's slot overrides, picks
/// one entry per slot (preferring resolvable courses, then the preferred
/// lab), merges per-slot room/faculty over course defaults, marks lunch/free,
/// attaches notes and colours, then trims to first..=last occupied slot.
pub fn resolve_day(
    bell: &BellSchedule,
    order_day: Weekday,
    entries: &[RawEntry],
    courses: &[Course],
    edits: &UserEdits,
) -> Vec<ResolvedSlot> {
    let overridden = apply_slot_overrides(entries.to_vec(), &edits.slot_overrides);
    let entries = overridden.as_slice();
    let is_override = |p: PeriodNo| {
        edits
            .slot_overrides
            .iter()
            .any(|o| o.day == order_day && o.period == p)
    };
    let resolve = |raw: &str| -> Option<Course> {
        if is_placeholder_subject(raw) {
            return None;
        }
        let code = normalize_text(raw);
        Some(
            courses
                .iter()
                .find(|c| c.code == code)
                .cloned()
                .unwrap_or(Course {
                    code: code.clone(),
                    name: code,
                    ..Course::default()
                }),
        )
    };
    // One class per period. A cell listing several courses (split-batch
    // labs) shows the one the student's batch attends (`batch::choose_code`).
    let mut classes: Vec<(PeriodNo, ClassInfo)> = Vec::new();
    for p in &bell.periods {
        let codes = super::batch::cell_codes(entries, order_day, p.no);
        let wanted = super::batch::choose_code(&codes, order_day, p.no, entries, &edits.lab_days);
        let Some((entry, course)) = entries
            .iter()
            .filter(|e| e.day == order_day && e.period == p.no)
            .filter(|e| wanted.as_deref() == Some(normalize_text(&e.subject_raw).as_str()))
            .find_map(|e| resolve(&e.subject_raw).map(|c| (e, c)))
        else {
            continue;
        };
        let is_lab = is_lab_course(&course);
        classes.push((
            p.no,
            ClassInfo {
                room: entry.room.clone().or_else(|| course.room.clone()),
                faculty: entry.faculty.clone().or_else(|| course.faculty.clone()),
                is_lab,
                note: edits.course_notes.get(&course.code).cloned(),
                color_index: course_color_index(&course.code),
                source: if is_override(p.no) {
                    SlotSource::UserOverride
                } else {
                    SlotSource::Portal
                },
                course,
            },
        ));
    }
    let (Some(first), Some(last)) = (classes.first().map(|c| c.0), classes.last().map(|c| c.0))
    else {
        return Vec::new();
    };
    let occupied: Vec<PeriodNo> = classes.iter().map(|c| c.0).collect();
    let lunch = lunch_period(bell, &occupied);
    bell.periods
        .iter()
        .filter(|p| first <= p.no && p.no <= last)
        .map(|p| {
            let kind = match classes.iter().find(|c| c.0 == p.no) {
                Some((_, info)) => SlotKind::Class(info.clone()),
                None if lunch == Some(p.no) => SlotKind::Lunch,
                None => SlotKind::Free,
            };
            ResolvedSlot { period: *p, kind }
        })
        .collect()
}

/// Builds the week shown for the week starting `week_start`: runs the
/// pipeline (infer -> lab prefs -> overrides), then per tab resolves its
/// day order and renders that weekday's slots (empty for no-class/unknown).
pub fn build_week(
    bell: &BellSchedule,
    timetable: &Timetable,
    edits: &UserEdits,
    calendar: &[CalendarDay],
    week_start: LocalDate,
) -> WeekSchedule {
    // Split-batch labs and slot overrides are applied per day in `resolve_day`.
    let days = TEACHING_DAYS
        .iter()
        .enumerate()
        .map(|(i, &weekday)| {
            let date = add_days(week_start, i as i32);
            let order = day_order_for(date, &edits.day_orders, calendar);
            let slots = match order {
                DayOrder::Follows(wd) => {
                    resolve_day(bell, wd, &timetable.entries, &timetable.courses, edits)
                }
                _ => Vec::new(),
            };
            DaySchedule {
                weekday,
                date,
                order,
                slots,
            }
        })
        .collect();
    WeekSchedule {
        owner: timetable.owner.clone(),
        days,
    }
}

/// Labs that need a day choice: scheduled lab courses with more than one
/// possible day and no valid preference (missing, or a day it never runs).
pub fn labs_needing_choice(
    bell: &BellSchedule,
    timetable: &Timetable,
    prefs: &[LabDayPreference],
) -> Vec<LabChoice> {
    let mut out = Vec::new();
    for course in &timetable.courses {
        if !is_lab_course(course) {
            continue;
        }
        let mut days: Vec<Weekday> = timetable
            .entries
            .iter()
            .filter(|e| e.subject_raw == course.code && bell_has(bell, e.period))
            .map(|e| e.day)
            .collect();
        days.sort();
        days.dedup();
        if days.len() < 2 {
            continue;
        }
        let current = prefs
            .iter()
            .find(|p| p.course_code == course.code && days.contains(&p.day))
            .map(|p| p.day);
        if current.is_none() {
            out.push(LabChoice {
                course: course.clone(),
                allowed_days: days,
                current,
            });
        }
    }
    out
}

/// The resolved schedule of `today` (a Sunday gets an empty no-class day).
pub fn today_schedule(
    bell: &BellSchedule,
    timetable: &Timetable,
    edits: &UserEdits,
    calendar: &[CalendarDay],
    today: LocalDate,
) -> DaySchedule {
    let back = match weekday_of(today) {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    };
    let week = build_week(bell, timetable, edits, calendar, add_days(today, -back));
    week.days
        .into_iter()
        .find(|d| d.date == today)
        .unwrap_or_else(|| DaySchedule {
            weekday: Weekday::Sun,
            date: today,
            order: day_order_for(today, &edits.day_orders, calendar),
            slots: Vec::new(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(day: Weekday, p: u8, code: &str) -> RawEntry {
        RawEntry {
            day,
            period: PeriodNo(p),
            subject_raw: code.into(),
            room: Some("R1".into()),
            faculty: None,
        }
    }

    fn course(code: &str, name: &str) -> Course {
        Course {
            code: code.into(),
            name: name.into(),
            faculty: Some("Dr F".into()),
            room: None,
        }
    }

    fn tt() -> Timetable {
        Timetable {
            owner: crate::features::timetable::model::Owner::Me,
            semester: None,
            entries: vec![
                entry(Weekday::Thu, 1, "DB1"),
                entry(Weekday::Thu, 2, "-"),
                entry(Weekday::Thu, 3, "NW1"),
                entry(Weekday::Thu, 4, "NW1"),
                entry(Weekday::Thu, 6, "OS1"),
                entry(Weekday::Tue, 1, "NW1"),
                entry(Weekday::Tue, 2, "NW1"),
            ],
            courses: vec![
                course("DB1", "Database Systems"),
                course("NW1", "Networks Lab"),
                course("OS1", "Operating Systems"),
            ],
            fetched_at: 0,
        }
    }

    #[test]
    fn slot_overrides_replace_and_free_slots() {
        let t = tt();
        let edits = UserEdits {
            slot_overrides: vec![
                SlotOverride {
                    day: Weekday::Thu,
                    period: PeriodNo(2),
                    kind: SlotOverrideKind::Course { code: "OS1".into() },
                },
                SlotOverride {
                    day: Weekday::Thu,
                    period: PeriodNo(6),
                    kind: SlotOverrideKind::Free,
                },
            ],
            ..UserEdits::default()
        };
        let slots = resolve_day(
            &BellSchedule::standard(),
            Weekday::Thu,
            &t.entries,
            &t.courses,
            &edits,
        );
        let class_at = |p: u8| {
            slots
                .iter()
                .find(|s| s.period.no == PeriodNo(p))
                .and_then(|s| match &s.kind {
                    SlotKind::Class(c) => Some((c.course.code.clone(), c.source.clone())),
                    _ => None,
                })
        };
        assert_eq!(class_at(2), Some(("OS1".into(), SlotSource::UserOverride)));
        assert_eq!(class_at(1), Some(("DB1".into(), SlotSource::Portal)));
        // P6 is free now, so the day ends with the lab at P4.
        assert_eq!(slots.last().unwrap().period.no, PeriodNo(4));
        // Another weekday is untouched.
        let tue = resolve_day(
            &BellSchedule::standard(),
            Weekday::Tue,
            &t.entries,
            &t.courses,
            &edits,
        );
        assert_eq!(tue.len(), 2);
    }

    #[test]
    fn notes_are_one_line_and_capped() {
        use super::super::resolve::sanitize_note;
        assert_eq!(sanitize_note("  cabin\n 204  "), Some("cabin 204".into()));
        assert_eq!(sanitize_note("   "), None);
        let long = "x".repeat(500);
        assert_eq!(
            sanitize_note(&long).unwrap().chars().count(),
            super::super::COURSE_NOTE_MAX_LEN
        );
    }

    #[test]
    fn resolves_free_lunch_and_trims() {
        let t = tt();
        let slots = resolve_day(
            &BellSchedule::standard(),
            Weekday::Thu,
            &t.entries,
            &t.courses,
            &UserEdits::default(),
        );
        // P1..=P6: class, free, lab, lab, (P5 free -> lunch candidate), class.
        assert_eq!(slots.len(), 6);
        assert!(matches!(slots[1].kind, SlotKind::Free));
        // P4 holds the lab so lunch falls on P5.
        assert!(matches!(slots[4].kind, SlotKind::Lunch));
        match &slots[0].kind {
            SlotKind::Class(c) => {
                assert_eq!(c.room.as_deref(), Some("R1"));
                assert_eq!(c.faculty.as_deref(), Some("Dr F"));
                assert!(!c.is_lab);
            }
            _ => panic!(),
        }
        assert!(matches!(&slots[2].kind, SlotKind::Class(c) if c.is_lab));
    }

    #[test]
    fn empty_day_has_no_slots() {
        let t = tt();
        let slots = resolve_day(
            &BellSchedule::standard(),
            Weekday::Mon,
            &t.entries,
            &t.courses,
            &UserEdits::default(),
        );
        assert!(slots.is_empty());
    }

    #[test]
    fn lunch_none_when_both_candidates_taken() {
        let b = BellSchedule::standard();
        assert_eq!(lunch_period(&b, &[PeriodNo(4)]), Some(PeriodNo(5)));
        assert_eq!(lunch_period(&b, &[PeriodNo(4), PeriodNo(5)]), None);
    }

    #[test]
    fn week_has_six_days_and_unknown_saturday() {
        let monday = LocalDate {
            year: 2026,
            month: 11,
            day: 30,
        };
        let w = build_week(
            &BellSchedule::standard(),
            &tt(),
            &UserEdits::default(),
            &[],
            monday,
        );
        assert_eq!(w.days.len(), 6);
        assert_eq!(w.days[3].weekday, Weekday::Thu);
        assert_eq!(w.days[3].date.day, 3);
        assert!(!w.days[3].slots.is_empty());
        assert!(matches!(w.days[5].order, DayOrder::NoClasses(_)));
        assert!(w.days[5].slots.is_empty());
    }

    #[test]
    fn today_schedule_finds_the_day_and_handles_sunday() {
        let b = BellSchedule::standard();
        let thu = LocalDate {
            year: 2026,
            month: 12,
            day: 3,
        };
        let d = today_schedule(&b, &tt(), &UserEdits::default(), &[], thu);
        assert_eq!(d.date, thu);
        assert!(!d.slots.is_empty());
        let sun = LocalDate { day: 6, ..thu };
        let d = today_schedule(&b, &tt(), &UserEdits::default(), &[], sun);
        assert!(d.slots.is_empty());
        assert!(matches!(d.order, DayOrder::NoClasses(_)));
    }

    #[test]
    fn split_lab_needs_a_choice_until_picked() {
        let b = BellSchedule::standard();
        let t = tt();
        let c = labs_needing_choice(&b, &t, &[]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].allowed_days, vec![Weekday::Tue, Weekday::Thu]);
        let picked = [LabDayPreference {
            course_code: "NW1".into(),
            day: Weekday::Tue,
        }];
        assert!(labs_needing_choice(&b, &t, &picked).is_empty());
    }
}
