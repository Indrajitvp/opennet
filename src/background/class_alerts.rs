//! Class alerts: a notification before the classes the student picked
//! (Timetable → bell button), on the days they picked, a chosen number of
//! minutes before the class starts, with their own message.
//!
//! How it runs: [`fire_minutes`] turns the alerts into the minutes of the day
//! Android should wake at (stored with the alerts and sent in the schedule).
//! At each one, the `class_alert` job asks [`due`] which alerts fire for
//! today's real schedule, so holidays, cancelled days and swapped day orders
//! from the academic calendar are honoured: a day without classes, or with an
//! unknown order, stays quiet.
//!
//! Device-level like the other background settings: `class-alerts.json`,
//! kept on sign-out. Course codes that are not in the timetable (a new
//! semester) simply never fire.

use serde::{Deserialize, Serialize};

use super::notice::{Channel, Notice, CLASS_ALERT_ID};
use crate::features::timetable::logic::{format_clock, weekday_short};
use crate::features::timetable::model::{
    ClockTime, DayOrder, ResolvedSlot, SlotKind, Weekday, TEACHING_DAYS,
};

const FILE: &str = "class-alerts.json";

/// Android keeps at most this many class-alert alarms (one per minute of the
/// day); extra minutes are dropped, latest first.
pub const MAX_ALARMS: usize = 24;

/// Lead times offered in the editor, in minutes before the class.
pub const LEADS: [u16; 6] = [0, 5, 10, 15, 30, 60];

/// A late alarm still posts until this many minutes after the class started.
const GRACE_MIN: u16 = 5;

/// Longest message kept (characters).
pub const MESSAGE_MAX: usize = 120;

/// One alert: before `code`'s classes on `days`, `lead_min` minutes early.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassAlert {
    /// Stable per alert (notification id, list key).
    pub id: u32,
    /// Course code as the timetable shows it.
    pub code: String,
    /// Course name when the alert was saved (shown in the list and the
    /// notification).
    pub name: String,
    /// Timetable days, as indexes into `TEACHING_DAYS` (0 = Monday).
    pub days: Vec<u8>,
    pub lead_min: u16,
    /// The student's note, shown in the notification ("Attendance is low").
    pub message: String,
    pub on: bool,
}

impl ClassAlert {
    pub fn weekdays(&self) -> Vec<Weekday> {
        self.days
            .iter()
            .filter_map(|&i| TEACHING_DAYS.get(usize::from(i)).copied())
            .collect()
    }

    fn on_day(&self, day: Weekday) -> bool {
        self.days.contains(&day_index(day))
    }
}

/// The stored alerts and the alarm minutes derived from them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassAlerts {
    pub alerts: Vec<ClassAlert>,
    /// Minutes since midnight Android wakes at ([`fire_minutes`]).
    pub minutes: Vec<u16>,
}

impl ClassAlerts {
    /// Recomputes `minutes` from `week`; true when they changed.
    pub fn refresh_minutes(&mut self, week: &[(Weekday, Vec<ResolvedSlot>)]) -> bool {
        let next = fire_minutes(&self.alerts, week);
        let changed = next != self.minutes;
        self.minutes = next;
        changed
    }

    /// An id no alert uses yet.
    pub fn next_id(&self) -> u32 {
        self.alerts.iter().map(|a| a.id).max().map_or(1, |m| m + 1)
    }
}

/// `TEACHING_DAYS` index of a teaching day (Sunday maps past the end).
pub fn day_index(day: Weekday) -> u8 {
    TEACHING_DAYS
        .iter()
        .position(|&d| d == day)
        .and_then(|i| u8::try_from(i).ok())
        .unwrap_or(u8::MAX)
}

/// Where each class of `code` starts in a day: (start, room). Back-to-back
/// periods of the same course (a lab) count once.
pub fn class_starts(slots: &[ResolvedSlot], code: &str) -> Vec<(ClockTime, Option<String>)> {
    let is_code =
        |slot: &ResolvedSlot| matches!(&slot.kind, SlotKind::Class(c) if c.course.code == code);
    slots
        .iter()
        .enumerate()
        .filter(|(i, slot)| is_code(slot) && (*i == 0 || !is_code(&slots[i - 1])))
        .map(|(_, slot)| {
            let room = match &slot.kind {
                SlotKind::Class(c) => c.room.clone(),
                _ => None,
            };
            (slot.period.start, room)
        })
        .collect()
}

/// A course the editor can offer: where it meets in the week.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CourseChoice {
    pub code: String,
    pub name: String,
    /// Each day it meets, with its first start that day.
    pub meets: Vec<(Weekday, ClockTime)>,
}

/// Every course in the weekly timetable, in order of its first class in the
/// week.
pub fn course_choices(week: &[(Weekday, Vec<ResolvedSlot>)]) -> Vec<CourseChoice> {
    let mut out: Vec<CourseChoice> = Vec::new();
    for (day, slots) in week {
        for slot in slots {
            let SlotKind::Class(info) = &slot.kind else {
                continue;
            };
            let course = &info.course;
            let idx = if let Some(i) = out.iter().position(|c| c.code == course.code) {
                i
            } else {
                let name = if course.name.trim().is_empty() {
                    course.code.clone()
                } else {
                    course.name.clone()
                };
                out.push(CourseChoice {
                    code: course.code.clone(),
                    name,
                    meets: Vec::new(),
                });
                out.len() - 1
            };
            let meets = &mut out[idx].meets;
            if !meets.iter().any(|(d, _)| d == day) {
                meets.push((*day, slot.period.start));
            }
        }
    }
    out
}

/// The alarm minutes for `alerts` over the weekly timetable `week` (one entry
/// per teaching day, as the timetable runs it): every switched-on alert's
/// class starts on its days, minus its lead. Sorted, without repeats, at most
/// [`MAX_ALARMS`].
pub fn fire_minutes(alerts: &[ClassAlert], week: &[(Weekday, Vec<ResolvedSlot>)]) -> Vec<u16> {
    let mut out: Vec<u16> = alerts
        .iter()
        .filter(|a| a.on)
        .flat_map(|a| {
            week.iter()
                .filter(|(day, _)| a.on_day(*day))
                .flat_map(|(_, slots)| class_starts(slots, &a.code))
                .map(|(start, _)| start.0.saturating_sub(a.lead_min))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out.truncate(MAX_ALARMS);
    out
}

/// Notifications for the alarm at `minute`, given today's real `order` and
/// `slots`; `now` is the time the job runs (an alarm can be late). Quiet on
/// days without classes or with an unknown order.
pub fn due(
    alerts: &[ClassAlert],
    order: &DayOrder,
    slots: &[ResolvedSlot],
    minute: u16,
    now: u16,
) -> Vec<Notice> {
    let DayOrder::Follows(runs_as) = order else {
        return Vec::new();
    };
    alerts
        .iter()
        .filter(|a| a.on && a.on_day(*runs_as))
        .flat_map(|a| {
            class_starts(slots, &a.code)
                .into_iter()
                .filter(move |(start, _)| start.0.saturating_sub(a.lead_min) == minute)
                .filter(move |(start, _)| now <= start.0 + GRACE_MIN)
                .map(move |(start, room)| notice(a, start, room.as_deref()))
        })
        .collect()
}

/// "Maths in 10 min" / "Maths starts now"; the message, then "8:45 AM · Room 204".
pub fn notice(alert: &ClassAlert, start: ClockTime, room: Option<&str>) -> Notice {
    let title = match alert.lead_min {
        0 => format!("{} starts now", alert.name),
        n => format!("{} in {}", alert.name, lead_text(n)),
    };
    let when = match room {
        Some(r) if !r.trim().is_empty() => format!("{} · {}", format_clock(start), r.trim()),
        _ => format_clock(start),
    };
    let message = alert.message.trim();
    let body = if message.is_empty() {
        when
    } else {
        format!("{message}\n{when}")
    };
    Notice {
        id: CLASS_ALERT_ID + i32::try_from(alert.id % 100).unwrap_or(0),
        channel: Channel::Classes,
        title,
        body,
    }
}

/// "10 min", "1 hour".
pub fn lead_text(min: u16) -> String {
    match min {
        60 => "1 hour".into(),
        n if n % 60 == 0 => format!("{} hours", n / 60),
        n => format!("{n} min"),
    }
}

/// The editor's chip label for a lead: "At start", "10 min", "1 hour".
pub fn lead_label(min: u16) -> String {
    if min == 0 {
        "At start".into()
    } else {
        lead_text(min)
    }
}

/// "Mon, Wed · 10 min before" for the list.
pub fn summary(alert: &ClassAlert) -> String {
    let days: Vec<&str> = alert.weekdays().into_iter().map(weekday_short).collect();
    let days = if days.len() == TEACHING_DAYS.len() - 1 && !alert.on_day(Weekday::Sat) {
        "Weekdays".to_owned()
    } else {
        days.join(", ")
    };
    let when = match alert.lead_min {
        0 => "at the start".to_owned(),
        n => format!("{} before", lead_text(n)),
    };
    format!("{days} · {when}")
}

/// Trims and caps a message.
pub fn tidy_message(text: &str) -> String {
    text.trim().chars().take(MESSAGE_MAX).collect()
}

fn path() -> Option<std::path::PathBuf> {
    crate::ui::theme::prefs::data_dir().map(|d| d.join(FILE))
}

/// Stored alerts; none when missing or unreadable.
pub fn load() -> ClassAlerts {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(alerts: &ClassAlerts) -> Result<(), String> {
    let path = path().ok_or("No place to store alerts on this device.")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not save alerts: {e}"))?;
    }
    let json = serde_json::to_string(alerts).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("Could not save alerts: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::timetable::model::{
        ClassInfo, Course, NoClassReason, PeriodNo, PeriodSlot, SlotSource,
    };

    fn class(no: u8, start: u16, code: &str) -> ResolvedSlot {
        ResolvedSlot {
            period: PeriodSlot {
                no: PeriodNo(no),
                start: ClockTime(start),
                end: ClockTime(start + 50),
            },
            kind: SlotKind::Class(ClassInfo {
                course: Course {
                    code: code.into(),
                    name: format!("{code} name"),
                    ..Course::default()
                },
                room: Some("VKJ 204".into()),
                faculty: None,
                is_lab: false,
                note: None,
                color_index: 0,
                source: SlotSource::Portal,
            }),
        }
    }

    fn free(no: u8, start: u16) -> ResolvedSlot {
        ResolvedSlot {
            period: PeriodSlot {
                no: PeriodNo(no),
                start: ClockTime(start),
                end: ClockTime(start + 50),
            },
            kind: SlotKind::Free,
        }
    }

    const P1: u16 = 8 * 60 + 45;
    const P2: u16 = 9 * 60 + 45;
    const P3: u16 = 10 * 60 + 45;

    fn week() -> Vec<(Weekday, Vec<ResolvedSlot>)> {
        vec![
            // Monday: maths first hour, a two-hour lab after.
            (
                Weekday::Mon,
                vec![
                    class(1, P1, "MA101"),
                    class(2, P2, "CS1L"),
                    class(3, P3, "CS1L"),
                ],
            ),
            (Weekday::Tue, vec![free(1, P1), class(2, P2, "MA101")]),
        ]
    }

    fn alert(code: &str, days: &[Weekday], lead: u16) -> ClassAlert {
        ClassAlert {
            id: 1,
            code: code.into(),
            name: "Maths".into(),
            days: days.iter().map(|&d| day_index(d)).collect(),
            lead_min: lead,
            message: String::new(),
            on: true,
        }
    }

    #[test]
    fn a_lab_block_starts_once() {
        let (_, mon) = &week()[0];
        let starts = class_starts(mon, "CS1L");
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].0, ClockTime(P2));
    }

    #[test]
    fn minutes_follow_the_picked_days_and_lead() {
        let a = alert("MA101", &[Weekday::Mon, Weekday::Tue], 10);
        assert_eq!(
            fire_minutes(std::slice::from_ref(&a), &week()),
            vec![P1 - 10, P2 - 10]
        );
        let mon_only = alert("MA101", &[Weekday::Mon], 10);
        assert_eq!(fire_minutes(&[mon_only], &week()), vec![P1 - 10]);
        let off = ClassAlert { on: false, ..a };
        assert_eq!(fire_minutes(&[off], &week()), Vec::<u16>::new());
    }

    #[test]
    fn fires_only_at_its_minute_on_a_class_day() {
        let a = alert("MA101", &[Weekday::Mon], 10);
        let (_, mon) = &week()[0];
        let monday = DayOrder::Follows(Weekday::Mon);
        let fired = |order: &DayOrder, minute: u16, now: u16| {
            due(std::slice::from_ref(&a), order, mon, minute, now).len()
        };
        assert_eq!(fired(&monday, P1 - 10, P1 - 10), 1);
        // Another alarm's minute.
        assert_eq!(fired(&monday, P2 - 10, P2 - 10), 0);
        // Holiday, or an unknown Saturday: quiet.
        let holiday = DayOrder::NoClasses(NoClassReason::Holiday("Pongal".into()));
        assert_eq!(fired(&holiday, P1 - 10, P1 - 10), 0);
        assert_eq!(fired(&DayOrder::Unknown, P1 - 10, P1 - 10), 0);
        // A late alarm still counts just after the start, not well into it.
        assert_eq!(fired(&monday, P1 - 10, P1 + 5), 1);
        assert_eq!(fired(&monday, P1 - 10, P1 + 20), 0);
    }

    #[test]
    fn a_saturday_running_mondays_order_counts_as_monday() {
        let a = alert("MA101", &[Weekday::Mon], 0);
        let (_, mon) = &week()[0];
        let swapped = DayOrder::Follows(Weekday::Mon);
        let n = due(&[a], &swapped, mon, P1, P1);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].title, "Maths starts now");
    }

    #[test]
    fn notice_reads_naturally() {
        let mut a = alert("MA101", &[Weekday::Mon], 10);
        a.message = "  Attendance is at 72%, don't skip ".into();
        let n = notice(&a, ClockTime(P1), Some("VKJ 204"));
        assert_eq!(n.title, "Maths in 10 min");
        assert_eq!(
            n.body,
            "Attendance is at 72%, don't skip\n8:45 AM · VKJ 204"
        );
        assert_eq!(n.channel, Channel::Classes);
        a.message.clear();
        a.lead_min = 60;
        let n = notice(&a, ClockTime(P1), None);
        assert_eq!(
            (n.title.as_str(), n.body.as_str()),
            ("Maths in 1 hour", "8:45 AM")
        );
    }

    #[test]
    fn choices_list_each_course_and_its_days() {
        let c = course_choices(&week());
        let codes: Vec<_> = c.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, ["MA101", "CS1L"]);
        assert_eq!(
            c[0].meets,
            vec![(Weekday::Mon, ClockTime(P1)), (Weekday::Tue, ClockTime(P2))]
        );
        assert_eq!(c[1].meets, vec![(Weekday::Mon, ClockTime(P2))]);
    }

    #[test]
    fn summary_line() {
        let a = alert("MA101", &[Weekday::Mon, Weekday::Wed], 10);
        assert_eq!(summary(&a), "Mon, Wed · 10 min before");
        let weekdays = alert(
            "MA101",
            &[
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
            ],
            0,
        );
        assert_eq!(summary(&weekdays), "Weekdays · at the start");
    }

    #[test]
    fn old_or_partial_files_still_load() {
        let a: ClassAlerts = serde_json::from_str(r#"{"alerts":[]}"#).unwrap();
        assert_eq!(a.minutes, Vec::<u16>::new());
        assert_eq!(a.next_id(), 1);
    }
}
