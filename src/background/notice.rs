//! A notification for Android to post, as JSON.

use serde::Serialize;

/// Android notification channel. Users can mute each one in system settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Hostel roll call (high importance: heads-up).
    Rollcall,
    /// End-of-day attendance summary.
    Attendance,
    /// Class alerts the student set up (high importance: heads-up).
    Classes,
    /// Exam reminders: the evening before and three days ahead.
    Exams,
}

/// One notification. `id` is stable per kind, so a newer one replaces the older.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub id: i32,
    pub channel: Channel,
    pub title: String,
    pub body: String,
}

/// Notification ids, one per kind.
pub const ROLLCALL_ID: i32 = 1001;
pub const DAILY_ID: i32 = 1002;
/// Developer tests (Settings → Developer) use their own id.
pub const TEST_ID: i32 = 1003;
/// Class alerts: this plus the alert's id (mod 100), one per alert.
pub const CLASS_ALERT_ID: i32 = 1100;
/// Exam reminders (`exam_alerts`).
pub const EXAM_ID: i32 = 1200;
