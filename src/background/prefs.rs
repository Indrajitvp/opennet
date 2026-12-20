//! What the user turned on, and the schedule Android derives alarms from.
//! Device-level like the other settings: stored in `background.json`, kept on
//! sign-out.

use serde::{Deserialize, Serialize};

use super::campus::{self, Circle};

const FILE: &str = "background.json";

/// Which hostel roll call to remind about. The portal does not tell the app
/// which hostel block a student lives in, so the student picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollCall {
    /// Girls' hostels: 6:30 PM.
    Girls,
    /// Boys' hostels: 9:30 PM.
    Boys,
}

impl RollCall {
    /// Roll-call time in minutes since local midnight.
    pub fn minutes(self) -> u16 {
        match self {
            Self::Girls => 18 * 60 + 30,
            Self::Boys => 21 * 60 + 30,
        }
    }

    /// From your details (Settings → Account): hostellers by gender; none
    /// for day scholars or when gender wasn't given.
    pub fn for_student(
        residence: Option<sastrakit::Residence>,
        gender: Option<crate::features::student_details::model::Gender>,
    ) -> Option<Self> {
        use crate::features::student_details::model::Gender;
        match (residence?, gender?) {
            (sastrakit::Residence::Hosteler, Gender::Female) => Some(Self::Girls),
            (sastrakit::Residence::Hosteler, Gender::Male) => Some(Self::Boys),
            _ => None,
        }
    }

    /// "6:30 PM" / "9:30 PM".
    pub fn label(self) -> &'static str {
        match self {
            Self::Girls => "6:30 PM",
            Self::Boys => "9:30 PM",
        }
    }
}

/// Reminders go out this many minutes before roll call (plus this phone's
/// jitter, see [`BackgroundPrefs::schedule`]); the second one only if the log
/// still shows OUT (see `rollcall`).
pub const REMINDER_LEADS: [u16; 2] = [30, 10];

/// The day's attendance summary goes out at a time between 5:30 and 6:00 PM
/// that is random per phone, so phones don't all hit the portal at once.
pub const DAILY_FROM: u16 = 17 * 60 + 30;
pub const DAILY_SPREAD_MIN: u16 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
// One independent Settings switch per bool; there is no state machine here.
#[allow(clippy::struct_excessive_bools)]
pub struct BackgroundPrefs {
    /// Roll-call reminders wanted (Settings switch).
    pub rollcall_reminders: bool,
    /// The roll call they are for: derived from your details when
    /// `rollcall_reminders` is on ([`Self::resolve`]); `None` = no reminders.
    /// Stored so the background job needn't read the details.
    pub rollcall: Option<RollCall>,
    /// End-of-day attendance summary.
    pub daily_summary: bool,
    /// Exam reminders, checked in the same evening job (`exam_alerts`).
    pub exam_reminders: bool,
    /// Share your campus zone with friends while the app is closed.
    pub campus_presence: bool,
    /// Random per phone, picked once (see [`load`]): spreads the alarm times.
    pub seed: Option<u16>,
}

impl Default for BackgroundPrefs {
    fn default() -> Self {
        Self {
            rollcall_reminders: true,
            rollcall: None,
            daily_summary: true,
            exam_reminders: true,
            campus_presence: false,
            seed: None,
        }
    }
}

/// What Android schedules. Times are minutes since local midnight.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Schedule {
    /// Alarms that run the roll-call job.
    pub rollcall: Vec<u16>,
    /// Alarm that runs the evening job: the daily summary and exam reminders.
    pub daily: Option<u16>,
    /// Alarms that run the class-alert job (see `class_alerts`); each alarm
    /// hands its minute to the job.
    pub class_alerts: Vec<u16>,
    /// Campus geofence; `None` = not registered.
    pub geofence: Option<Circle>,
}

impl BackgroundPrefs {
    /// `rollcall` for a student whose details give `for_student`
    /// ([`RollCall::for_student`]), honouring the switch.
    #[must_use]
    pub fn resolve(mut self, for_student: Option<RollCall>) -> Self {
        self.rollcall = for_student.filter(|_| self.rollcall_reminders);
        self
    }

    /// The schedule for these prefs. `signed_in_friends`: the friends map can
    /// only share presence with a Google account signed in.
    ///
    /// Per-phone spread from `seed`: the summary anywhere in 5:30-6:00 PM,
    /// the first roll-call reminder 0-4 minutes earlier than 30 minutes
    /// before, the second 0-2 minutes earlier than 10 minutes before.
    pub fn schedule(self, signed_in_friends: bool) -> Schedule {
        let seed = self.seed.unwrap_or(0);
        let jitter = [seed % 5, (seed / 5) % 3];
        Schedule {
            rollcall: match self.rollcall {
                Some(r) => REMINDER_LEADS
                    .iter()
                    .zip(jitter)
                    .map(|(lead, j)| r.minutes() - lead - j)
                    .collect(),
                None => Vec::new(),
            },
            daily: (self.daily_summary || self.exam_reminders)
                .then_some(DAILY_FROM + (seed / 15) % (DAILY_SPREAD_MIN + 1)),
            geofence: (self.campus_presence && signed_in_friends).then(campus::geofence),
            class_alerts: Vec::new(),
        }
    }

    /// Whether any choice needs the notification permission.
    pub fn wants_notifications(self) -> bool {
        self.rollcall.is_some() || self.daily_summary || self.exam_reminders
    }
}

fn path() -> Option<std::path::PathBuf> {
    crate::ui::theme::prefs::data_dir().map(|d| d.join(FILE))
}

/// Stored prefs; defaults when missing or unreadable. The first load picks
/// this phone's random `seed` and saves it, so alarm times stay put.
pub fn load() -> BackgroundPrefs {
    let mut prefs: BackgroundPrefs = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if prefs.seed.is_none() {
        let mut bytes = [0u8; 2];
        if getrandom::getrandom(&mut bytes).is_ok() {
            prefs.seed = Some(u16::from_le_bytes(bytes));
            if let Err(e) = save(prefs) {
                log::warn!("background: {e}");
            }
        }
    }
    prefs
}

pub fn save(prefs: BackgroundPrefs) -> Result<(), String> {
    let path = path().ok_or("No place to store settings on this device.")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not save settings: {e}"))?;
    }
    let json = serde_json::to_string(&prefs).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("Could not save settings: {e}"))
}

/// Hands the schedule (with the stored class-alert minutes) to Android
/// (no-op elsewhere: the bridge only exists in the Android app). Android
/// keeps it across reboots and app updates.
pub fn push_schedule(prefs: BackgroundPrefs, signed_in_friends: bool) {
    let mut schedule = prefs.schedule(signed_in_friends);
    schedule.class_alerts = super::class_alerts::load().minutes;
    let Ok(json) = serde_json::to_string(&schedule) else {
        return;
    };
    // Passed as a JS string literal: serde_json quotes and escapes it.
    let arg = serde_json::to_string(&json).unwrap_or_default();
    dioxus::prelude::document::eval(&format!(
        "window.OpennetAndroid && window.OpennetAndroid.configureBackground({arg})"
    ));
}

/// Asks Android for the notification permission (Android 13+), for class
/// alerts.
pub fn request_notifications() {
    dioxus::prelude::document::eval(
        "window.OpennetAndroid && window.OpennetAndroid.requestNotifications();",
    );
}

/// Asks Android for location "Allow all the time" (fine location first),
/// for campus sharing. Does nothing once granted, or off Android.
pub fn request_background_location() {
    dioxus::prelude::document::eval(
        "window.OpennetAndroid && window.OpennetAndroid.requestBackgroundLocation && window.OpennetAndroid.requestBackgroundLocation();",
    );
}

/// Asks Android for the permissions `prefs` need: notifications (Android 13+)
/// and, for campus presence, location "all the time".
pub fn request_permissions(prefs: BackgroundPrefs) {
    let mut js = String::new();
    if prefs.wants_notifications() {
        js.push_str("window.OpennetAndroid && window.OpennetAndroid.requestNotifications();");
    }
    if prefs.campus_presence {
        js.push_str("window.OpennetAndroid && window.OpennetAndroid.requestBackgroundLocation();");
    }
    if !js.is_empty() {
        dioxus::prelude::document::eval(&js);
    }
}

/// How a developer test started, for the toast's tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStart {
    Started,
    /// Started, but something needs the user's attention.
    Warning,
    Failed,
}

/// Developer test (Settings → Developer): asks Android to run `job`
/// (`test_rollcall` / `test_daily`) now, and says how that went.
pub async fn run_test(job: &str) -> (TestStart, String) {
    if !cfg!(target_os = "android") {
        return (
            TestStart::Failed,
            "Background jobs run in the Android app. On desktop: cargo run -- --bg rollcall boys / --bg daily".into(),
        );
    }
    let Ok(arg) = serde_json::to_string(job) else {
        return (TestStart::Failed, "Bad test name.".into());
    };
    let mut eval = dioxus::prelude::document::eval(&format!(
        "const b = window.OpennetAndroid;
         if (!b || !b.runBackgroundNow) {{ dioxus.send('no_bridge'); }}
         else {{
           try {{ dioxus.send(String(b.runBackgroundNow({arg}))); }}
           catch (e) {{ dioxus.send('error: ' + e); }}
         }}"
    ));
    match tokio::time::timeout(std::time::Duration::from_secs(5), eval.recv::<String>()).await {
        Ok(Ok(answer)) => test_answer(&answer),
        Ok(Err(e)) => (TestStart::Failed, format!("Couldn't start the test: {e:?}")),
        Err(_) => (
            TestStart::Failed,
            "The app didn't answer. Try again.".into(),
        ),
    }
}

/// The Android bridge's answer to `runBackgroundNow` (MainActivity.kt), as
/// toast text.
fn test_answer(answer: &str) -> (TestStart, String) {
    const STARTED: &str = "Test started: watch the \"Test running\" notification; the result replaces it in about a minute.";
    let warn = |why: &str| (TestStart::Warning, format!("{why} Started a new test."));
    match answer {
        "ok" => (TestStart::Started, STARTED.into()),
        "ok:never_ran" => warn(
            "The last test never ran: Android held back opennet's background work. If this one also stays at \"Test running\", set opennet's battery usage to Unrestricted.",
        ),
        "ok:died" => warn("The last test stopped before finishing (Android closed it)."),
        "asking" => (
            TestStart::Warning,
            "Allow notifications for opennet, then tap the test again. No prompt? Android settings → Apps → opennet → Notifications.".into(),
        ),
        "notifications_off" => (
            TestStart::Failed,
            "Notifications are off for opennet. Turn them on in Android settings, then try again.".into(),
        ),
        "channel_off" => (
            TestStart::Failed,
            "This kind of opennet notification is turned off. Turn it on in Android settings → Notifications, then try again.".into(),
        ),
        "no_bridge" => (
            TestStart::Failed,
            "This build can't run background jobs. Install the latest test APK.".into(),
        ),
        other => match other.strip_prefix("ok:crashed:") {
            Some(panic) => warn(&format!("The last background run crashed: {panic}")),
            None => (TestStart::Failed, format!("Couldn't start the test: {other}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boys_reminders_at_nine_and_nine_twenty() {
        let prefs = BackgroundPrefs {
            rollcall: Some(RollCall::Boys),
            seed: Some(0),
            ..Default::default()
        };
        let s = prefs.schedule(false);
        assert_eq!(s.rollcall, vec![21 * 60, 21 * 60 + 20]);
        assert_eq!(s.daily, Some(DAILY_FROM));
        assert_eq!(s.geofence, None);
    }

    #[test]
    fn every_seed_stays_in_its_window() {
        for seed in 0..=u16::MAX {
            let s = BackgroundPrefs {
                rollcall: Some(RollCall::Girls),
                seed: Some(seed),
                ..Default::default()
            }
            .schedule(false);
            let daily = s.daily.unwrap();
            assert!((17 * 60 + 30..=18 * 60).contains(&daily), "{seed}: {daily}");
            let rc = RollCall::Girls.minutes();
            assert!((rc - 34..=rc - 30).contains(&s.rollcall[0]), "{seed}");
            assert!((rc - 12..=rc - 10).contains(&s.rollcall[1]), "{seed}");
        }
    }

    #[test]
    fn geofence_needs_pref_and_account() {
        let prefs = BackgroundPrefs {
            campus_presence: true,
            ..Default::default()
        };
        assert!(prefs.schedule(false).geofence.is_none());
        assert!(prefs.schedule(true).geofence.is_some());
    }

    #[test]
    fn roll_call_comes_from_details() {
        use crate::features::student_details::model::Gender;
        use sastrakit::Residence::{DayScholar, Hosteler};
        let rc = RollCall::for_student;
        assert_eq!(
            rc(Some(Hosteler), Some(Gender::Female)),
            Some(RollCall::Girls)
        );
        assert_eq!(rc(Some(Hosteler), Some(Gender::Male)), Some(RollCall::Boys));
        assert_eq!(rc(Some(DayScholar), Some(Gender::Male)), None);
        assert_eq!(rc(Some(Hosteler), Some(Gender::PreferNotToSay)), None);
        assert_eq!(rc(None, Some(Gender::Male)), None);

        let on = BackgroundPrefs::default().resolve(Some(RollCall::Boys));
        assert_eq!(on.rollcall, Some(RollCall::Boys));
        let off = BackgroundPrefs {
            rollcall_reminders: false,
            ..BackgroundPrefs::default()
        };
        assert_eq!(off.resolve(Some(RollCall::Boys)).rollcall, None);
    }

    #[test]
    fn test_answers() {
        assert_eq!(test_answer("ok").0, TestStart::Started);
        assert_eq!(test_answer("ok:never_ran").0, TestStart::Warning);
        let (tone, text) = test_answer("ok:crashed:index out of bounds");
        assert_eq!(tone, TestStart::Warning);
        assert!(text.contains("crashed: index out of bounds"));
        assert_eq!(test_answer("notifications_off").0, TestStart::Failed);
        let (tone, text) = test_answer("Android refused to schedule the job");
        assert_eq!(tone, TestStart::Failed);
        assert!(text.ends_with("Android refused to schedule the job"));
    }

    #[test]
    fn old_or_partial_files_still_load() {
        let p: BackgroundPrefs = serde_json::from_str(r#"{"rollcall":"girls"}"#).unwrap();
        assert_eq!(p.rollcall, Some(RollCall::Girls));
        assert!(p.daily_summary);
        assert!(p.exam_reminders);
    }

    #[test]
    fn evening_alarm_runs_for_either_job() {
        let only_exams = BackgroundPrefs {
            daily_summary: false,
            ..Default::default()
        };
        assert!(only_exams.schedule(false).daily.is_some());
        let neither = BackgroundPrefs {
            exam_reminders: false,
            ..only_exams
        };
        assert_eq!(neither.schedule(false).daily, None);
    }
}
