//! Work that runs while the app is closed (Android only): hostel roll-call
//! reminders, the end-of-day attendance summary, exam reminders, class alerts
//! and campus presence for the friends map.
//!
//! Android owns the timing (alarms, the campus geofence, location updates; see
//! `android/MainActivity.kt`), Rust owns the decisions. The app sends the
//! schedule through the `OpennetAndroid` bridge ([`prefs::push_schedule`]);
//! when an alarm or a location update fires, Android runs a job in a separate
//! `:bg` process and calls into Rust through JNI (`android` module), which
//! syncs what it needs with sastrakit and answers with the notifications to
//! show ([`notice::Notice`]).
//!
//! - [`prefs`]: the user's choices and the schedule derived from them.
//! - [`rollcall`], [`daily`], [`exam_alerts`], [`class_alerts`], [`campus`]: pure decisions,
//!   unit-tested.
//! - [`jobs`]: the IO around them (sastrakit sync, Supabase presence).
//! - `preview` (desktop): `cargo run -- --bg ...` runs a job against your
//!   desktop account and prints what the phone would show.

pub mod campus;
pub mod campus_health;
pub mod class_alerts;
pub mod daily;
pub mod exam_alerts;
pub mod jobs;
pub mod notice;
pub mod prefs;
pub mod rollcall;
#[cfg(all(not(feature = "farewell"), any(target_os = "android", test)))]
mod widgets;

#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "android"))]
pub mod preview;

/// Request a fresh local read. An account change also clears all visible
/// widget rows before any queued read can finish.
pub fn refresh_widgets(clear: bool) {
    if cfg!(all(target_os = "android", not(feature = "farewell"))) {
        dioxus::prelude::document::eval(&format!(
            "window.OpennetAndroid?.refreshWidgets?.({clear})"
        ));
    }
}
