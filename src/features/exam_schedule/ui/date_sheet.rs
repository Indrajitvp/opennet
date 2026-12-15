//! "Set exam date" sheet: the date (and FN/AN session) of an exam the portal
//! doesn't schedule, typed from the circular. Opened from a TBA card through
//! `state.editing`; stored by `state::set_date` (`custom`). The evening
//! reminders use it like a portal date.

use dioxus::prelude::*;

use crate::features::exam_schedule::custom::{self, SetDate, SetSession};
use crate::features::exam_schedule::logic;
use crate::features::exam_schedule::model::Exam;
use crate::features::exam_schedule::state::{set_date, use_exam_schedule};
use crate::ui::layout::use_toast;
use crate::ui::theme::Space;
use crate::ui::{
    Button, ButtonVariant, ChipOption, ChipRow, FieldKind, Sheet, Stack, Text, TextField,
    TextVariant, Tone,
};

const FN: &str = "fn";
const AN: &str = "an";
const UNKNOWN: &str = "unknown";

/// Rendered once by the screen; open while `state.editing` holds an exam.
#[component]
pub fn ExamDateSheet() -> Element {
    let (state, _) = use_exam_schedule();
    let Some(exam) = (state.editing)() else {
        return rsx! {};
    };
    // Keyed, so each opening starts from that exam's stored value.
    rsx! { DateForm { key: "{custom::key(&exam.key)}", exam } }
}

#[component]
fn DateForm(exam: Exam) -> Element {
    let (state, _) = use_exam_schedule();
    let toast = use_toast();
    let today = (state.today)();
    let stored = custom::lookup(&state.custom.peek(), &exam.key, today).cloned();
    let mut date = use_signal(|| stored.as_ref().map(|s| s.date.clone()).unwrap_or_default());
    let mut session = use_signal(|| match stored.as_ref().and_then(|s| s.session) {
        Some(SetSession::Forenoon) => FN,
        Some(SetSession::Afternoon) => AN,
        None => UNKNOWN,
    });
    let mut error = use_signal(|| None::<String>);
    let mut editing = state.editing;
    let close = move |()| editing.set(None);

    let save = {
        let exam = exam.clone();
        move |_| match custom::validate(&date.peek(), today) {
            Err(e) => error.set(Some(e.to_owned())),
            Ok(day) => {
                let value = SetDate {
                    date: custom::iso(day),
                    session: match *session.peek() {
                        FN => Some(SetSession::Forenoon),
                        AN => Some(SetSession::Afternoon),
                        _ => None,
                    },
                };
                match set_date(state, &exam, Some(value)) {
                    Ok(()) => {
                        toast.show(
                            format!("{} on {}", exam.key.course_code, logic::date_label(day)),
                            Tone::Success,
                        );
                        editing.set(None);
                    }
                    Err(e) => error.set(Some(e)),
                }
            }
        }
    };
    let remove = {
        let exam = exam.clone();
        move |_| match set_date(state, &exam, None) {
            Ok(()) => editing.set(None),
            Err(e) => error.set(Some(e)),
        }
    };

    let sessions = vec![
        ChipOption {
            key: FN.into(),
            label: "Forenoon (FN)".into(),
            count: None,
        },
        ChipOption {
            key: AN.into(),
            label: "Afternoon (AN)".into(),
            count: None,
        },
        ChipOption {
            key: UNKNOWN.into(),
            label: "Not given".into(),
            count: None,
        },
    ];

    rsx! {
        Sheet {
            open: true,
            on_close: close,
            title: "Set exam date",
            footer: rsx! {
                Stack { gap: Space::Sm,
                    Button { label: "Save", full_width: true, onclick: save }
                    if stored.is_some() {
                        Button {
                            label: "Remove date",
                            variant: ButtonVariant::Ghost,
                            full_width: true,
                            onclick: remove,
                        }
                    }
                }
            },
            Stack { gap: Space::Md,
                Stack { gap: Space::Xs,
                    Text { variant: TextVariant::Heading, "{exam.course_name}" }
                    Text { variant: TextVariant::Caption, muted: true,
                        "{exam.key.course_code} \u{b7} {logic::kind_label(exam.key.kind)}"
                    }
                }
                Text { muted: true,
                    "The portal doesn't list this exam's date; it comes by circular. Set it here to see it in your schedule and get a reminder the evening before."
                }
                TextField {
                    label: "Exam date",
                    kind: FieldKind::Date,
                    value: date(),
                    error: error(),
                    oninput: move |v: String| {
                        date.set(v);
                        error.set(None);
                    },
                }
                Stack { gap: Space::Xs,
                    Text { variant: TextVariant::Caption, muted: true, "Session" }
                    ChipRow {
                        options: sessions,
                        selected: vec![session().to_string()],
                        wrap: true,
                        onchange: move |keys: Vec<String>| {
                            session.set(match keys.first().map(String::as_str) {
                                Some(FN) => FN,
                                Some(AN) => AN,
                                _ => UNKNOWN,
                            });
                        },
                    }
                }
            }
        }
    }
}
