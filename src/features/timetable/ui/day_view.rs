//! One day's slots: class, free and lunch rows in a card.

use dioxus::prelude::*;

use super::free_card::FreeCard;
use super::states::NoClassesDay;
use crate::features::timetable::logic::{
    day_rows, format_range, free_together_at, DayRow, RowKind,
};
use crate::features::timetable::model::{
    DaySchedule, FreeBlock, LocalDateTime, PeriodNo, WeekSchedule,
};
use crate::ui::{Card, ListRow, Tone};

/// Title, subtitle and trailing label of a row.
fn row_text(row: &DayRow, is_now: bool) -> (String, String, Option<String>) {
    let range = format_range(row.start, row.end);
    match &row.kind {
        RowKind::Class {
            name,
            room,
            faculty,
            note,
            is_lab,
            edited,
        } => {
            let mut parts = vec![range];
            parts.extend(room.clone());
            parts.extend(faculty.clone());
            parts.extend(note.as_ref().map(|n| format!("note: {n}")));
            if *edited {
                parts.push("changed by you".to_string());
            }
            let value = if is_now {
                Some("Now".to_string())
            } else {
                is_lab.then(|| "Lab".to_string())
            };
            (name.clone(), parts.join(" · "), value)
        }
        RowKind::Free => ("Free".into(), range, None),
        RowKind::Lunch => ("Lunch".into(), range, None),
    }
}

/// A friend's nickname with their week (built for the same week as `day`).
pub type FriendWeek = (String, WeekSchedule);

/// Nicknames of friends free in every period from `from` to `to` on `day`'s tab.
fn free_friends(
    day: &DaySchedule,
    from: PeriodNo,
    to: PeriodNo,
    friends: &[FriendWeek],
) -> Vec<String> {
    friends
        .iter()
        .filter(|(_, week)| {
            let one = std::slice::from_ref(week);
            (from.0..=to.0).all(|p| !free_together_at(day.weekday, PeriodNo(p), one).is_empty())
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// The rows of `day` as list rows. `classes_only` hides free and lunch rows.
/// With `friends`, free rows say who is free too. `on_edit` makes rows
/// tappable: a class row reports its periods (a lab block is two), a free
/// row only its first hour (the student's own timetable).
#[component]
pub fn DayList(
    day: DaySchedule,
    now: LocalDateTime,
    #[props(default)] classes_only: bool,
    #[props(default)] friends: Vec<FriendWeek>,
    on_edit: Option<EventHandler<(PeriodNo, PeriodNo)>>,
) -> Element {
    let rows: Vec<DayRow> = day_rows(&day)
        .into_iter()
        .filter(|r| !classes_only || r.is_class())
        .collect();
    rsx! {
        for row in rows {
            {
                let is_now = now.date == day.date && row.contains(now.time);
                let (from, to) = (row.from, row.to);
                let onclick =
                    on_edit.map(|h| EventHandler::new(move |_: MouseEvent| h.call((from, to))));
                if !row.is_class() {
                    let block = FreeBlock {
                        weekday: day.weekday,
                        from: row.from,
                        to: row.to,
                        start: row.start,
                        end: row.end,
                        includes_lunch: row.kind == RowKind::Lunch,
                    };
                    let free_with = free_friends(&day, row.from, row.to, &friends);
                    return rsx! {
                        FreeCard {
                            key: "{row.from.0}",
                            block,
                            is_now,
                            free_with,
                            onclick: on_edit.map(|h| EventHandler::new(move |()| h.call((from, from)))),
                        }
                    };
                }
                let (title, subtitle, value) = row_text(&row, is_now);
                let initial = title.chars().next().map(|c| c.to_uppercase().to_string());
                rsx! {
                    ListRow {
                        key: "{row.from.0}",
                        initial,
                        title,
                        subtitle,
                        value,
                        status_tone: if is_now { Some(Tone::Primary) } else { None },
                        chevron: false,
                        onclick,
                    }
                }
            }
        }
    }
}

/// Day card. An empty day explains why (`NoClassesDay`). `friends` adds
/// "free too" names to free rows.
#[component]
pub fn DayView(
    day: DaySchedule,
    now: LocalDateTime,
    #[props(default)] friends: Vec<FriendWeek>,
    on_edit: Option<EventHandler<(PeriodNo, PeriodNo)>>,
    /// Adds "Change day order" to an empty day.
    on_day_order: Option<EventHandler<()>>,
) -> Element {
    if day.slots.is_empty() {
        return rsx! {
            NoClassesDay { order: day.order.clone(), on_change: on_day_order }
        };
    }
    rsx! {
        Card { padded: false,
            DayList { day, now, friends, on_edit }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::timetable::model::{ClockTime, PeriodNo};

    #[test]
    fn row_text_matches_the_mockup() {
        let row = DayRow {
            kind: RowKind::Class {
                name: "DBMS".into(),
                room: Some("LTC-204".into()),
                faculty: Some("Faculty A".into()),
                note: None,
                is_lab: false,
                edited: false,
            },
            from: PeriodNo(1),
            to: PeriodNo(1),
            start: ClockTime(525),
            end: ClockTime(575),
        };
        let (t, s, v) = row_text(&row, true);
        assert_eq!(t, "DBMS");
        assert_eq!(s, "8:45–9:35 · LTC-204 · Faculty A");
        assert_eq!(v.as_deref(), Some("Now"));
        assert_eq!(row_text(&row, false).2, None);
    }

    #[test]
    fn lab_and_note() {
        let row = DayRow {
            kind: RowKind::Class {
                name: "Networks Lab".into(),
                room: Some("Lab 2".into()),
                faculty: None,
                note: Some("bring record".into()),
                is_lab: true,
                edited: false,
            },
            from: PeriodNo(5),
            to: PeriodNo(6),
            start: ClockTime(780),
            end: ClockTime(900),
        };
        let (_, s, v) = row_text(&row, false);
        assert_eq!(s, "1:00–3:00 · Lab 2 · note: bring record");
        let mut edited = row.clone();
        if let RowKind::Class { edited: e, .. } = &mut edited.kind {
            *e = true;
        }
        assert_eq!(
            row_text(&edited, false).1,
            "1:00–3:00 · Lab 2 · note: bring record · changed by you"
        );
        assert_eq!(v.as_deref(), Some("Lab"));
    }
}
