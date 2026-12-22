//! The farewell build: the last update of the old Android package
//! (`com.example.Opennet`), built with `--features farewell`.
//!
//! The app moved to a new package id (Dioxus.toml). Android treats that as a
//! different app, so existing installs can't update into it. Instead their
//! in-app updater installs this build over the old package (same key, same
//! package, newer version), which:
//! - shows one screen: get the new opennet, sign in again, uninstall this one;
//! - clears every alarm and the campus geofence when opened, so the old app
//!   stops posting notifications and sharing campus presence;
//! - until it is opened, answers any background job with a single "opennet
//!   has moved" notification (once) and does nothing else.
//!
//! `release.yml` uploads it as `opennet-android-arm64.apk`, the name the old
//! updater looks for; the new app ships as `opennet-arm64.apk`.

// Only the Android farewell build uses all of it.
#![cfg_attr(
    any(not(feature = "farewell"), not(target_os = "android")),
    allow(dead_code)
)]

use dioxus::prelude::*;

use crate::background::notice::{Channel, Notice};
use crate::background::prefs::Schedule;
use crate::features::auth::ui::Onboarding;
use crate::ui::primitives::{Button, ButtonSize};
use crate::ui::stylesheet::GlobalStyles;
use crate::ui::theme::ThemeProvider;

/// Where the new app downloads from (always the newest release).
pub const NEW_APP_URL: &str =
    "https://github.com/Opennet-sastra/opennet/releases/latest/download/opennet-arm64.apk";

/// Marker file: the "moved" notification was already posted.
const NOTIFIED_FILE: &str = "farewell-notified";

/// Notification id of the "moved" notice.
const FAREWELL_ID: i32 = 1090;

/// Root component of the farewell build (replaces `AppRoot`).
#[component]
pub fn FarewellRoot() -> Element {
    // Clear the old schedule: every alarm and the campus geofence.
    use_hook(clear_background);
    rsx! {
        document::Meta {
            name: "viewport",
            content: "width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover",
        }
        GlobalStyles {}
        ThemeProvider {
            Onboarding {
                title: "opennet has a new home",
                subtitle: "This version is retired. The new opennet is the same app; Android just sees it as a new one, so it installs next to this.",
                ol { class: "ob-item farewell-steps", style: "--d:1",
                    li { "Install the new opennet." }
                    li { "Open it and sign in again (Google and your portal login)." }
                    li { "Uninstall this one: long-press its icon, then Uninstall." }
                }
                div { class: "ob-item ob__actions", style: "--d:2",
                    Button {
                        label: "Get the new opennet",
                        size: ButtonSize::Lg,
                        full_width: true,
                        onclick: move |_| {
                            if let Err(e) = webbrowser::open(NEW_APP_URL) {
                                log::warn!("farewell: could not open the download: {e}");
                            }
                        },
                    }
                    p { class: "ob__hint", "Notifications and campus sharing from this version are now off." }
                }
                style { {CSS} }
            }
        }
    }
}

/// Sends Android an empty schedule: no alarms, no geofence.
fn clear_background() {
    let empty = Schedule {
        rollcall: Vec::new(),
        daily: None,
        class_alerts: Vec::new(),
        geofence: None,
    };
    let Ok(json) = serde_json::to_string(&empty) else {
        return;
    };
    let arg = serde_json::to_string(&json).unwrap_or_default();
    document::eval(&format!(
        "window.OpennetAndroid && window.OpennetAndroid.configureBackground({arg})"
    ));
}

/// What any background job does in this build: the "moved" notice the first
/// time, nothing after (the old schedule keeps firing until the app is
/// opened once).
pub fn background_notices() -> Vec<Notice> {
    let marker = crate::ui::theme::prefs::data_dir().map(|d| d.join(NOTIFIED_FILE));
    if marker.as_ref().is_some_and(|m| m.exists()) {
        return Vec::new();
    }
    if let Some(m) = &marker {
        let written = m
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(m, b"1"));
        if let Err(e) = written {
            log::warn!("farewell: could not save the notice marker: {e}");
        }
    }
    vec![moved_notice()]
}

fn moved_notice() -> Notice {
    Notice {
        id: FAREWELL_ID,
        channel: Channel::Attendance,
        title: "opennet has moved".to_owned(),
        body: "Tap to get the new opennet. This version no longer sends reminders.".to_owned(),
    }
}

const CSS: &str = ".farewell-steps{margin:0;padding-left:1.25em;display:flex;flex-direction:column;gap:var(--space-sm);font-size:var(--fs-md);line-height:1.45;color:var(--c-text)}.farewell-steps li::marker{font-weight:700;color:var(--c-emphasis)}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_schedule_turns_everything_off() {
        let s = Schedule {
            rollcall: Vec::new(),
            daily: None,
            class_alerts: Vec::new(),
            geofence: None,
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(
            json,
            r#"{"rollcall":[],"daily":null,"class_alerts":[],"geofence":null}"#
        );
    }

    #[test]
    fn points_at_the_new_apps_download() {
        // The new app shares the same link; the old asset name is this build.
        assert_eq!(NEW_APP_URL, crate::features::app_update::LATEST_APK_URL);
        assert!(!NEW_APP_URL.contains("opennet-android-arm64"));
    }

    #[test]
    fn moved_notice_has_its_own_id() {
        assert_eq!(moved_notice().id, FAREWELL_ID);
    }
}
