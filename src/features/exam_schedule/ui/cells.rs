//! Small shared renderers for exam rows: kind tone, venue text, countdown badge.

use dioxus::prelude::*;

use crate::features::exam_schedule::logic;
use crate::features::exam_schedule::model::{ExamKind, ExamRow};
use crate::ui::{Badge, Text, TextVariant, Tone};

/// Tone for an exam kind (its badge).
pub fn kind_tone(kind: ExamKind) -> Tone {
    match kind {
        ExamKind::Cia => Tone::Info,
        ExamKind::EndSem => Tone::Primary,
        ExamKind::Lab => Tone::Warning,
        ExamKind::Other => Tone::Neutral,
    }
}

/// "Hall 3 · Seat 41", or `None` when the portal gave neither.
pub fn venue_text(row: &ExamRow) -> Option<String> {
    match (&row.exam.venue, &row.exam.seat) {
        (Some(v), Some(s)) => Some(format!("{v} \u{b7} Seat {s}")),
        (Some(v), None) => Some(v.clone()),
        (None, Some(s)) => Some(format!("Seat {s}")),
        (None, None) => None,
    }
}

/// Countdown pill: Today = Primary solid, Tomorrow = Warning, <= 7 d = Info, else muted text.
#[component]
pub fn CountdownBadge(days_left: Option<i32>) -> Element {
    let text = logic::countdown_label(days_left);
    match days_left {
        Some(0) => rsx! { Badge { label: text, tone: Tone::Primary, solid: true } },
        Some(1) => rsx! { Badge { label: text, tone: Tone::Warning } },
        Some(d) if (2..=7).contains(&d) => rsx! { Badge { label: text, tone: Tone::Info } },
        _ => rsx! { Text { variant: TextVariant::Caption, muted: true, "{text}" } },
    }
}
