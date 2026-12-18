//! Plain data types for the timetable. No IO, no Dioxus, no clock access.
//!
//! Conventions: periods are 1-based (`PeriodNo(1)` = first hour), matching
//! the portal and attendance "hour" numbers. Times are minutes since local
//! midnight. Dates are local calendar dates.

mod calendar;
mod derived;
mod edits;
mod schedule;
mod source;
mod time;

pub use calendar::{CalendarDay, DayOrder, NoClassReason};
pub use derived::{FreeBlock, LabChoice, NowStatus, UpcomingClass, ViewMode};
pub use edits::{LabDayPreference, SlotOverride, SlotOverrideKind, UserEdits};
pub use schedule::{ClassInfo, DaySchedule, ResolvedSlot, SlotKind, SlotSource, WeekSchedule};
pub use source::{Course, Owner, RawEntry, Timetable};
pub use time::{
    BellSchedule, ClockTime, LocalDate, LocalDateTime, PeriodNo, PeriodSlot, Weekday, TEACHING_DAYS,
};
