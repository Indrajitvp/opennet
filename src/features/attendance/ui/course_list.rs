//! Course-wise list.

use dioxus::prelude::*;

use super::course_row::CourseRow;
use crate::features::attendance::model::{CourseView, Target};
use crate::ui::primitives::{Card, Stack};
use crate::ui::theme::Space;

// TODO(attendance): sort by standing (Below first) once the design asks for it.
/// One `CourseRow` per course, in portal order; `on_select` gets the tapped
/// row's course code.
#[component]
pub fn CourseList(
    courses: Vec<CourseView>,
    target: Target,
    on_select: Option<EventHandler<String>>,
) -> Element {
    rsx! {
        Card {
            Stack { gap: Space::Lg,
                for c in courses.iter() {
                    {
                        let code = c.record.course_code.clone();
                        rsx! {
                            CourseRow {
                                key: "{code}",
                                course: c.clone(),
                                target,
                                on_open: on_select.map(|h| {
                                    EventHandler::new(move |()| h.call(code.clone()))
                                }),
                            }
                        }
                    }
                }
            }
        }
    }
}
