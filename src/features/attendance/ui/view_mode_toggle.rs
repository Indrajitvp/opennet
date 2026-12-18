//! Course-wise | Hour-wise switch.

use dioxus::prelude::*;

use crate::features::attendance::model::ViewMode;
use crate::ui::primitives::{TabItem, Tabs, TabsVariant};

fn key(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Coursewise => "course",
        ViewMode::Hourwise => "hour",
    }
}

/// Pill tabs bound to `mode`.
#[component]
pub fn ViewModeToggle(mode: ViewMode, onchange: EventHandler<ViewMode>) -> Element {
    let items = vec![
        TabItem {
            key: "course".into(),
            label: "Course-wise".into(),
        },
        TabItem {
            key: "hour".into(),
            label: "Hour-wise".into(),
        },
    ];
    rsx! {
        Tabs {
            items,
            selected: key(mode),
            variant: TabsVariant::Pill,
            equal_width: true,
            onchange: move |k: String| {
                onchange.call(if k == "hour" { ViewMode::Hourwise } else { ViewMode::Coursewise });
            },
        }
    }
}
