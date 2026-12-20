//! Settings → Check campus sharing: is the background campus sharing able to
//! work right now, and if not, why and what fixes it.
//!
//! Android reports the live state (permissions, location switch, Play
//! services, battery) and what the geofence last did (`campusStatus` in
//! MainActivity.kt); the background job's own files add what was last sent.
//! [`diagnose`] turns that into a checklist. Pure, so it is unit-tested.

use serde::Deserialize;

/// Android's answer to `OpennetAndroid.campusStatus()`. Times are Unix ms;
/// missing fields (an older app) read as "no / never".
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)] // one flag per Android check
pub struct AndroidStatus {
    pub now: i64,
    pub sdk: u32,
    pub fine: bool,
    pub coarse: bool,
    pub background: bool,
    pub location_on: bool,
    pub play_services: bool,
    pub battery_unrestricted: bool,
    pub background_restricted: bool,
    /// The schedule asks for a geofence (sharing on and signed in).
    pub configured: bool,
    /// Registered, and no error since.
    pub watching: bool,
    pub registered_at: i64,
    pub error: String,
    pub error_at: i64,
    /// "enter" / "exit" / "" (none yet).
    pub transition: String,
    pub transition_at: i64,
    /// Location updates running (on campus).
    pub updates: bool,
    pub fix_at: i64,
    pub fix_accuracy: f64,
    pub fix_inside: bool,
    /// Set when the bridge itself failed.
    pub bridge_error: Option<String>,
}

/// How one check came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Info,
    Warn,
    Fail,
}

/// A button that fixes a failed check (`OpennetAndroid.campusAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    AppSettings,
    LocationSettings,
    BatterySettings,
    AskLocation,
    Retry,
}

impl Action {
    /// Name the Kotlin bridge takes.
    pub fn bridge_name(self) -> &'static str {
        match self {
            Self::AppSettings => "app_settings",
            Self::LocationSettings => "location_settings",
            Self::BatterySettings => "battery_settings",
            Self::AskLocation => "ask",
            Self::Retry => "retry",
        }
    }

    /// Button text.
    pub fn label(self) -> &'static str {
        match self {
            Self::AppSettings | Self::LocationSettings | Self::BatterySettings => "Open settings",
            Self::AskLocation => "Allow",
            Self::Retry => "Retry now",
        }
    }
}

/// One line of the checklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub title: String,
    pub detail: String,
    pub level: Level,
    pub action: Option<Action>,
}

/// The whole checklist with a one-line verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub level: Level,
    pub summary: String,
    pub checks: Vec<Check>,
}

fn check(title: &str, detail: impl Into<String>, level: Level, action: Option<Action>) -> Check {
    Check {
        title: title.into(),
        detail: detail.into(),
        level,
        action,
    }
}

/// "just now" / "12 min ago" / "3 h ago" / "2 days ago".
pub fn ago(then_ms: i64, now_ms: i64) -> String {
    let mins = (now_ms - then_ms).max(0) / 60_000;
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        60..=2879 => format!("{} h ago", mins / 60),
        _ => format!("{} days ago", mins / 1440),
    }
}

/// The checklist. `last_sent` / `last_error` come from the background job's
/// files (Unix seconds).
pub fn diagnose(
    s: &AndroidStatus,
    last_sent: Option<&(Option<String>, i64)>,
    last_error: Option<&(String, i64)>,
) -> Report {
    if let Some(e) = &s.bridge_error {
        let detail = format!("Couldn't read the status: {e}");
        return finish(vec![check("Android", detail, Level::Fail, None)]);
    }
    if !s.configured {
        return finish(vec![check(
            "Campus sharing",
            "Off: turn on \"Share my building on campus\" and sign in with Google.",
            Level::Fail,
            None,
        )]);
    }
    let mut checks = permission_checks(s);
    checks.extend(phone_checks(s));
    checks.extend(geofence_checks(s));
    checks.extend(share_check(s.now, last_sent, last_error));
    finish(checks)
}

/// Precise location and "Allow all the time".
fn permission_checks(s: &AndroidStatus) -> Vec<Check> {
    use Level::{Fail, Ok};
    let precise = if s.fine {
        check("Precise location", "Allowed", Ok, None)
    } else if s.coarse {
        check(
            "Precise location",
            "Only approximate location is allowed. Turn on \"Use precise location\".",
            Fail,
            Some(Action::AppSettings),
        )
    } else {
        check(
            "Precise location",
            "Not allowed",
            Fail,
            Some(Action::AskLocation),
        )
    };
    let background = if s.background {
        check("Location all the time", "Allowed", Ok, None)
    } else {
        check(
            "Location all the time",
            "Needed to share while opennet is closed. Choose \"Allow all the time\".",
            Fail,
            Some(Action::AskLocation),
        )
    };
    vec![precise, background]
}

/// The location switch, Play services, background and battery limits.
fn phone_checks(s: &AndroidStatus) -> Vec<Check> {
    use Level::{Fail, Ok, Warn};
    let mut checks = vec![if s.location_on {
        check("Phone location", "On", Ok, None)
    } else {
        check(
            "Phone location",
            "Off. Android stops the campus geofence until it is back on.",
            Fail,
            Some(Action::LocationSettings),
        )
    }];
    if !s.play_services {
        checks.push(check(
            "Google Play services",
            "Not available. The campus geofence needs it.",
            Fail,
            None,
        ));
    }
    if s.background_restricted {
        checks.push(check(
            "Background activity",
            "Restricted for opennet, so nothing runs while it is closed. Allow background usage.",
            Fail,
            Some(Action::AppSettings),
        ));
    }
    checks.push(if s.battery_unrestricted {
        check("Battery", "Unrestricted", Ok, None)
    } else {
        check(
            "Battery",
            "Optimised: Android may delay campus updates. Set opennet to Unrestricted for the most reliable sharing.",
            Warn,
            Some(Action::BatterySettings),
        )
    });
    checks
}

/// The geofence, where Android thinks you are, and the last fix.
fn geofence_checks(s: &AndroidStatus) -> Vec<Check> {
    use Level::{Fail, Info, Ok, Warn};
    let now = s.now;
    let fence = if s.watching {
        let detail = format!("Watching since {}", ago(s.registered_at, now));
        check("Campus geofence", detail, Ok, None)
    } else if s.error.is_empty() {
        check(
            "Campus geofence",
            "Not registered yet.",
            Warn,
            Some(Action::Retry),
        )
    } else {
        let detail = format!(
            "Not watching: {} ({}). Retries every 15 minutes.",
            s.error,
            ago(s.error_at, now)
        );
        check("Campus geofence", detail, Fail, Some(Action::Retry))
    };
    let place = match (s.transition.as_str(), s.updates) {
        ("enter", true) => {
            let detail = format!(
                "On campus since {}. Location is checked about every 5 minutes.",
                ago(s.transition_at, now)
            );
            check("Where", detail, Info, None)
        }
        ("enter", false) => check(
            "Where",
            "Entered campus, but location updates aren't running. Retry to restart them.",
            Warn,
            Some(Action::Retry),
        ),
        ("exit", _) => {
            let detail = format!("Off campus since {}.", ago(s.transition_at, now));
            check("Where", detail, Info, None)
        }
        _ => check(
            "Where",
            "No campus entry seen yet. It starts when you reach campus.",
            Info,
            None,
        ),
    };
    let mut checks = vec![fence, place];
    if s.fix_at > 0 {
        let detail = format!(
            "{}, ±{:.0} m, {} campus",
            ago(s.fix_at, now),
            s.fix_accuracy,
            if s.fix_inside { "inside" } else { "outside" }
        );
        let level = if s.fix_accuracy > super::campus::MAX_ACCURACY_M {
            Warn
        } else {
            Info
        };
        checks.push(check("Last location fix", detail, level, None));
    }
    checks
}

/// What friends last got: a newer failure wins over an older send.
fn share_check(
    now: i64,
    last_sent: Option<&(Option<String>, i64)>,
    last_error: Option<&(String, i64)>,
) -> Option<Check> {
    let sent_at = last_sent.map_or(0, |(_, at)| *at);
    if let Some((message, at)) = last_error.filter(|(_, at)| *at >= sent_at) {
        let detail = format!("Failed {}: {message}", ago(at * 1000, now));
        return Some(check("Last share", detail, Level::Warn, None));
    }
    let (code, at) = last_sent?;
    let what = if code.is_some() {
        "your building"
    } else {
        "cleared your building (off campus)"
    };
    let detail = format!("Sent {what} {}", ago(at * 1000, now));
    Some(check("Last share", detail, Level::Info, None))
}

fn finish(checks: Vec<Check>) -> Report {
    let level = checks.iter().map(|c| c.level).max().unwrap_or(Level::Ok);
    let summary = match level {
        Level::Fail => "Campus sharing can't work until the items marked below are fixed.",
        Level::Warn => "Campus sharing works, with warnings.",
        Level::Ok | Level::Info => "Campus sharing is working.",
    }
    .to_owned();
    Report {
        level,
        summary,
        checks,
    }
}

/// Asks Android for its status. `Err` off Android or when the app is too old.
pub async fn read_status() -> Result<AndroidStatus, String> {
    let mut eval = dioxus::prelude::document::eval(
        "const b = window.OpennetAndroid;
         if (!b || !b.campusStatus) { dioxus.send(''); }
         else { try { dioxus.send(String(b.campusStatus())); } catch (e) { dioxus.send(JSON.stringify({bridge_error: String(e)})); } }",
    );
    let answer = match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        eval.recv::<String>(),
    )
    .await
    {
        Ok(Ok(a)) => a,
        Ok(Err(e)) => return Err(format!("{e:?}")),
        Err(_) => return Err("The app didn't answer. Try again.".into()),
    };
    if answer.is_empty() {
        return Err("Campus sharing runs in the Android app.".into());
    }
    serde_json::from_str(&answer).map_err(|e| e.to_string())
}

/// Runs a fix-it button on Android.
pub fn run_action(action: Action) {
    let name = serde_json::to_string(action.bridge_name()).unwrap_or_default();
    dioxus::prelude::document::eval(&format!(
        "window.OpennetAndroid && window.OpennetAndroid.campusAction && window.OpennetAndroid.campusAction({name});"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn healthy() -> AndroidStatus {
        AndroidStatus {
            now: NOW,
            sdk: 34,
            fine: true,
            coarse: true,
            background: true,
            location_on: true,
            play_services: true,
            battery_unrestricted: true,
            configured: true,
            watching: true,
            registered_at: NOW - 30 * 60_000,
            transition: "enter".into(),
            transition_at: NOW - 20 * 60_000,
            updates: true,
            fix_at: NOW - 3 * 60_000,
            fix_accuracy: 12.0,
            fix_inside: true,
            ..AndroidStatus::default()
        }
    }

    fn find<'a>(r: &'a Report, title: &str) -> &'a Check {
        r.checks.iter().find(|c| c.title == title).expect(title)
    }

    #[test]
    fn healthy_phone_is_working() {
        let sent = (Some("abc".to_owned()), NOW / 1000 - 120);
        let r = diagnose(&healthy(), Some(&sent), None);
        assert_eq!(r.level, Level::Info);
        assert_eq!(r.summary, "Campus sharing is working.");
        assert_eq!(
            find(&r, "Campus geofence").detail,
            "Watching since 30 min ago"
        );
        assert_eq!(
            find(&r, "Last share").detail,
            "Sent your building 2 min ago"
        );
    }

    #[test]
    fn location_off_fails_with_a_fix() {
        let mut s = healthy();
        s.location_on = false;
        s.watching = false;
        s.error = "location is off".into();
        s.error_at = NOW - 5 * 60_000;
        let r = diagnose(&s, None, None);
        assert_eq!(r.level, Level::Fail);
        assert_eq!(
            find(&r, "Phone location").action,
            Some(Action::LocationSettings)
        );
        let fence = find(&r, "Campus geofence");
        assert_eq!(fence.level, Level::Fail);
        assert_eq!(fence.action, Some(Action::Retry));
        assert!(fence.detail.contains("location is off (5 min ago)"));
    }

    #[test]
    fn approximate_only_and_no_background() {
        let mut s = healthy();
        s.fine = false;
        s.background = false;
        let r = diagnose(&s, None, None);
        assert_eq!(
            find(&r, "Precise location").action,
            Some(Action::AppSettings)
        );
        assert_eq!(
            find(&r, "Location all the time").action,
            Some(Action::AskLocation)
        );
        assert_eq!(r.level, Level::Fail);
    }

    #[test]
    fn battery_optimised_is_a_warning() {
        let mut s = healthy();
        s.battery_unrestricted = false;
        let r = diagnose(&s, None, None);
        assert_eq!(r.level, Level::Warn);
        assert_eq!(find(&r, "Battery").action, Some(Action::BatterySettings));
    }

    #[test]
    fn entered_without_updates_offers_retry() {
        let mut s = healthy();
        s.updates = false;
        let r = diagnose(&s, None, None);
        let place = find(&r, "Where");
        assert_eq!(place.level, Level::Warn);
        assert_eq!(place.action, Some(Action::Retry));
    }

    #[test]
    fn newer_error_beats_older_send() {
        let sent = (Some("abc".to_owned()), NOW / 1000 - 600);
        let err = ("Could not reach the server.".to_owned(), NOW / 1000 - 60);
        let r = diagnose(&healthy(), Some(&sent), Some(&err));
        let last = find(&r, "Last share");
        assert_eq!(last.level, Level::Warn);
        assert_eq!(last.detail, "Failed 1 min ago: Could not reach the server.");
    }

    #[test]
    fn sharing_off_stops_early() {
        let mut s = healthy();
        s.configured = false;
        let r = diagnose(&s, None, None);
        assert_eq!(r.checks.len(), 1);
        assert_eq!(r.level, Level::Fail);
    }

    #[test]
    fn older_app_fields_default() {
        let s: AndroidStatus = serde_json::from_str(r#"{"now": 5, "fine": true}"#).unwrap();
        assert!(s.fine && !s.background && s.transition.is_empty());
    }

    #[test]
    fn ago_reads_naturally() {
        assert_eq!(ago(NOW, NOW), "just now");
        assert_eq!(ago(NOW - 5 * 60_000, NOW), "5 min ago");
        assert_eq!(ago(NOW - 3 * 3_600_000, NOW), "3 h ago");
        assert_eq!(ago(NOW - 3 * 86_400_000, NOW), "3 days ago");
    }
}
