//! Hour-wise list.

use dioxus::prelude::*;

use super::day_card::DayCard;
use crate::features::attendance::model::DayRecord;
use crate::ui::primitives::{Card, EmptyState, IconName, Stack};
use crate::ui::theme::Space;

/// DayCards newest first; EmptyState when nothing has been marked yet.
#[component]
pub fn DayList(days: Vec<DayRecord>) -> Element {
    if days.is_empty() {
        return rsx! {
            EmptyState {
                icon: IconName::Clock,
                title: "No hour-wise attendance yet",
                pull_hint: true,
                message: "Nothing has been marked on the portal this semester.",
            }
        };
    }
    rsx! {
        Card {
            Stack { gap: Space::Lg,
                for d in days.into_iter() {
                    DayCard { key: "{d.date.year}-{d.date.month}-{d.date.day}", day: d, on_tap: None }
                }
            }
        }
    }
}
