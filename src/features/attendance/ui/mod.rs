//! Attendance tab UI, built from `crate::ui` design-system pieces. The
//! screen holds the signals and passes data down as props.

pub mod absence_reason_sheet; // why an hour was missed (tag or own words)
pub mod absent_dates_sheet; // per-course absent hours, each can be marked OD
pub mod banners; // stale-data / error / "numbers include your ODs" notices
pub mod bunk_card; // overall semester bunk plan
pub mod course_budgets; // per-course semester bunk budgets
pub mod course_detail; // present / absent / left sheet for one course
pub mod course_list; // course-wise list
pub mod course_row; // one course, expandable
pub mod daily_hours_sheet; // edit hours per weekday
pub mod day_card; // one day of the hour-wise list
pub mod day_list; // hour-wise list
pub mod hour_chip; // one hour cell
pub mod lab_day_picker; // choose the lab day for a multi-day lab
pub mod recalibrate_sheet; // +/- working-day corrections per weekday
pub mod screen; // AttendanceScreen
pub mod semester_progress_bar; // timeline with CIA / event markers
pub mod summary_card; // headline percentage card
pub mod view_mode_toggle; // Course-wise | Hour-wise

pub use screen::AttendanceScreen;
