//! Exam schedule: a single clean table of the student's exams with grouping,
//! sorting, today/next highlight and a days-remaining countdown.
//!
//! Layering: `model` (plain data) <- `logic` (pure, `today` passed in)
//! <- `service` (reads sastrakit, subscribes to its updates)
//! <- `state` (Dioxus signals + memos) <- `ui` (components only).
//! Per user spec: fetching, persistence and refresh priority belong to
//! sastrakit; this feature never fetches on its own.

pub mod custom; // dates the student sets for exams announced by circular
pub mod logic;
pub mod model;
pub mod service;
pub mod state;
pub mod ui;

pub use state::use_exam_hint; // home "Today" tile: exam today / next exam
pub use ui::ExamScheduleScreen;
