//! Next-CIA planner: `Stepper` for target internal (0..=50), assignment input when the
//! portal has none, result line from `logic::cia_plan::next_cia`.

use dioxus::prelude::*;

use crate::features::internal_marks::logic::cia_plan::{max_reachable, next_cia};
use crate::features::internal_marks::logic::totals::{assignment_max, mid_max};
use crate::features::internal_marks::model::{
    ComponentKind, CourseMarks, MarkValue, NextCia, WhatIf,
};
use crate::features::internal_marks::state::MarksState;
use crate::ui::{Badge, Space, Stack, Stepper, Text, TextVariant, Tone};

#[component]
pub fn CiaPlanner(course: CourseMarks, target: u8, on_target: EventHandler<u8>) -> Element {
    let state = use_context::<MarksState>();
    let code = course.code.clone();

    let portal_has_assignment = course
        .components
        .iter()
        .any(|c| c.kind == ComponentKind::Assignment && !matches!(c.value, MarkValue::NotEntered));
    let a_max = assignment_max(mid_max(&course.components));
    let assignment = state.what_if.read().get(&code).and_then(|w| w.assignment);
    let ceiling = max_reachable(&course.components, assignment);
    let result = next_cia(&course.components, target, assignment);

    let (text, tone) = match result {
        NextCia::Achieved => ("Already reached".to_string(), Tone::Success),
        NextCia::Need { paper } => (format!("Score {paper} / 50 on the next CIA"), Tone::Info),
        NextCia::Unreachable => (
            format!("Out of reach (best possible {ceiling})"),
            Tone::Danger,
        ),
        NextCia::NoneLeft => ("All CIAs written".to_string(), Tone::Neutral),
    };

    let mut what_if = state.what_if;
    rsx! {
        Stack { gap: Space::Sm,
            Text { variant: TextVariant::Heading, "Next CIA planner" }
            Text { variant: TextVariant::Caption, "Internal you want" }
            Stepper {
                value: i32::from(target),
                min: 0,
                max: 50,
                label: "Target internal",
                onchange: move |v: i32| on_target.call(v.clamp(0, 50) as u8),
            }
            if !portal_has_assignment && a_max > 0.0 {
                Text { variant: TextVariant::Caption, "Assignment mark (assumed, out of {a_max:.0})" }
                Stepper {
                    value: assignment.unwrap_or(0.0).round() as i32,
                    min: 0,
                    max: a_max as i32,
                    label: "Assumed assignment mark",
                    onchange: {
                        let code = code.clone();
                        move |v: i32| {
                            let mut map = what_if.write();
                            map.entry(code.clone()).or_insert_with(WhatIf::default).assignment =
                                Some(v as f32);
                        }
                    },
                }
            }
            Badge { label: text, tone }
        }
    }
}
