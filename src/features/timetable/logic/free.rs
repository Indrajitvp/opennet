//! Free blocks and free-together across owners.

use crate::features::timetable::model::{
    DayOrder, DaySchedule, FreeBlock, Owner, PeriodNo, SlotKind, WeekSchedule, Weekday,
};

/// Whether the owner of `day` has no class in `period`. A no-class day
/// (holiday, Sunday, exams) is free; an unknown day order is never free
/// (no guessing).
fn free_in(day: &DaySchedule, period: PeriodNo) -> bool {
    match day.order {
        DayOrder::NoClasses(_) => true,
        DayOrder::Unknown => false,
        DayOrder::Follows(_) => !day
            .slots
            .iter()
            .any(|s| s.period.no == period && matches!(s.kind, SlotKind::Class(_))),
    }
}

/// Merges consecutive free/lunch slots into blocks (breaks between
/// periods do not split a block).
pub fn free_blocks(day: &DaySchedule) -> Vec<FreeBlock> {
    let mut out: Vec<FreeBlock> = Vec::new();
    let mut open = false;
    for slot in &day.slots {
        if matches!(slot.kind, SlotKind::Class(_)) {
            open = false;
            continue;
        }
        let lunch = matches!(slot.kind, SlotKind::Lunch);
        match out.last_mut().filter(|_| open) {
            Some(b) => {
                b.to = slot.period.no;
                b.end = slot.period.end;
                b.includes_lunch |= lunch;
            }
            None => {
                open = true;
                out.push(FreeBlock {
                    weekday: day.weekday,
                    from: slot.period.no,
                    to: slot.period.no,
                    start: slot.period.start,
                    end: slot.period.end,
                    includes_lunch: lunch,
                });
            }
        }
    }
    out
}

/// Periods free in *every* given day schedule for the same weekday.
/// Used by "free together" with friends; works for one schedule too.
/// Blocks are taken within the first schedule's slots (its first..last
/// period), so with one schedule this equals `free_blocks`.
pub fn common_free_blocks(days: &[&DaySchedule]) -> Vec<FreeBlock> {
    let Some((first, others)) = days.split_first() else {
        return Vec::new();
    };
    let mut out: Vec<FreeBlock> = Vec::new();
    let mut open = false;
    for slot in &first.slots {
        let free = !matches!(slot.kind, SlotKind::Class(_))
            && others.iter().all(|d| free_in(d, slot.period.no));
        if !free {
            open = false;
            continue;
        }
        let lunch = matches!(slot.kind, SlotKind::Lunch);
        match out.last_mut().filter(|_| open) {
            Some(b) => {
                b.to = slot.period.no;
                b.end = slot.period.end;
                b.includes_lunch |= lunch;
            }
            None => {
                open = true;
                out.push(FreeBlock {
                    weekday: first.weekday,
                    from: slot.period.no,
                    to: slot.period.no,
                    start: slot.period.start,
                    end: slot.period.end,
                    includes_lunch: lunch,
                });
            }
        }
    }
    out
}

/// Owners (from `others`) who are also free/lunch in the given slot.
/// Powers "Arun is free too" hints on free cards.
/// An owner whose week has no tab for `weekday` is left out.
pub fn free_together_at(weekday: Weekday, period: PeriodNo, others: &[WeekSchedule]) -> Vec<Owner> {
    others
        .iter()
        .filter(|w| {
            w.days
                .iter()
                .find(|d| d.weekday == weekday)
                .is_some_and(|d| free_in(d, period))
        })
        .map(|w| w.owner.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::timetable::model::{
        ClassInfo, ClockTime, Course, LocalDate, NoClassReason, PeriodSlot, ResolvedSlot,
        SlotSource,
    };

    fn slot(no: u8, kind: SlotKind) -> ResolvedSlot {
        let start = 8 * 60 + 45 + u16::from(no - 1) * 55;
        ResolvedSlot {
            period: PeriodSlot {
                no: PeriodNo(no),
                start: ClockTime(start),
                end: ClockTime(start + 50),
            },
            kind,
        }
    }

    fn class(code: &str) -> SlotKind {
        SlotKind::Class(ClassInfo {
            course: Course {
                code: code.into(),
                name: code.into(),
                ..Course::default()
            },
            room: None,
            faculty: None,
            is_lab: false,
            note: None,
            color_index: 0,
            source: SlotSource::Portal,
        })
    }

    /// Mon schedule: `busy` periods hold a class, the rest of 1..=7 are free
    /// (period 4 is lunch when free).
    fn day(order: DayOrder, busy: &[u8]) -> DaySchedule {
        let slots = if matches!(order, DayOrder::Follows(_)) {
            (1..=7)
                .map(|p| {
                    if busy.contains(&p) {
                        slot(p, class("X"))
                    } else if p == 4 {
                        slot(p, SlotKind::Lunch)
                    } else {
                        slot(p, SlotKind::Free)
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        DaySchedule {
            weekday: Weekday::Mon,
            date: LocalDate {
                year: 2027,
                month: 1,
                day: 4,
            },
            order,
            slots,
        }
    }

    fn mon(busy: &[u8]) -> DaySchedule {
        day(DayOrder::Follows(Weekday::Mon), busy)
    }

    #[test]
    fn common_free_blocks_need_everyone_free() {
        let me = mon(&[1, 2, 6]);
        let friend = mon(&[3, 7]);
        let blocks = common_free_blocks(&[&me, &friend]);
        let spans: Vec<(u8, u8, bool)> = blocks
            .iter()
            .map(|b| (b.from.0, b.to.0, b.includes_lunch))
            .collect();
        // Me free 3-5 and 7; friend busy 3 and 7 -> only 4-5 together.
        assert_eq!(spans, vec![(4, 5, true)]);
        // One schedule: same as its own free blocks.
        assert_eq!(common_free_blocks(&[&me]), free_blocks(&me));
        // A friend on holiday is free all day; an unknown day never is.
        let holiday = day(
            DayOrder::NoClasses(NoClassReason::Holiday(String::new())),
            &[],
        );
        assert_eq!(common_free_blocks(&[&me, &holiday]), free_blocks(&me));
        assert!(common_free_blocks(&[&me, &day(DayOrder::Unknown, &[])]).is_empty());
        assert!(common_free_blocks(&[]).is_empty());
    }

    #[test]
    fn free_together_at_lists_friends_free_in_that_period() {
        let week = |reg: &str, d: DaySchedule| WeekSchedule {
            owner: Owner::Friend { reg_no: reg.into() },
            days: vec![d],
        };
        let others = [
            week("A", mon(&[1, 2])),
            week("B", mon(&[3])),
            week("C", day(DayOrder::Unknown, &[])),
        ];
        let regs = |p: u8, wd: Weekday| -> Vec<String> {
            free_together_at(wd, PeriodNo(p), &others)
                .into_iter()
                .filter_map(|o| match o {
                    Owner::Friend { reg_no } => Some(reg_no),
                    Owner::Me => None,
                })
                .collect()
        };
        assert_eq!(regs(3, Weekday::Mon), ["A"]);
        assert_eq!(regs(5, Weekday::Mon), ["A", "B"]);
        assert_eq!(regs(1, Weekday::Mon), ["B"]);
        // No Tuesday tab in these weeks: nobody.
        assert!(regs(5, Weekday::Tue).is_empty());
    }
}
