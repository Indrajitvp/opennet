//! Attendance tab UI. Built from `crate::ui` design-system pieces; every
//! component reads `state::use_attendance()` instead of prop-drilling.

pub mod absence_reason_sheet; // tag / custom reason for one absent hour
pub mod absent_dates_sheet; // per-course absent dates grouped by day
pub mod action_menu; // floating menu: Mark OD, Mark absent, Absent-only, Include overrides
pub mod banners; // stale-data / error / "numbers include your ODs" notices
pub mod bunk_card; // overall semester bunk plan
pub mod course_budgets; // per-course semester bunk budgets
pub mod course_list; // course-wise list
pub mod course_row; // one course, expandable
pub mod course_streak_detail; // streak detail sheet for one course
pub mod daily_hours_sheet; // edit hours per weekday
pub mod day_card; // one day of the hour-wise list
pub mod day_list; // hour-wise list
pub mod hour_chip; // one hour cell (tap in edit modes)
pub mod lab_day_picker; // choose the lab day for a multi-day lab
pub mod recalibrate_sheet; // +/- working-day corrections per weekday
pub mod screen; // AttendanceScreen
pub mod semester_progress_bar; // timeline with CIA / event markers
pub mod summary_card; // headline percentage card
pub mod view_mode_toggle; // Course-wise | Hour-wise

pub use screen::AttendanceScreen;
