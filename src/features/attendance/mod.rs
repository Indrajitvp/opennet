//! Attendance feature: course-wise and hour-wise attendance, bunk planning,
//! OD / manual-absent overrides, semester progress and hostel
//! attendance.
//!
//! Layering: `model` (plain data) <- `logic` (pure math, no IO, no UI)
//! <- `service` (sastrakit + local storage IO) <- `state` (signals) <- `ui`.

pub mod logic; // pure attendance math (percentages, bunks, recovery, summaries)
pub mod model; // domain types layered on top of sastrakit's AttendanceRecord
pub mod service; // fetch from sastrakit, cache, load/save local settings
pub mod state; // reactive screen state shared through Dioxus context
pub mod ui; // screen + sections

pub mod bunk_planner; // semester-wide bunk budget from academic calendar + timetable
pub mod hostel; // hostel check-in log (separate screen under Home)
pub mod overrides; // user-entered OD marks, manual absents and absence reasons
pub mod semester_progress; // smart-card progress bar with CIA / fest markers
