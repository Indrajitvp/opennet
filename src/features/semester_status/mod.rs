//! Semester changeover: notices when a semester's teaching is over but the
//! portal hasn't published the next one yet.
//!
//! A semester counts as finished the day after its first end-semester exam
//! (from the exam schedule). Without dated end-sem exams, it is the day after
//! the last instructional day in the academic calendar. The finished semester
//! number is remembered per student, so it holds even after the portal clears
//! the exam schedule.
//!
//! The Courses, Attendance and Timetable screens show a notice while their
//! data still belongs to the finished semester. The notice gives the next
//! semester's start date from the academic calendar.
//!
//! Layering: `logic` (pure, `today` passed in) <- `service` (sastrakit reads,
//! calendar cache, remembered semester) <- `ui` (the notice banner).

pub mod logic;
pub mod service;
pub mod ui;

pub use logic::{SemesterStatus, Subject};
pub use ui::SemesterNotice;
