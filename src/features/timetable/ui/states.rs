//! Non-data states: loading, empty, error, stale, no-class day.

use dioxus::prelude::*;

use crate::features::timetable::model::{DayOrder, NoClassReason};
use crate::features::timetable::service::TimetableError;
use crate::ui::{Banner, EmptyState, IconName, Spinner, Tone};

/// Shown while the first load runs.
#[component]
pub fn TimetableLoading() -> Element {
    rsx! {
        Spinner { centered: true, label: "Loading your timetable" }
    }
}

/// Portal returned no timetable for this semester.
#[component]
pub fn TimetableEmpty(on_retry: EventHandler<()>) -> Element {
    rsx! {
        EmptyState {
            icon: IconName::Calendar,
            title: "No timetable yet",
            pull_hint: true,
            message: "The portal has not published a timetable for this semester.",
            action_label: "Retry",
            on_action: move |_| on_retry.call(()),
        }
    }
}

fn error_text(error: &TimetableError) -> (&'static str, &'static str) {
    match error {
        TimetableError::NotSupportedYet => (
            "Timetable not available yet",
            "We can't read your timetable from the portal yet.",
        ),
        TimetableError::SessionExpired => (
            "Sign in again",
            "Your portal session ended. Sign in again to load your timetable.",
        ),
        TimetableError::Offline => (
            "Can't reach the portal",
            "Check your connection and try again.",
        ),
        TimetableError::Parse(_) => (
            "Couldn't read the timetable",
            "The portal page looks different than expected. Try again later.",
        ),
        TimetableError::Storage(_) => (
            "Couldn't open saved data",
            "The app's local storage failed.",
        ),
        TimetableError::NoTimetable => (
            "No timetable yet",
            "The portal has not published a timetable for this semester.",
        ),
    }
}

/// Error with nothing cached: message per error kind, plus retry.
#[component]
pub fn TimetableFailed(error: TimetableError, on_retry: EventHandler<()>) -> Element {
    let (title, message) = error_text(&error);
    let retry = error != TimetableError::NotSupportedYet;
    rsx! {
        EmptyState {
            icon: if error == TimetableError::NotSupportedYet { IconName::Calendar } else { IconName::Alert },
            title,
            message,
            tone: if retry { Tone::Warning } else { Tone::Neutral },
            action_label: if retry { Some("Retry".to_string()) } else { None },
            on_action: move |_| on_retry.call(()),
        }
    }
}

/// "5 min ago" style age for a unix timestamp; `None` when unknown.
pub fn age_label(fetched_at: i64, now_unix: i64) -> Option<String> {
    if fetched_at <= 0 {
        return None;
    }
    let mins = ((now_unix - fetched_at) / 60).max(0);
    Some(match mins {
        0 => "just now".to_string(),
        1..=59 => format!("{mins} min ago"),
        60..=1439 => format!("{} h ago", mins / 60),
        _ => format!("{} d ago", mins / 1440),
    })
}

/// Inline banner when a refresh failed but saved data is shown.
#[component]
pub fn StaleBanner(error: TimetableError, fetched_at: i64) -> Element {
    let (title, _) = error_text(&error);
    let message = match age_label(fetched_at, chrono::Utc::now().timestamp()) {
        Some(age) => format!("{title}. Showing data from {age}."),
        None => format!("{title}. Showing saved data."),
    };
    rsx! {
        Banner { tone: Tone::Warning, icon: IconName::Offline, message }
    }
}

/// Empty day: holiday, Sunday, unknown Saturday or simply nothing scheduled.
#[component]
pub fn NoClassesDay(order: DayOrder, on_change: Option<EventHandler<()>>) -> Element {
    let (title, message) = match &order {
        DayOrder::NoClasses(NoClassReason::Sunday) => ("No classes on Sunday".to_string(), None),
        DayOrder::NoClasses(NoClassReason::Holiday(n))
            if n == crate::features::timetable::logic::SATURDAY_HOLIDAY =>
        {
            (
                "Saturday holiday".to_string(),
                Some(
                    "Saturdays are off unless the academic calendar lists a working Saturday."
                        .to_string(),
                ),
            )
        }
        DayOrder::NoClasses(NoClassReason::Holiday(n)) => (format!("Holiday: {n}"), None),
        DayOrder::NoClasses(NoClassReason::Exams(n)) => (format!("Exams: {n}"), None),
        DayOrder::NoClasses(NoClassReason::Event(n)) => (n.clone(), Some("No classes".to_string())),
        DayOrder::Unknown => (
            "Saturday schedule unknown".to_string(),
            Some("We don't know which day's order this date follows yet.".to_string()),
        ),
        DayOrder::Follows(_) => (
            "No classes".to_string(),
            Some("Nothing is scheduled.".to_string()),
        ),
    };
    rsx! {
        EmptyState {
            icon: IconName::Calendar,
            title,
            message,
            action_label: on_change.map(|_| "Change day order".to_string()),
            on_action: on_change,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages() {
        assert_eq!(age_label(0, 100), None);
        assert_eq!(age_label(1000, 1000).as_deref(), Some("just now"));
        assert_eq!(age_label(1000, 1000 + 300).as_deref(), Some("5 min ago"));
        assert_eq!(age_label(1000, 1000 + 7200).as_deref(), Some("2 h ago"));
        assert_eq!(
            age_label(1000, 1000 + 3 * 86_400).as_deref(),
            Some("3 d ago")
        );
    }
}
