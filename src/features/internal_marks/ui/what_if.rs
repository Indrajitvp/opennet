//! What-if: inputs for missing mid-term papers (/50) and assignment, predicted total,
//! and `GradeTargets` for the predicted total.

use dioxus::prelude::*;

use super::grade_targets::GradeTargets;
use crate::features::internal_marks::logic::cia_plan::MIDS_PER_COURSE;
use crate::features::internal_marks::logic::totals::{
    assignment_max, format_mark, mid_max, rounded,
};
use crate::features::internal_marks::logic::what_if::{missing_mids, predict};
use crate::features::internal_marks::model::{ComponentKind, CourseMarks, MarkValue, WhatIf};
use crate::ui::{Badge, Space, Stack, Stepper, Text, TextVariant, Tone};

#[component]
pub fn WhatIfSection(
    course: CourseMarks,
    inputs: WhatIf,
    on_change: EventHandler<WhatIf>,
) -> Element {
    let missing = missing_mids(&course);
    let predicted = predict(&course, &inputs);
    let written = MIDS_PER_COURSE.saturating_sub(missing);

    let a_max = assignment_max(mid_max(&course.components));
    // The planner already asks for the assignment while a mid-term is open.
    let ask_assignment = missing == 0
        && a_max > 0.0
        && !course.components.iter().any(|c| {
            c.kind == ComponentKind::Assignment && !matches!(c.value, MarkValue::NotEntered)
        });

    rsx! {
        Stack { gap: Space::Sm,
            Text { variant: TextVariant::Heading, "What if" }
            for i in 0..missing {
                {
                    let value = inputs.missing_papers.get(i).copied().unwrap_or(0);
                    let base = inputs.clone();
                    rsx! {
                        Stack { key: "{i}", gap: Space::Xs,
                            Text { variant: TextVariant::Caption, "What if CIA {written + i + 1} is (out of 50)" }
                            Stepper {
                                value: i32::from(value),
                                min: 0,
                                max: 50,
                                label: format!("CIA {} paper mark", written + i + 1),
                                onchange: move |v: i32| {
                                    let mut next = base.clone();
                                    next.missing_papers.resize(missing, 0);
                                    next.missing_papers[i] = v.clamp(0, 50) as u8;
                                    on_change.call(next);
                                },
                            }
                        }
                    }
                }
            }
            if ask_assignment {
                {
                    let base = inputs.clone();
                    rsx! {
                        Text { variant: TextVariant::Caption, "Assignment mark (out of {a_max:.0})" }
                        Stepper {
                            value: inputs.assignment.unwrap_or(0.0).round() as i32,
                            min: 0,
                            max: a_max as i32,
                            label: "Assumed assignment mark",
                            onchange: move |v: i32| {
                                let mut next = base.clone();
                                next.assignment = Some(v as f32);
                                on_change.call(next);
                            },
                        }
                    }
                }
            }
            Badge {
                label: format!("Predicted internal {} / {}", rounded(predicted), format_mark(predicted.max)),
                tone: Tone::Info,
            }
            if predicted.max == 50.0 {
                GradeTargets { internal: predicted.scored }
            }
        }
    }
}
