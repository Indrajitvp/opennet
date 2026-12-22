//! Overall semester bunk plan card.

use dioxus::prelude::*;

use super::summary_card::advice;
use crate::features::attendance::bunk_planner::model::OverallBunkPlan;
use crate::features::attendance::logic;
use crate::features::attendance::model::{Summary, Target};
use crate::ui::primitives::{Align, Axis};
use crate::ui::primitives::{Button, ButtonVariant, Card, CardVariant, Stack, Text, TextVariant};
use crate::ui::theme::{Space, Tone};

fn hours(n: u32) -> String {
    if n == 1 {
        "1 hour".into()
    } else {
        format!("{n} hours")
    }
}

/// Bunk planner. With the academic calendar and timetable it shows the
/// semester budget (`plan`); without them, the skip count from attendance so
/// far, and the buttons stay disabled (nothing to adjust yet).
#[component]
pub fn BunkCard(
    summary: Summary,
    target: Target,
    plan: Option<OverallBunkPlan>,
    /// Calendar + timetable available, so hours/days can be adjusted.
    ready: bool,
    on_adjust: EventHandler<()>,
    on_recalibrate: EventHandler<()>,
) -> Element {
    let body = match plan {
        Some(p) => {
            let (figure, caption, tone) = if p.over_by > 0 {
                (
                    p.over_by.to_string(),
                    format!("{} over this semester's budget", hours(p.over_by)),
                    Tone::Danger,
                )
            } else {
                (
                    p.remaining.to_string(),
                    format!(
                        "{} you can still miss this semester",
                        if p.remaining == 1 { "hour" } else { "hours" }
                    ),
                    if p.remaining <= 2 {
                        Tone::Warning
                    } else {
                        Tone::Success
                    },
                )
            };
            let budget = format!(
                "{} semester hours · {} can be missed · {} missed",
                p.semester_hours, p.max_bunkable, p.used
            );
            // Over the limit for the classes held so far, even if the
            // semester budget still has room (the figure above covers that).
            let over_now = logic::skips_over_limit(summary.present, summary.total, target);
            let over_now_line = (p.over_by == 0 && over_now > 0).then(|| {
                format!(
                    "Right now you're {} over the limit for the classes held so far.",
                    hours(over_now)
                )
            });
            let pct = logic::percent_text;
            let attend_all = pct(p.projected_if_attend_all);
            let use_all = pct(p.projected_if_use_all);
            rsx! {
                Stack { axis: Axis::Horizontal, gap: Space::Md, align: Align::Center,
                    span {
                        style: "font-size:var(--fs-xl);font-weight:700;line-height:1;color:{tone.text_var()};font-variant-numeric:tabular-nums",
                        "{figure}"
                    }
                    Text { variant: TextVariant::Body, "{caption}" }
                }
                Text { variant: TextVariant::Caption, "{budget}" }
                if let Some(line) = over_now_line {
                    Text { variant: TextVariant::Caption, tone: Tone::Danger, "{line}" }
                }
                Stack { gap: Space::Xs,
                    Text { variant: TextVariant::Caption, "Attend every class from now: {attend_all}" }
                    Text { variant: TextVariant::Caption, "Miss all {p.remaining} you're allowed: {use_all}" }
                }
            }
        }
        None => {
            let line = format!(
                "{} to stay at {}% or above.",
                advice(summary.present, summary.total, target),
                target.0
            );
            let hint = if ready {
                "No teaching hours left in this semester's plan. Check Adjust hours and Recalibrate."
            } else {
                "The semester budget needs the academic calendar and your timetable."
            };
            rsx! {
                Text { variant: TextVariant::Caption, "{line}" }
                Text { variant: TextVariant::Caption, muted: true, "{hint}" }
            }
        }
    };
    rsx! {
        Card { variant: CardVariant::Tinted,
            Stack { gap: Space::Md,
                Text { variant: TextVariant::Heading, "Bunk planner" }
                {body}
                Stack { axis: Axis::Horizontal, gap: Space::Md, align: Align::Stretch,
                    Button {
                        label: "Adjust hours",
                        variant: ButtonVariant::Secondary,
                        full_width: true,
                        disabled: !ready,
                        onclick: move |_| on_adjust.call(()),
                    }
                    Button {
                        label: "Recalibrate",
                        variant: ButtonVariant::Secondary,
                        full_width: true,
                        disabled: !ready,
                        onclick: move |_| on_recalibrate.call(()),
                    }
                }
            }
        }
    }
}
