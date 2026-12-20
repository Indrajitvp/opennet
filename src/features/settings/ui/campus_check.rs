//! Settings → Notifications → Check campus sharing: the checklist from
//! `background::campus_health`, each failed item with a button that fixes it.

use std::time::Duration;

use dioxus::prelude::*;

use crate::background::campus;
use crate::background::campus_health::{self, Action, Level, Report};
use crate::ui::primitives::{IconName, ListRow};
use crate::ui::theme::Tone;

fn tone(level: Level) -> Tone {
    match level {
        Level::Ok => Tone::Success,
        Level::Info => Tone::Info,
        Level::Warn => Tone::Warning,
        Level::Fail => Tone::Danger,
    }
}

/// Rows inside the notifications card. Reads the status when shown, again
/// after "Retry now" and on "Check again" (after fixing something in
/// Android settings).
#[component]
pub fn CampusCheck() -> Element {
    let mut report = use_signal(|| None::<Result<Report, String>>);
    let mut load = move || {
        report.set(None);
        spawn(async move {
            let result = campus_health::read_status().await.map(|s| {
                campus_health::diagnose(
                    &s,
                    campus::last_sent().as_ref(),
                    campus::last_error().as_ref(),
                )
            });
            report.set(Some(result));
        });
    };
    use_hook(move || load());
    let mut act = move |action: Action| {
        campus_health::run_action(action);
        if action == Action::Retry {
            // Registering takes a moment; then show the result.
            spawn(async move {
                tokio::time::sleep(Duration::from_secs(3)).await;
                load();
            });
        }
    };

    let body = match report() {
        None => rsx! {
            ListRow { title: "Checking campus sharing…", leading: IconName::Map }
        },
        Some(Err(message)) => rsx! {
            ListRow {
                title: "Couldn't check",
                subtitle: message,
                status_tone: Tone::Warning,
                leading: IconName::Alert,
            }
        },
        Some(Ok(r)) => rsx! {
            ListRow {
                title: r.summary.clone(),
                status_tone: tone(r.level),
                leading: IconName::Map,
            }
            for c in r.checks.iter().cloned() {
                if let Some(action) = c.action {
                    ListRow {
                        key: "{c.title}",
                        title: c.title.clone(),
                        subtitle: c.detail.clone(),
                        status_tone: tone(c.level),
                        value: action.label(),
                        chevron: true,
                        onclick: move |_| act(action),
                    }
                } else {
                    ListRow {
                        key: "{c.title}",
                        title: c.title.clone(),
                        subtitle: c.detail.clone(),
                        status_tone: tone(c.level),
                    }
                }
            }
        },
    };
    rsx! {
        {body}
        ListRow {
            title: "Check again",
            leading: IconName::Refresh,
            chevron: false,
            onclick: move |_| load(),
        }
    }
}
