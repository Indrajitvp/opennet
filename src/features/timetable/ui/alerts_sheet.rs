//! "Class alerts" sheet behind the bell button: the alerts the student set
//! up, and an editor for one (which class, which days, how early, message).
//! The decisions and storage are in `crate::background::class_alerts`.

use dioxus::prelude::*;

use crate::background::class_alerts::{
    self, day_index, lead_label, ClassAlert, CourseChoice, LEADS, MESSAGE_MAX,
};
use crate::features::timetable::logic::{format_hm, weekday_short};
use crate::features::timetable::model::{ClockTime, TEACHING_DAYS};
use crate::ui::theme::{Space, Tone};
use crate::ui::{
    Align, Axis, Button, ButtonVariant, Card, CardVariant, ChipOption, ChipRow, EmptyState, Icon,
    IconName, ListRow, Sheet, Stack, Switch, Text, TextField, TextVariant,
};

/// The alert being edited; `id` is None for a new one.
#[derive(Clone, Debug, PartialEq)]
struct Draft {
    id: Option<u32>,
    code: Option<String>,
    days: Vec<u8>,
    lead: u16,
    message: String,
}

impl Draft {
    fn new() -> Self {
        Self {
            id: None,
            code: None,
            days: Vec::new(),
            lead: 10,
            message: String::new(),
        }
    }

    fn from(alert: &ClassAlert) -> Self {
        Self {
            id: Some(alert.id),
            code: Some(alert.code.clone()),
            days: alert.days.clone(),
            lead: alert.lead_min,
            message: alert.message.clone(),
        }
    }
}

/// `alerts`: the saved ones. `courses`: the weekly timetable's courses.
/// `on_save` gets the whole new list (the screen stores it and re-arms
/// Android's alarms).
#[component]
pub fn ClassAlertsSheet(
    alerts: Vec<ClassAlert>,
    courses: Vec<CourseChoice>,
    on_save: EventHandler<Vec<ClassAlert>>,
    on_close: EventHandler<()>,
) -> Element {
    let mut draft = use_signal(|| None::<Draft>);
    // Back / ✕ in the editor returns to the list.
    let close = move |()| {
        if draft.peek().is_some() {
            draft.set(None);
        } else {
            on_close.call(());
        }
    };

    if let Some(d) = draft() {
        let editing = d.id.is_some();
        let course = d
            .code
            .as_ref()
            .and_then(|c| courses.iter().find(|x| &x.code == c))
            .cloned();
        let can_save = course.is_some() && !d.days.is_empty();
        let save = {
            let alerts = alerts.clone();
            let course = course.clone();
            move |_| {
                let (Some(d), Some(course)) = (draft.peek().clone(), course.clone()) else {
                    return;
                };
                let mut list = alerts.clone();
                let id = d.id.unwrap_or_else(|| {
                    class_alerts::ClassAlerts {
                        alerts: list.clone(),
                        minutes: Vec::new(),
                    }
                    .next_id()
                });
                let mut days = d.days.clone();
                days.sort_unstable();
                let alert = ClassAlert {
                    id,
                    code: course.code.clone(),
                    name: course.name.clone(),
                    days,
                    lead_min: d.lead,
                    message: class_alerts::tidy_message(&d.message),
                    on: true,
                };
                match list.iter_mut().find(|a| a.id == id) {
                    Some(slot) => *slot = alert,
                    None => list.push(alert),
                }
                on_save.call(list);
                draft.set(None);
            }
        };
        let delete = {
            let alerts = alerts.clone();
            move |_| {
                if let Some(id) = draft.peek().as_ref().and_then(|d| d.id) {
                    on_save.call(alerts.iter().filter(|a| a.id != id).cloned().collect());
                }
                draft.set(None);
            }
        };
        let footer = rsx! {
            if editing {
                Button {
                    label: "Delete",
                    variant: ButtonVariant::Ghost,
                    onclick: delete,
                }
            }
            div { style: "flex:1" }
            Button {
                label: "Cancel",
                variant: ButtonVariant::Secondary,
                onclick: move |_| draft.set(None),
            }
            Button {
                label: "Save",
                icon: IconName::Check,
                disabled: !can_save,
                onclick: save,
            }
        };
        return rsx! {
            Sheet {
                open: true,
                on_close: close,
                title: if editing { "Edit alert" } else { "New alert" },
                footer,
                AlertEditor { draft: d, courses, on_change: move |d| draft.set(Some(d)) }
            }
        };
    }

    let footer = rsx! {
        Button {
            label: "Add alert",
            icon: IconName::Plus,
            full_width: true,
            disabled: courses.is_empty(),
            onclick: move |_| draft.set(Some(Draft::new())),
        }
    };
    rsx! {
        Sheet { open: true, on_close: close, title: "Class alerts", footer,
            if alerts.is_empty() {
                EmptyState {
                    icon: IconName::Bell,
                    title: "No class alerts yet",
                    message: if courses.is_empty() {
                        "Your timetable hasn't loaded yet. Pull down on the timetable to refresh, then add an alert."
                    } else {
                        "Get a nudge before the classes you can't miss, like one where your attendance is low."
                    },
                }
            } else {
                Stack { gap: Space::Md,
                    Card { variant: CardVariant::Outlined, padded: false,
                        for a in alerts.iter() {
                            {
                                let alert = a.clone();
                                let in_timetable = courses.iter().any(|c| c.code == a.code);
                                let mut subtitle = if in_timetable {
                                    class_alerts::summary(a)
                                } else {
                                    "Not in your timetable now".to_owned()
                                };
                                if !a.message.is_empty() {
                                    subtitle.push_str(&format!(" · “{}”", a.message));
                                }
                                let toggle = {
                                    let alerts = alerts.clone();
                                    let id = a.id;
                                    move |on: bool| {
                                        let mut list = alerts.clone();
                                        if let Some(x) = list.iter_mut().find(|x| x.id == id) {
                                            x.on = on;
                                        }
                                        on_save.call(list);
                                    }
                                };
                                rsx! {
                                    ListRow {
                                        key: "{a.id}",
                                        leading: IconName::Bell,
                                        title: a.name.clone(),
                                        subtitle,
                                        chevron: false,
                                        trailing: rsx! {
                                            Switch {
                                                checked: a.on,
                                                label: "Alert for {a.name}",
                                                onchange: toggle,
                                            }
                                        },
                                        onclick: move |_| draft.set(Some(Draft::from(&alert))),
                                    }
                                }
                            }
                        }
                    }
                    Text { variant: TextVariant::Caption,
                        "Tap an alert to change it. Alerts follow the academic calendar, so none go out on holidays or cancelled days, and they work with the app closed."
                    }
                }
            }
        }
    }
}

/// The editor body: class, days, how early, message, and a preview.
#[component]
fn AlertEditor(
    draft: Draft,
    courses: Vec<CourseChoice>,
    on_change: EventHandler<Draft>,
) -> Element {
    let course = draft
        .code
        .as_ref()
        .and_then(|c| courses.iter().find(|x| &x.code == c))
        .cloned();
    let day_options: Vec<ChipOption> = course.as_ref().map_or_else(Vec::new, |c| {
        c.meets
            .iter()
            .map(|(day, start)| ChipOption {
                key: day_index(*day).to_string(),
                label: format!("{} {}", weekday_short(*day), format_hm(*start)),
                count: None,
            })
            .collect()
    });
    let lead_options: Vec<ChipOption> = LEADS
        .iter()
        .map(|&m| ChipOption {
            key: m.to_string(),
            label: lead_label(m),
            count: None,
        })
        .collect();
    // What the notification will say, for the first picked day.
    let preview = course.as_ref().map(|c| {
        let start = c
            .meets
            .iter()
            .find(|(day, _)| draft.days.contains(&day_index(*day)))
            .or(c.meets.first())
            .map_or(ClockTime(0), |(_, s)| *s);
        let alert = ClassAlert {
            id: 0,
            code: c.code.clone(),
            name: c.name.clone(),
            days: draft.days.clone(),
            lead_min: draft.lead,
            message: class_alerts::tidy_message(&draft.message),
            on: true,
        };
        class_alerts::notice(&alert, start, None)
    });

    rsx! {
        Stack { gap: Space::Lg,
            Stack { gap: Space::Sm,
                Text { variant: TextVariant::Label, "Class" }
                Card { variant: CardVariant::Outlined, padded: false,
                    for c in courses.iter() {
                        {
                            let picked = draft.code.as_deref() == Some(c.code.as_str());
                            let when: Vec<String> = c
                                .meets
                                .iter()
                                .map(|(d, s)| format!("{} {}", weekday_short(*d), format_hm(*s)))
                                .collect();
                            let check = picked.then(|| rsx! {
                                Icon { name: IconName::Check, tone: Tone::Primary }
                            });
                            let pick = {
                                let draft = draft.clone();
                                let c = c.clone();
                                move |_| {
                                    on_change.call(Draft {
                                        code: Some(c.code.clone()),
                                        // Every day it meets, until the student narrows it.
                                        days: c.meets.iter().map(|(d, _)| day_index(*d)).collect(),
                                        ..draft.clone()
                                    });
                                }
                            };
                            rsx! {
                                ListRow {
                                    key: "{c.code}",
                                    title: c.name.clone(),
                                    subtitle: when.join(" · "),
                                    chevron: false,
                                    trailing: check,
                                    onclick: pick,
                                }
                            }
                        }
                    }
                }
            }
            if course.is_some() {
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Label, "Days" }
                    ChipRow {
                        options: day_options,
                        selected: draft.days.iter().map(u8::to_string).collect::<Vec<_>>(),
                        multi: true,
                        wrap: true,
                        onchange: {
                            let draft = draft.clone();
                            move |keys: Vec<String>| {
                                // Keep the days in week order.
                                let days = TEACHING_DAYS
                                    .iter()
                                    .map(|d| day_index(*d))
                                    .filter(|i| keys.contains(&i.to_string()))
                                    .collect();
                                on_change.call(Draft { days, ..draft.clone() });
                            }
                        },
                    }
                    if draft.days.is_empty() {
                        Text { variant: TextVariant::Caption, tone: Tone::Danger, "Pick at least one day." }
                    }
                }
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Label, "Alert me" }
                    ChipRow {
                        options: lead_options,
                        selected: vec![draft.lead.to_string()],
                        wrap: true,
                        onchange: {
                            let draft = draft.clone();
                            move |keys: Vec<String>| {
                                if let Some(lead) = keys.first().and_then(|k| k.parse().ok()) {
                                    on_change.call(Draft { lead, ..draft.clone() });
                                }
                            }
                        },
                    }
                    Text { variant: TextVariant::Caption,
                        if draft.lead == 0 { "When the class starts." } else { "Before the class starts." }
                    }
                }
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Label, "Message (optional)" }
                    TextField {
                        value: draft.message.clone(),
                        placeholder: "e.g. Attendance is at 72%, don't skip",
                        helper: format!("{}/{MESSAGE_MAX}", draft.message.chars().count()),
                        oninput: {
                            let draft = draft.clone();
                            move |v: String| {
                                let message: String = v.chars().take(MESSAGE_MAX).collect();
                                on_change.call(Draft { message, ..draft.clone() });
                            }
                        },
                    }
                }
                if let Some(n) = preview {
                    Stack { gap: Space::Sm,
                        Text { variant: TextVariant::Label, "Preview" }
                        Card { variant: CardVariant::Tinted,
                            Stack { axis: Axis::Horizontal, gap: Space::Md, align: Align::Start,
                                Icon { name: IconName::Bell, tone: Tone::Primary }
                                Stack { gap: Space::Xs,
                                    Text { variant: TextVariant::Body,
                                        span { style: "font-weight:600", "{n.title}" }
                                    }
                                    for line in n.body.lines() {
                                        Text { variant: TextVariant::Caption, "{line}" }
                                    }
                                }
                            }
                        }
                    }
                }
            } else if courses.is_empty() {
                Text { variant: TextVariant::Caption, "No classes in your timetable yet." }
            }
        }
    }
}
