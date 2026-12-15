//! Reactive state for the attendance screen, provided once via context and
//! read by every section. Derived values are memos over pure `logic` calls.

use dioxus::prelude::*;

use super::bunk_planner::model::{CourseBunkPlan, OverallBunkPlan};
use super::model::{AttendanceSnapshot, CourseView, EditMode, Summary, Target, ViewMode};
use super::overrides::model::OverrideStore;
use super::service::AttendanceError;

/// Load lifecycle of the screen.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum LoadState {
    #[default]
    Idle,
    Loading,    // first load, nothing cached -> skeletons
    Refreshing, // cached data shown, refresh in flight
    Ready,
    Failed(AttendanceError), // nothing to show -> empty/error state
}

/// Source signals; one instance per app, created by `use_attendance_provider`.
#[derive(Clone, Copy)]
pub struct AttendanceState {
    pub snapshot: Signal<AttendanceSnapshot>,
    pub load: Signal<LoadState>,
    pub stale_error: Signal<Option<AttendanceError>>, // refresh failed but cache shown
    pub target: Signal<Target>,
    pub view_mode: Signal<ViewMode>,
    pub edit_mode: Signal<EditMode>,
    pub show_overrides: Signal<bool>, // "OD preview": include OD/manual absents in numbers
    pub overrides: Signal<OverrideStore>,
}

/// Derived, read-only values (memos).
#[derive(Clone, Copy)]
pub struct AttendanceDerived {
    pub courses: Memo<Vec<CourseView>>, // adjusted or raw depending on show_overrides
    pub summary: Memo<Summary>,         // logic::summarize_courses
    pub overall_plan: Memo<Option<OverallBunkPlan>>, // None until calendar + timetable exist
    pub course_plans: Memo<Vec<CourseBunkPlan>>,
}

/// Creates signals, loads cache + settings, and provides both structs via context.
pub fn use_attendance_provider() -> (AttendanceState, AttendanceDerived) {
    todo!()
}

/// Reads the provided state from context.
pub fn use_attendance() -> (AttendanceState, AttendanceDerived) {
    todo!()
}

/// Pull-to-refresh / app-foreground refresh: fetch, merge, cache; keeps old data on failure.
pub async fn refresh(state: AttendanceState) {
    todo!()
}
