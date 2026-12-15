//! Exam schedule UI: countdown hero, Upcoming/Past tabs and a date timeline.
//! Components read `state::use_exam_schedule()` instead of prop-drilling.

pub mod banners; // stale / session-expired notices
pub mod cells; // kind tone, venue text, countdown badge
pub mod date_sheet; // set the date of an exam announced by circular
pub mod hero; // "Next exam · 8 days" countdown card
pub mod screen; // ExamScheduleScreen
pub mod timeline; // date blocks with exam cards
pub mod toolbar; // Upcoming / Past tabs

pub use screen::ExamScheduleScreen;
