//! Bunk-planner types. Calendar days, day orders, timetable entries and lab
//! day preferences come from `crate::features::timetable::model`.

pub use crate::features::timetable::model::{CalendarDay, DayOrder, LabDayPreference, RawEntry};

use crate::features::attendance::model::{LocalDate, PerWeekday, Weekday};

/// Exam markers parsed from `NoClassReason::Exams(label)`; used for semester
/// bounds and progress markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExamKind {
    Cia1,
    Cia2,
    Cia3,
    EndSemester,
    Other,
}

/// First and last instructional day of the current semester.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SemesterBounds {
    pub start: LocalDate,
    pub end: LocalDate,
}

/// Working days in a date range, real weekdays and Saturdays that follow a
/// weekday's order counted separately (UI shows both; math uses the sum).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkingDays {
    pub weekdays: PerWeekday<u32>,
    pub saturdays_following: PerWeekday<u32>,
}

/// Courses that share the same slot(s) (alternate weeks / batches), found
/// with union-find over slots holding more than one course.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RotationGroup {
    pub courses: Vec<String>,           // normalised codes
    pub slots_per_day: PerWeekday<u32>, // shared slots per weekday
}

/// Per-course weekly periods, rotation slots excluded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeeklyPeriods {
    pub course_code: String,
    pub per_day: PerWeekday<u32>,
}

/// Signed per-weekday correction to the calendar's counts (unplanned holidays,
/// extra working days). Scoped to one semester.
pub type WorkingDayCorrection = PerWeekday<i32>;

/// Hours per weekday for the overall plan (default: from the timetable).
pub type DailyHours = PerWeekday<u32>;

/// Overall (all courses) semester bunk plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverallBunkPlan {
    pub semester_hours: u32, // planned teaching hours this semester
    pub max_bunkable: u32,   // semester_hours - ceil(semester_hours * t / 100)
    pub used: u32,           // absent hours so far
    pub remaining: u32,      // max(0, max_bunkable - used)
    pub over_by: u32,        // max(0, used - max_bunkable)
    pub projected_if_attend_all: Option<f32>,
    pub projected_if_use_all: Option<f32>,
}

/// Why a course has no plan.
#[derive(Clone, Debug, PartialEq)]
pub enum CoursePlanGap {
    NoCalendar,                            // calendar source empty
    NotInTimetable,                        // code absent from timetable
    NeedsLabDay { options: Vec<Weekday> }, // multi-day lab without a preference
}

/// Per-course semester bunk plan.
#[derive(Clone, Debug, PartialEq)]
pub struct CourseBunkPlan {
    pub course_code: String,
    pub semester_periods: u32, // own slots + share of rotation slots
    pub max_bunkable: u32,
    pub used: u32,
    pub remaining: u32,
    pub over_by: u32,
    pub gap: Option<CoursePlanGap>, // Some -> render a set-up row instead of numbers
}

/// What the per-course plans need from the timetable: its entries with lab
/// day picks applied, and the labs still waiting for a pick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CourseInputs {
    pub entries: Vec<RawEntry>,
    pub labs_needing_day: Vec<(String, Vec<Weekday>)>,
}

/// Everything the overall plan needs from the calendar and timetable, computed
/// once per visit; daily hours and corrections are applied on top (live).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlannerInputs {
    pub bounds: SemesterBounds,
    /// Working days over the whole semester.
    pub working: WorkingDays,
    /// Working days from the start up to today (clamped to the semester).
    pub working_done: WorkingDays,
    /// Daily hours derived from the saved timetable.
    pub timetable_hours: DailyHours,
}
