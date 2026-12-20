//! The changeover notice shown above a screen's old-semester data.

use dioxus::prelude::*;

use crate::ui::primitives::{Banner, IconName};
use crate::ui::theme::Tone;

/// Info banner with an optional "Check now" action (a portal refresh).
#[component]
pub fn SemesterNotice(message: String, on_check: Option<EventHandler<()>>) -> Element {
    rsx! {
        if let Some(check) = on_check {
            Banner {
                tone: Tone::Info,
                icon: IconName::Calendar,
                message,
                action_label: "Check now",
                on_action: move |()| check.call(()),
            }
        } else {
            Banner { tone: Tone::Info, icon: IconName::Calendar, message }
        }
    }
}
