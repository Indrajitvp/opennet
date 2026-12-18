//! Load lifecycle shared by the attendance screens (the hostel log uses it).

use super::service::AttendanceError;

/// Load lifecycle of a screen.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum LoadState {
    #[default]
    Idle,
    Loading,    // first load, nothing cached -> skeletons
    Refreshing, // cached data shown, refresh in flight
    Ready,
    Failed(AttendanceError), // nothing to show -> empty/error state
}
