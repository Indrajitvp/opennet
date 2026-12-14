//! "Go to" sheet behind the calendar button: today, the next class, or
//! another week.

use dioxus::prelude::*;

use crate::ui::theme::Space;
use crate::ui::{Card, Stack};
use crate::ui::{IconName, ListRow, Sheet};

/// One tap moves the day view and closes the sheet. `next` is the next
/// class as (title, "Mon, 4 Jan · 8:45 AM"), `None` when there is none in
/// the search window. `week` names the week shown now ("This week",
/// "Week of 4 Jan").
#[component]
pub fn GoToSheet(
    today: String,
    next: Option<(String, String)>,
    week: String,
    on_today: EventHandler<()>,
    on_next: EventHandler<()>,
    on_week: EventHandler<i32>,
    on_close: EventHandler<()>,
) -> Element {
    let pick = move |action: EventHandler<()>| {
        move |_| {
            action.call(());
            on_close.call(());
        }
    };
    let step = move |delta: i32| {
        move |_| {
            on_week.call(delta);
            on_close.call(());
        }
    };
    rsx! {
        Sheet { open: true, on_close, title: "Go to",
            Stack { gap: Space::Md,
                Card { padded: false,
                    ListRow {
                        leading: IconName::Calendar,
                        title: "Today",
                        subtitle: today,
                        onclick: pick(on_today),
                    }
                    match next {
                        Some((title, when)) => rsx! {
                            ListRow {
                                leading: IconName::Clock,
                                title: "Next class: {title}",
                                subtitle: when,
                                onclick: pick(on_next),
                            }
                        },
                        None => rsx! {
                            ListRow {
                                leading: IconName::Clock,
                                title: "Next class",
                                subtitle: "None in the next few months",
                                disabled: true,
                            }
                        },
                    }
                }
                Card { padded: false,
                    ListRow {
                        leading: IconName::Back,
                        title: "Previous week",
                        subtitle: "Now showing: {week}",
                        onclick: step(-1),
                    }
                    ListRow {
                        leading: IconName::ChevronRight,
                        title: "Next week",
                        onclick: step(1),
                    }
                }
            }
        }
    }
}
