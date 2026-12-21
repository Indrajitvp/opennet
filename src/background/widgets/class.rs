//! The current and next class card, from the day the Timetable screen shows.
//! Pure: today's resolved schedule and the clock are parameters.

use crate::features::timetable::{
    logic::{add_days, format_clock, format_hm, weekday_of, weekday_short, SATURDAY_HOLIDAY},
    model::{
        ClockTime, DayOrder, DaySchedule, LocalDate, LocalDateTime, NoClassReason, ResolvedSlot,
        SlotKind, UpcomingClass,
    },
};

/// Display strings only. The card carries no course codes, faculty or notes.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct ClassCard {
    /// Small heading: NOW, FIRST CLASS, LUNCH BREAK, DONE and so on.
    pub label: String,
    pub title: String,
    pub detail: String,
    /// Empty when nothing follows.
    pub next: String,
}

fn card(label: &str, title: String, detail: String, next: String) -> ClassCard {
    ClassCard {
        label: label.into(),
        title,
        detail,
        next,
    }
}

/// "9:45–10:45 AM", using the slot's own times so labels and transitions
/// can never disagree.
fn range(slot: &ResolvedSlot) -> String {
    let suffix = if slot.period.end.0 < 12 * 60 {
        "AM"
    } else {
        "PM"
    };
    format!(
        "{}–{} {suffix}",
        format_hm(slot.period.start),
        format_hm(slot.period.end)
    )
}

fn name(slot: &ResolvedSlot) -> &str {
    match &slot.kind {
        SlotKind::Class(c) => c.course.name.as_str(),
        _ => "",
    }
}

fn room(slot: &ResolvedSlot) -> Option<&str> {
    match &slot.kind {
        SlotKind::Class(c) => c.room.as_deref().filter(|r| !r.trim().is_empty()),
        _ => None,
    }
}

/// "9:45–10:45 AM · Room" for the headline class.
fn when_where(slot: &ResolvedSlot) -> String {
    match room(slot) {
        Some(room) => format!("{} · {room}", range(slot)),
        None => range(slot),
    }
}

fn following(slot: &ResolvedSlot) -> String {
    format!("Next · {} · {}", range(slot), name(slot))
}

fn upcoming_line(next: Option<&UpcomingClass>, today: LocalDate) -> String {
    let Some(up) = next else {
        return String::new();
    };
    let when = if up.date == add_days(today, 1) {
        "Tomorrow".to_string()
    } else {
        weekday_short(weekday_of(up.date)).to_string()
    };
    format!(
        "Next · {when} {} · {}",
        format_clock(up.slot.period.start),
        name(&up.slot)
    )
}

/// The reason text the Timetable screen gives for an empty day.
fn reason(order: &DayOrder) -> String {
    match order {
        DayOrder::NoClasses(NoClassReason::Sunday) => "Sunday".into(),
        DayOrder::NoClasses(NoClassReason::Holiday(n)) if n == SATURDAY_HOLIDAY => {
            "Saturday holiday".into()
        }
        DayOrder::NoClasses(NoClassReason::Holiday(n)) => format!("Holiday: {n}"),
        DayOrder::NoClasses(NoClassReason::Exams(n)) => format!("Exams: {n}"),
        DayOrder::NoClasses(NoClassReason::Event(n)) => n.clone(),
        DayOrder::Unknown => "Day order unknown".into(),
        DayOrder::Follows(_) => "Nothing scheduled".into(),
    }
}

/// What the widget shows at `now`. Every period is its own class, so back to
/// back labs stay separate and the next line is always the following period.
pub fn class_card(
    day: &DaySchedule,
    now: LocalDateTime,
    upcoming: Option<&UpcomingClass>,
) -> ClassCard {
    let later = upcoming_line(upcoming, now.date);
    let classes: Vec<&ResolvedSlot> = match day.order {
        DayOrder::Follows(_) => day
            .slots
            .iter()
            .filter(|s| matches!(s.kind, SlotKind::Class(_)))
            .collect(),
        _ => Vec::new(),
    };
    if classes.is_empty() {
        let title = match day.order {
            DayOrder::Unknown => "No class schedule",
            _ => "No classes today",
        };
        return card("TODAY", title.into(), reason(&day.order), later);
    }
    let t = now.time;
    let after = |i: usize| classes.get(i + 1).map(|s| following(s));
    // Start inclusive, end exclusive, as everywhere else in the app.
    if let Some(i) = classes
        .iter()
        .position(|s| s.period.start <= t && t < s.period.end)
    {
        let next = after(i).unwrap_or_else(|| "Last class today".into());
        return card("NOW", name(classes[i]).into(), when_where(classes[i]), next);
    }
    if classes[0].period.start > t {
        return card(
            "FIRST CLASS",
            name(classes[0]).into(),
            when_where(classes[0]),
            after(0).unwrap_or_else(|| "Only class today".into()),
        );
    }
    let Some(next) = classes.iter().find(|s| s.period.start > t) else {
        return card(
            "DONE",
            "Classes are over".into(),
            "Enjoy the rest of your day".into(),
            later,
        );
    };
    let (label, title) = match day
        .slots
        .iter()
        .find(|s| s.period.start <= t && t < s.period.end)
        .map(|s| &s.kind)
    {
        Some(SlotKind::Lunch) => ("LUNCH BREAK", "Lunch break"),
        Some(SlotKind::Free) => ("FREE PERIOD", "Free period"),
        _ => ("BREAK", "Break"),
    };
    card(
        label,
        title.into(),
        format!("Next class at {}", format_clock(next.period.start)),
        following(next),
    )
}

/// The next minute at which this card can read differently: a period edge
/// still ahead today, else midnight. Empty days only change at midnight.
pub fn next_change(day: &DaySchedule, now: LocalDateTime) -> LocalDateTime {
    let edge = match day.order {
        DayOrder::Follows(_) => day
            .slots
            .iter()
            .flat_map(|s| [s.period.start, s.period.end])
            .filter(|&e| e > now.time)
            .min(),
        _ => None,
    };
    match edge {
        Some(time) => LocalDateTime {
            date: now.date,
            time,
        },
        None => LocalDateTime {
            date: add_days(now.date, 1),
            time: ClockTime(0),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::timetable::model::{
        ClassInfo, Course, PeriodNo, PeriodSlot, SlotSource, Weekday,
    };

    const DAY: LocalDate = LocalDate {
        year: 2026,
        month: 12,
        day: 3,
    };

    fn at(h: u16, m: u16) -> LocalDateTime {
        LocalDateTime {
            date: DAY,
            time: ClockTime(h * 60 + m),
        }
    }

    fn slot(no: u8, from: (u16, u16), to: (u16, u16), kind: SlotKind) -> ResolvedSlot {
        ResolvedSlot {
            period: PeriodSlot {
                no: PeriodNo(no),
                start: ClockTime(from.0 * 60 + from.1),
                end: ClockTime(to.0 * 60 + to.1),
            },
            kind,
        }
    }

    fn class(name: &str, room: Option<&str>) -> SlotKind {
        SlotKind::Class(ClassInfo {
            course: Course {
                name: name.into(),
                ..Course::default()
            },
            room: room.map(Into::into),
            faculty: Some("hidden".into()),
            is_lab: false,
            note: Some("hidden".into()),
            color_index: 0,
            source: SlotSource::Portal,
        })
    }

    /// Standard bell: classes P1, P2 (a lab pair), P4 and the late P7, with
    /// the 10:45 break, a lunch period and a free period between.
    fn day() -> DaySchedule {
        DaySchedule {
            weekday: Weekday::Thu,
            date: DAY,
            order: DayOrder::Follows(Weekday::Thu),
            slots: vec![
                slot(1, (8, 45), (9, 45), class("Physics Lab", Some("L1"))),
                slot(2, (9, 45), (10, 45), class("Physics Lab", Some("L1"))),
                slot(3, (11, 0), (12, 0), SlotKind::Free),
                slot(4, (12, 0), (13, 0), SlotKind::Lunch),
                slot(5, (13, 0), (14, 0), class("Maths", None)),
                slot(6, (14, 0), (15, 0), SlotKind::Free),
                slot(7, (15, 15), (16, 15), class("Chemistry", Some("B2"))),
            ],
        }
    }

    fn up(date: LocalDate, h: u16, name: &str) -> UpcomingClass {
        UpcomingClass {
            date,
            slot: slot(1, (h, 45), (h + 1, 45), class(name, None)),
        }
    }

    #[test]
    fn before_the_first_bell_shows_first_and_second_period() {
        let c = class_card(&day(), at(8, 44), None);
        assert_eq!(c.label, "FIRST CLASS");
        assert_eq!(c.title, "Physics Lab");
        assert_eq!(c.detail, "8:45–9:45 AM · L1");
        // The second period of a lab is its own line, not merged.
        assert_eq!(c.next, "Next · 9:45–10:45 AM · Physics Lab");
    }

    #[test]
    fn a_class_runs_from_its_start_until_its_end_exclusive() {
        let d = day();
        assert_eq!(class_card(&d, at(8, 45), None).label, "NOW");
        let mid = class_card(&d, at(9, 44), None);
        assert_eq!(mid.detail, "8:45–9:45 AM · L1");
        let next = class_card(&d, at(9, 45), None);
        assert_eq!(next.detail, "9:45–10:45 AM · L1");
        assert_eq!(next.next, "Next · 1:00–2:00 PM · Maths");
    }

    #[test]
    fn breaks_free_periods_and_lunch_are_named() {
        let d = day();
        let gap = class_card(&d, at(10, 45), None);
        assert_eq!((gap.label.as_str(), gap.title.as_str()), ("BREAK", "Break"));
        assert_eq!(gap.detail, "Next class at 1:00 PM");
        assert_eq!(gap.next, "Next · 1:00–2:00 PM · Maths");
        assert_eq!(class_card(&d, at(11, 0), None).label, "FREE PERIOD");
        assert_eq!(class_card(&d, at(12, 59), None).label, "LUNCH BREAK");
        // The short break before the 15:15 class is a break, not a free period.
        let late = class_card(&d, at(15, 0), None);
        assert_eq!(late.label, "BREAK");
        assert_eq!(late.detail, "Next class at 3:15 PM");
    }

    #[test]
    fn the_late_afternoon_classes_use_their_real_times() {
        let d = day();
        let c = class_card(&d, at(15, 30), None);
        assert_eq!(c.label, "NOW");
        assert_eq!(c.title, "Chemistry");
        assert_eq!(c.detail, "3:15–4:15 PM · B2");
        assert_eq!(c.next, "Last class today");
        assert_eq!(class_card(&d, at(16, 15), None).label, "DONE");
    }

    #[test]
    fn done_for_the_day_points_at_the_next_teaching_day() {
        let tomorrow = LocalDate { day: 4, ..DAY };
        let c = class_card(&day(), at(17, 15), Some(&up(tomorrow, 8, "Biology")));
        assert_eq!(c.label, "DONE");
        assert_eq!(c.next, "Next · Tomorrow 8:45 AM · Biology");
        let monday = LocalDate { day: 7, ..DAY };
        let c = class_card(&day(), at(17, 15), Some(&up(monday, 8, "Biology")));
        assert_eq!(c.next, "Next · Mon 8:45 AM · Biology");
    }

    #[test]
    fn days_without_classes_say_why_and_never_a_stale_class() {
        let monday = LocalDate { day: 7, ..DAY };
        let off = |order| DaySchedule {
            order,
            slots: Vec::new(),
            ..day()
        };
        let holiday = off(DayOrder::NoClasses(NoClassReason::Holiday("Pongal".into())));
        let c = class_card(&holiday, at(10, 0), Some(&up(monday, 8, "Maths")));
        assert_eq!(c.title, "No classes today");
        assert_eq!(c.detail, "Holiday: Pongal");
        assert_eq!(c.next, "Next · Mon 8:45 AM · Maths");
        let cia = off(DayOrder::NoClasses(NoClassReason::Exams("CIA I".into())));
        assert_eq!(class_card(&cia, at(10, 0), None).detail, "Exams: CIA I");
        let saturday = off(DayOrder::NoClasses(NoClassReason::Holiday(
            SATURDAY_HOLIDAY.into(),
        )));
        assert_eq!(
            class_card(&saturday, at(10, 0), None).detail,
            "Saturday holiday"
        );
        let unknown = class_card(&off(DayOrder::Unknown), at(10, 0), None);
        assert_eq!(unknown.title, "No class schedule");
        // A normal weekday with nothing scheduled is not a holiday.
        let blank = class_card(&off(DayOrder::Follows(Weekday::Thu)), at(10, 0), None);
        assert_eq!(blank.detail, "Nothing scheduled");
    }

    #[test]
    fn a_swapped_day_uses_the_slots_it_was_given() {
        // A working Saturday following Thursday's order resolves to slots with
        // its own date; the card never looks at the weekday name.
        let sat = DaySchedule {
            weekday: Weekday::Sat,
            date: LocalDate { day: 5, ..DAY },
            ..day()
        };
        let now = LocalDateTime {
            date: sat.date,
            time: ClockTime(13 * 60 + 30),
        };
        assert_eq!(class_card(&sat, now, None).title, "Maths");
    }

    #[test]
    fn the_card_exposes_only_display_text() {
        let json = serde_json::to_string(&class_card(&day(), at(9, 0), None)).unwrap();
        assert!(!json.contains("hidden"));
    }

    #[test]
    fn the_next_change_is_the_next_period_edge_then_midnight() {
        let d = day();
        let edge = |h, m| next_change(&d, at(h, m)).time;
        assert_eq!(edge(8, 0), ClockTime(8 * 60 + 45));
        assert_eq!(edge(8, 45), ClockTime(9 * 60 + 45));
        assert_eq!(edge(10, 45), ClockTime(11 * 60));
        assert_eq!(edge(15, 0), ClockTime(15 * 60 + 15));
        // After the last period it waits for midnight and the next date.
        let night = next_change(&d, at(16, 15));
        assert_eq!(night.date, LocalDate { day: 4, ..DAY });
        assert_eq!(night.time, ClockTime(0));
        // No classes at all: nothing to do before midnight.
        let off = DaySchedule {
            order: DayOrder::NoClasses(NoClassReason::Sunday),
            slots: Vec::new(),
            ..day()
        };
        assert_eq!(next_change(&off, at(8, 0)).time, ClockTime(0));
    }
}
