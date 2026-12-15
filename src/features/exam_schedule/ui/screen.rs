//! Screen scaffold: TopBar (back, "Updating…" subtitle), pull-to-refresh,
//! state switch (skeleton / empty / error / hero + tabs + timeline).

use dioxus::prelude::*;

use super::banners::ExamBanners;
use super::date_sheet::ExamDateSheet;
use super::hero::NextExamHero;
use super::timeline::{ExamTimeline, CSS};
use super::toolbar::ExamToolbar;
use crate::features::exam_schedule::service::ExamScheduleError;
use crate::features::exam_schedule::state::{refresh, use_exam_schedule, LoadState};
use crate::ui::layout::{Route, Screen, TopBar};
use crate::ui::{EmptyState, IconName, Space, Stack, Tone};

/// Exam schedule route root.
#[component]
pub fn ExamScheduleScreen() -> Element {
    let (state, derived) = use_exam_schedule();

    let load = (state.load)();
    let refreshing = (state.refreshing)();
    let mut show_past = state.show_past;
    let past = (derived.past_count)();
    let total = state.exams.read().len();
    let upcoming = total - past;

    let body = match load {
        LoadState::Loading => rsx! { ExamTimeline {} },
        LoadState::Failed(err) => {
            let (title, message, label, login) = match err {
                ExamScheduleError::NoSession => (
                    "Sign in to see exams",
                    "Your portal session isn't available.",
                    "Log in",
                    true,
                ),
                ExamScheduleError::Network(_) => (
                    "Couldn't load the schedule",
                    "Check your connection and try again.",
                    "Retry",
                    false,
                ),
                ExamScheduleError::Parse(_) => (
                    "Couldn't read the schedule",
                    "The portal page changed. Try again later.",
                    "Retry",
                    false,
                ),
            };
            rsx! {
                EmptyState {
                    icon: IconName::Alert,
                    title,
                    message,
                    tone: Tone::Danger,
                    pull_hint: !login,
                    action_label: label,
                    on_action: move |()| {
                        if login {
                            navigator().push(Route::Login {});
                        } else {
                            spawn(refresh(state));
                        }
                    },
                }
            }
        }
        LoadState::Ready if total == 0 => rsx! {
            EmptyState {
                icon: IconName::Calendar,
                title: "No exams scheduled",
                pull_hint: true,
                message: "Dates appear here as soon as the portal publishes them.",
            }
        },
        LoadState::Ready if upcoming == 0 && !show_past() => rsx! {
            EmptyState {
                icon: IconName::Calendar,
                title: "No upcoming exams",
                message: "All your exams are done.",
                action_label: format!("Show past ({past})"),
                on_action: move |()| show_past.set(true),
            }
        },
        LoadState::Ready => rsx! {
            Stack { gap: Space::Md,
                ExamBanners {}
                if !show_past() {
                    NextExamHero {}
                }
                ExamToolbar {}
                ExamTimeline {}
            }
        },
    };

    rsx! {
        Screen {
            header: rsx! {
                TopBar {
                    title: "Exam schedule",
                    subtitle: refreshing.then(|| "Updating\u{2026}".to_string()),
                    back: true,
                }
            },
            refreshing,
            on_refresh: move |()| {
                spawn(refresh(state));
            },
            style { "{CSS}" }
            {body}
            ExamDateSheet {}
        }
    }
}
