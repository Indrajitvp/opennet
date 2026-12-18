//! Display rows for one day: consecutive periods of the same class (a lab
//! block) or of free time collapse into a single row; lunch stands alone.

use crate::features::timetable::model::{ClockTime, DaySchedule, PeriodNo, SlotKind, SlotSource};

/// What a row shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKind {
    Class {
        name: String,
        room: Option<String>,
        faculty: Option<String>,
        note: Option<String>,
        is_lab: bool,
        /// The student changed this slot (weekly override).
        edited: bool,
    },
    Free,
    Lunch,
}

/// One row of the day list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayRow {
    pub kind: RowKind,
    pub from: PeriodNo,
    pub to: PeriodNo,
    pub start: ClockTime,
    pub end: ClockTime,
}

impl DayRow {
    /// Whether `t` falls inside the row (start inclusive, end exclusive;
    /// the short break right after a row is not part of it).
    pub fn contains(&self, t: ClockTime) -> bool {
        self.start <= t && t < self.end
    }

    pub fn is_class(&self) -> bool {
        matches!(self.kind, RowKind::Class { .. })
    }
}

/// Collapses a day's slots into rows.
pub fn day_rows(day: &DaySchedule) -> Vec<DayRow> {
    let mut rows: Vec<DayRow> = Vec::new();
    for slot in &day.slots {
        let kind = match &slot.kind {
            SlotKind::Class(c) => RowKind::Class {
                name: c.course.name.clone(),
                room: c.room.clone(),
                faculty: c.faculty.clone(),
                note: c.note.clone(),
                is_lab: c.is_lab,
                edited: c.source == SlotSource::UserOverride,
            },
            SlotKind::Lunch => RowKind::Lunch,
            SlotKind::Free => RowKind::Free,
        };
        if let Some(last) = rows.last_mut() {
            let mergeable = match (&last.kind, &kind) {
                (RowKind::Free, RowKind::Free) => true,
                (RowKind::Class { name: a, .. }, RowKind::Class { name: b, .. }) => {
                    // Not across a break: `now` would mark the row during it.
                    a == b && last.to.0 + 1 == slot.period.no.0 && last.end == slot.period.start
                }
                _ => false,
            };
            if mergeable {
                last.to = slot.period.no;
                last.end = slot.period.end;
                continue;
            }
        }
        rows.push(DayRow {
            kind,
            from: slot.period.no,
            to: slot.period.no,
            start: slot.period.start,
            end: slot.period.end,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::timetable::model::DayOrder;
    use crate::features::timetable::model::{
        ClassInfo, Course, LocalDate, PeriodSlot, ResolvedSlot, SlotSource, Weekday,
    };

    fn slot(no: u8, kind: SlotKind) -> ResolvedSlot {
        let start = 9 * 60 + u16::from(no) * 60;
        ResolvedSlot {
            period: PeriodSlot {
                no: PeriodNo(no),
                start: ClockTime(start),
                end: ClockTime(start + 60),
            },
            kind,
        }
    }

    fn class(name: &str, lab: bool) -> SlotKind {
        SlotKind::Class(ClassInfo {
            course: Course {
                name: name.into(),
                ..Course::default()
            },
            room: None,
            faculty: None,
            is_lab: lab,
            note: None,
            color_index: 0,
            source: SlotSource::Portal,
        })
    }

    #[test]
    fn merges_labs_and_free_but_not_lunch() {
        let day = DaySchedule {
            weekday: Weekday::Thu,
            date: LocalDate {
                year: 2026,
                month: 12,
                day: 3,
            },
            order: DayOrder::Follows(Weekday::Thu),
            slots: vec![
                slot(1, class("Networks Lab", true)),
                slot(2, class("Networks Lab", true)),
                slot(3, SlotKind::Free),
                slot(4, SlotKind::Free),
                slot(5, SlotKind::Lunch),
                slot(6, class("OS", false)),
            ],
        };
        let rows = day_rows(&day);
        assert_eq!(rows.len(), 4);
        assert_eq!((rows[0].from, rows[0].to), (PeriodNo(1), PeriodNo(2)));
        assert_eq!(rows[1].kind, RowKind::Free);
        assert_eq!((rows[1].from, rows[1].to), (PeriodNo(3), PeriodNo(4)));
        assert_eq!(rows[2].kind, RowKind::Lunch);
        assert!(rows[3].is_class());
        let free = super::super::free::free_blocks(&day);
        assert_eq!(free.len(), 1);
        assert!(free[0].includes_lunch);
    }
}
