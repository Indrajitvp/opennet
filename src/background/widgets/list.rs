//! The timetable list card: one date, one row per period.
//! Pure: the resolved day, the bell and the clock are parameters.

use crate::features::timetable::{
    logic::{add_days, format_hm, short_date_label},
    model::{
        BellSchedule, ClockTime, DayOrder, DaySchedule, LocalDate, LocalDateTime, NoClassReason,
        PeriodNo, PeriodSlot, ResolvedSlot, SlotKind,
    },
};

/// The widget shows tomorrow from this moment, as `SASTRANet`'s list does.
pub const ROLLOVER: ClockTime = ClockTime(18 * 60);

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Row {
    pub start: String,
    pub end: String,
    pub title: String,
    pub detail: String,
    /// `class`, `lunch` or `free`: picks the accent in the launcher.
    pub kind: &'static str,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct ListCard {
    /// "Today · Thu, 3 Dec" or "Tomorrow · Fri, 4 Dec".
    pub header: String,
    pub rows: Vec<Row>,
    /// Shown instead of rows when there are none.
    pub empty: String,
}

/// The date the card describes at `now`: today, or tomorrow from 18:00.
pub fn target_date(now: LocalDateTime) -> LocalDate {
    if now.time >= ROLLOVER {
        add_days(now.date, 1)
    } else {
        now.date
    }
}

fn row(period: PeriodSlot, title: &str, detail: String, kind: &'static str) -> Row {
    Row {
        start: format_hm(period.start),
        end: format_hm(period.end),
        title: title.into(),
        detail,
        kind,
    }
}

fn empty_text(order: &DayOrder) -> String {
    match order {
        DayOrder::NoClasses(NoClassReason::Sunday) => "No classes on Sunday".into(),
        DayOrder::NoClasses(NoClassReason::Holiday(n))
            if n == crate::features::timetable::logic::SATURDAY_HOLIDAY =>
        {
            "Saturday holiday".into()
        }
        DayOrder::NoClasses(NoClassReason::Holiday(n)) => format!("Holiday: {n}"),
        DayOrder::NoClasses(NoClassReason::Exams(n)) => format!("Exams: {n}"),
        DayOrder::NoClasses(NoClassReason::Event(n)) => n.clone(),
        DayOrder::Unknown => "Schedule unknown for this day".into(),
        DayOrder::Follows(_) => "No classes".into(),
    }
}

fn class_of(slot: &ResolvedSlot) -> Option<(&str, Option<&str>)> {
    match &slot.kind {
        SlotKind::Class(c) => Some((
            c.course.name.as_str(),
            c.room.as_deref().filter(|r| !r.trim().is_empty()),
        )),
        _ => None,
    }
}

/// One row per class period (labs stay separate), plus lunch in the first
/// lunch candidate no class holds and the free hour right after it. Both use
/// the full bell, so they follow a morning-only day too. When every candidate
/// is taken there is no lunch row and no free hour.
pub fn list_card(day: &DaySchedule, bell: &BellSchedule, today: LocalDate) -> ListCard {
    let label = if day.date == today {
        "Today"
    } else {
        "Tomorrow"
    };
    let header = format!("{label} · {}", short_date_label(day.date));
    let mut classes: Vec<(PeriodSlot, &str, Option<&str>)> = match day.order {
        DayOrder::Follows(_) => day
            .slots
            .iter()
            .filter_map(|s| class_of(s).map(|(n, r)| (s.period, n, r)))
            .collect(),
        _ => Vec::new(),
    };
    if classes.is_empty() {
        return ListCard {
            header,
            rows: Vec::new(),
            empty: empty_text(&day.order),
        };
    }
    classes.sort_by_key(|(p, _, _)| p.start);
    let taken = |no: PeriodNo| classes.iter().any(|(p, _, _)| p.no == no);
    let mut rows: Vec<(ClockTime, Row)> = classes
        .iter()
        .map(|(p, name, room)| {
            (
                p.start,
                row(*p, name, room.unwrap_or_default().to_owned(), "class"),
            )
        })
        .collect();
    let lunch = bell
        .lunch_candidates
        .iter()
        .copied()
        .find(|c| !taken(*c))
        .and_then(|no| bell.periods.iter().find(|p| p.no == no));
    if let Some(lunch) = lunch {
        rows.push((lunch.start, row(*lunch, "Lunch", String::new(), "lunch")));
        let after = bell
            .periods
            .iter()
            .find(|p| p.no.0 == lunch.no.0 + 1 && !taken(p.no));
        if let Some(free) = after {
            rows.push((free.start, row(*free, "Free hour", String::new(), "free")));
        }
    }
    rows.sort_by_key(|(start, _)| *start);
    ListCard {
        header,
        rows: rows.into_iter().map(|(_, r)| r).collect(),
        empty: String::new(),
    }
}

/// The next moment the list can read differently: 18:00, else midnight.
pub fn next_change(now: LocalDateTime) -> LocalDateTime {
    if now.time < ROLLOVER {
        LocalDateTime {
            date: now.date,
            time: ROLLOVER,
        }
    } else {
        LocalDateTime {
            date: add_days(now.date, 1),
            time: ClockTime(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::timetable::model::{ClassInfo, Course, SlotSource, Weekday};

    const DAY: LocalDate = LocalDate {
        year: 2026,
        month: 12,
        day: 3,
    };

    fn at(date: LocalDate, h: u16, m: u16) -> LocalDateTime {
        LocalDateTime {
            date,
            time: ClockTime(h * 60 + m),
        }
    }

    fn slot(bell: &BellSchedule, no: u8, name: &str, room: Option<&str>) -> ResolvedSlot {
        ResolvedSlot {
            period: *bell.periods.iter().find(|p| p.no.0 == no).unwrap(),
            kind: SlotKind::Class(ClassInfo {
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
            }),
        }
    }

    fn day_with(date: LocalDate, classes: &[(u8, &str)]) -> DaySchedule {
        let bell = BellSchedule::standard();
        DaySchedule {
            weekday: Weekday::Thu,
            date,
            order: DayOrder::Follows(Weekday::Thu),
            slots: classes
                .iter()
                .map(|(no, name)| slot(&bell, *no, name, Some("R1")))
                .collect(),
        }
    }

    fn titles(card: &ListCard) -> Vec<String> {
        card.rows
            .iter()
            .map(|r| format!("{}|{}", r.start, r.title))
            .collect()
    }

    #[test]
    fn lab_periods_stay_separate_rows_with_their_own_times() {
        let bell = BellSchedule::standard();
        let day = day_with(DAY, &[(1, "Physics Lab"), (2, "Physics Lab"), (3, "Maths")]);
        let card = list_card(&day, &bell, DAY);
        assert_eq!(
            titles(&card)[..3],
            ["8:45|Physics Lab", "9:45|Physics Lab", "11:00|Maths"]
        );
        assert_eq!(card.rows[0].end, "9:45");
        assert_eq!(card.rows[0].detail, "R1");
        assert_eq!(card.header, "Today · Thu, 3 Dec");
    }

    #[test]
    fn lunch_takes_the_first_free_candidate_then_one_free_hour() {
        let bell = BellSchedule::standard();
        // P4 is a class, so lunch moves to P5 and the free hour to P6.
        let day = day_with(DAY, &[(3, "Maths"), (4, "Chem"), (7, "Bio")]);
        let card = list_card(&day, &bell, DAY);
        assert_eq!(
            titles(&card),
            [
                "11:00|Maths",
                "12:00|Chem",
                "1:00|Lunch",
                "2:00|Free hour",
                "3:15|Bio"
            ]
        );
    }

    #[test]
    fn a_morning_only_day_still_gets_lunch_and_a_free_hour() {
        let bell = BellSchedule::standard();
        let day = day_with(DAY, &[(1, "Maths"), (2, "Physics")]);
        let card = list_card(&day, &bell, DAY);
        assert_eq!(
            titles(&card),
            [
                "8:45|Maths",
                "9:45|Physics",
                "12:00|Lunch",
                "1:00|Free hour"
            ]
        );
        assert_eq!(card.rows[2].kind, "lunch");
        assert_eq!(card.rows[3].kind, "free");
    }

    #[test]
    fn no_lunch_row_when_both_candidates_hold_classes() {
        let bell = BellSchedule::standard();
        let day = day_with(DAY, &[(4, "Maths"), (5, "Physics"), (6, "Bio")]);
        let card = list_card(&day, &bell, DAY);
        assert_eq!(titles(&card), ["12:00|Maths", "1:00|Physics", "2:00|Bio"]);
    }

    #[test]
    fn the_free_hour_is_skipped_when_a_class_holds_the_next_period() {
        let bell = BellSchedule::standard();
        let day = day_with(DAY, &[(1, "Maths"), (5, "Physics")]);
        let card = list_card(&day, &bell, DAY);
        // P4 is free, so lunch goes there; P5 is a class, so no free hour.
        assert_eq!(titles(&card), ["8:45|Maths", "12:00|Lunch", "1:00|Physics"]);
    }

    #[test]
    fn the_target_date_rolls_over_at_18_00_across_months_and_years() {
        assert_eq!(target_date(at(DAY, 17, 59)), DAY);
        assert_eq!(target_date(at(DAY, 18, 0)), LocalDate { day: 4, ..DAY });
        let new_year_eve = LocalDate {
            year: 2026,
            month: 12,
            day: 31,
        };
        assert_eq!(
            target_date(at(new_year_eve, 18, 0)),
            LocalDate {
                year: 2027,
                month: 1,
                day: 1
            }
        );
        let month_end = LocalDate {
            year: 2026,
            month: 2,
            day: 28,
        };
        assert_eq!(
            target_date(at(month_end, 23, 59)),
            LocalDate {
                year: 2026,
                month: 3,
                day: 1
            }
        );
    }

    #[test]
    fn the_header_and_rows_describe_the_same_date() {
        let bell = BellSchedule::standard();
        let tomorrow = LocalDate { day: 4, ..DAY };
        let day = day_with(tomorrow, &[(1, "Maths")]);
        let now = at(DAY, 18, 0);
        assert_eq!(target_date(now), day.date);
        let card = list_card(&day, &bell, DAY);
        assert_eq!(card.header, "Tomorrow · Fri, 4 Dec");
        assert_eq!(card.rows[0].title, "Maths");
    }

    #[test]
    fn empty_days_explain_themselves() {
        let bell = BellSchedule::standard();
        let off = |order| DaySchedule {
            order,
            slots: Vec::new(),
            ..day_with(DAY, &[])
        };
        let holiday = off(DayOrder::NoClasses(NoClassReason::Holiday("Pongal".into())));
        let card = list_card(&holiday, &bell, DAY);
        assert_eq!(card.rows.len(), 0);
        assert_eq!(card.empty, "Holiday: Pongal");
        let sunday = off(DayOrder::NoClasses(NoClassReason::Sunday));
        assert_eq!(list_card(&sunday, &bell, DAY).empty, "No classes on Sunday");
        let blank = off(DayOrder::Follows(Weekday::Thu));
        assert_eq!(list_card(&blank, &bell, DAY).empty, "No classes");
    }

    #[test]
    fn the_card_carries_only_display_text() {
        let bell = BellSchedule::standard();
        let day = day_with(DAY, &[(1, "Maths")]);
        let json = serde_json::to_string(&list_card(&day, &bell, DAY)).unwrap();
        assert!(!json.contains("hidden"));
    }

    #[test]
    fn the_next_change_is_18_00_then_midnight() {
        assert_eq!(next_change(at(DAY, 9, 0)), at(DAY, 18, 0));
        assert_eq!(
            next_change(at(DAY, 18, 0)),
            at(LocalDate { day: 4, ..DAY }, 0, 0)
        );
    }
}
