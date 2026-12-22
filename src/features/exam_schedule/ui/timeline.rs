//! The schedule as a vertical timeline: one block per date (big day number on
//! the left, that day's exams as cards on the right). Today is filled with the
//! primary colour, the next exam day is tinted, past days are dimmed. Cards
//! are plain (no accent strip); the kind shows as a badge. TBA exams, which
//! the portal never dates (labs and others come by circular), get a "Set
//! date" action (`date_sheet`).

use dioxus::prelude::*;

use crate::features::exam_schedule::logic;
use crate::features::exam_schedule::model::{ExamGroup, ExamRow, ExamStatus, Session};
use crate::features::exam_schedule::state::{use_exam_schedule, LoadState};
use crate::ui::{
    Badge, Button, ButtonSize, ButtonVariant, Card, EmptyState, Icon, IconName, Skeleton, Space,
    Stack, Text, TextVariant, Tone,
};

use super::cells::{kind_tone, venue_text, CountdownBadge};

fn status_class(status: ExamStatus) -> &'static str {
    match status {
        ExamStatus::Today => " ex-day--today",
        ExamStatus::Next => " ex-day--next",
        ExamStatus::Past => " ex-day--past",
        ExamStatus::Upcoming | ExamStatus::Undated => "",
    }
}

/// Timeline of the visible groups (upcoming or past, per the toolbar).
#[component]
pub fn ExamTimeline() -> Element {
    let (state, derived) = use_exam_schedule();
    if matches!((state.load)(), LoadState::Loading) {
        return rsx! {
            Stack { gap: Space::Md,
                for i in 0..4 {
                    Card { key: "{i}", Skeleton { height: 20, lines: 3 } }
                }
            }
        };
    }
    let groups = derived.groups.read().clone();
    if groups.is_empty() {
        return rsx! {
            EmptyState {
                icon: IconName::Calendar,
                title: "No past exams",
                message: "Exams you have written this semester show up here.",
            }
        };
    }
    rsx! {
        div { class: "ex-timeline",
            for (i, group) in groups.into_iter().enumerate() {
                DayBlock { key: "{i}:{group.title}", group }
            }
        }
    }
}

#[component]
fn DayBlock(group: ExamGroup) -> Element {
    let first = group.rows.first();
    let date = first.and_then(|r| r.exam.date);
    let days_left = first.and_then(|r| r.days_left);
    let class = format!("ex-day{}", status_class(group.status));
    rsx! {
        div { class,
            div { class: "ex-day__date",
                if let Some(d) = date {
                    span { class: "ex-day__wd", "{logic::weekday_short(logic::weekday_of(d))}" }
                    span { class: "ex-day__num", "{d.day}" }
                    span { class: "ex-day__mon", "{logic::month_short(d.month)}" }
                } else if group.status == ExamStatus::Past {
                    // Semester over without a date (see `logic::build_rows`).
                    span { class: "ex-day__num ex-day__num--tba", "No date" }
                } else {
                    span { class: "ex-day__num ex-day__num--tba", "TBA" }
                }
            }
            div { class: "ex-day__list",
                if date.is_some() {
                    div { class: "ex-day__when", CountdownBadge { days_left } }
                }
                for row in group.rows {
                    ExamItem { key: "{logic::row_key(&row.exam)}", row }
                }
            }
        }
    }
}

#[component]
fn ExamItem(row: ExamRow) -> Element {
    let (state, _) = use_exam_schedule();
    let mut editing = state.editing;
    let exam = &row.exam;
    let tone = kind_tone(exam.key.kind);
    let range = logic::time_range_label(&exam.time);
    let session = match exam.time.session {
        Session::Forenoon if exam.set_by_you => "Forenoon (FN)",
        Session::Afternoon if exam.set_by_you => "Afternoon (AN)",
        s => logic::session_label(s),
    };
    let time = match (range.is_empty(), session.is_empty()) {
        (false, false) => format!("{range} \u{b7} {session}"),
        (false, true) => range,
        (true, false) => session.to_string(),
        (true, true) if exam.date.is_none() => "Date not announced".to_string(),
        (true, true) => "Time not announced".to_string(),
    };
    let venue = venue_text(&row);
    let note = exam.portal_status.trim().to_string();
    // Only dates the portal doesn't have can be set; not after the semester.
    let settable = (exam.date.is_none() && row.status != ExamStatus::Past) || exam.set_by_you;
    let for_sheet = exam.clone();
    rsx! {
        div { class: "ex-item",
            div { class: "ex-item__head",
                span { class: "ex-item__title", "{exam.course_name}" }
            }
            div { class: "ex-item__tags",
                span { class: "ex-item__code", "{exam.key.course_code}" }
                Badge { label: logic::kind_label(exam.key.kind), tone }
                if exam.set_by_you {
                    Badge { label: "Date set by you", tone: Tone::Neutral, icon: IconName::Pencil }
                }
            }
            div { class: "ex-item__line",
                Icon { name: IconName::Clock, size: 16 }
                span { "{time}" }
            }
            if let Some(v) = venue {
                div { class: "ex-item__line",
                    Icon { name: IconName::Map, size: 16 }
                    span { "{v}" }
                }
            }
            if !note.is_empty() {
                Text { variant: TextVariant::Caption, muted: true, "{note}" }
            }
            if settable {
                div { class: "ex-item__actions",
                    Button {
                        label: if exam.set_by_you { "Change date" } else { "Set date" },
                        icon: if exam.set_by_you { IconName::Pencil } else { IconName::Calendar },
                        variant: ButtonVariant::Secondary,
                        size: ButtonSize::Sm,
                        onclick: move |_| editing.set(Some(for_sheet.clone())),
                    }
                }
            }
        }
    }
}

/// Styles for the hero and the timeline (injected once by the screen).
pub const CSS: &str = "\
.ex-hero{display:flex;align-items:center;gap:var(--space-lg);padding:var(--space-lg) var(--space-xl);border-radius:var(--radius-lg);background:var(--c-primary-tint);color:var(--c-text)}\
.ex-hero--today{background:var(--c-primary);color:var(--c-on-primary)}\
.ex-hero__count{display:flex;flex-direction:column;align-items:center;justify-content:center;min-width:76px;flex:none}\
.ex-hero__figure{font-size:44px;font-weight:800;line-height:1;color:var(--c-emphasis);font-variant-numeric:tabular-nums}\
.ex-hero--today .ex-hero__figure{font-size:26px;color:inherit}\
.ex-hero__unit{font-size:var(--fs-sm);font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--c-text-secondary);margin-top:2px}\
.ex-hero__body{display:flex;flex-direction:column;gap:var(--space-sm);min-width:0;flex:1;border-left:1px solid var(--c-border);padding-left:var(--space-lg)}\
.ex-hero--today .ex-hero__body{border-left-color:color-mix(in srgb,currentColor 35%,transparent)}\
.ex-hero__eyebrow{font-size:var(--fs-xs);font-weight:700;text-transform:uppercase;letter-spacing:.08em;opacity:.75}\
.ex-hero__exam{display:flex;flex-direction:column;gap:2px;min-width:0}\
.ex-hero__title{font-size:var(--fs-lg);font-weight:700;line-height:1.25;overflow-wrap:anywhere}\
.ex-hero__meta{font-size:var(--fs-sm);opacity:.85}\
.ex-timeline{display:flex;flex-direction:column;gap:var(--space-lg)}\
.ex-day{display:flex;gap:var(--space-md);align-items:flex-start}\
.ex-day--past{opacity:.6}\
.ex-day__date{flex:none;width:56px;display:flex;flex-direction:column;align-items:center;padding:var(--space-sm) 0;border-radius:var(--radius-md);background:var(--c-surface);color:var(--c-text);position:sticky;top:var(--space-sm)}\
.ex-day--next .ex-day__date{background:var(--c-primary-tint);color:var(--c-emphasis)}\
.ex-day--today .ex-day__date{background:var(--c-primary);color:var(--c-on-primary)}\
.ex-day__wd,.ex-day__mon{font-size:var(--fs-xs);font-weight:700;text-transform:uppercase;letter-spacing:.06em;opacity:.8}\
.ex-day__num{font-size:26px;font-weight:800;line-height:1.1;font-variant-numeric:tabular-nums}\
.ex-day__num--tba{font-size:var(--fs-md)}\
.ex-day__list{flex:1;min-width:0;display:flex;flex-direction:column;gap:var(--space-sm)}\
.ex-day__when{display:flex;min-height:22px;align-items:center}\
.ex-item{display:flex;flex-direction:column;gap:6px;padding:var(--space-md) var(--space-lg);border-radius:var(--radius-md);background:var(--c-surface);border:1px solid var(--c-border)}\
.ex-day--today .ex-item{border-color:var(--c-primary)}\
.ex-item__actions{display:flex;justify-content:flex-end;margin-top:2px}\
.ex-item__title{font-size:16px;font-weight:700;line-height:1.3;overflow-wrap:anywhere}\
.ex-item__tags{display:flex;align-items:center;gap:var(--space-sm);flex-wrap:wrap}\
.ex-item__code{font-size:var(--fs-sm);font-weight:600;color:var(--c-text-secondary);letter-spacing:.02em}\
.ex-item__line{display:flex;align-items:center;gap:6px;font-size:var(--fs-md);color:var(--c-text-secondary)}";
