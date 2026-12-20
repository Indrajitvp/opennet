use dioxus::prelude::*;

use super::super::model::SectionSpec;
use super::super::state::SettingsState;
use super::campus_check::CampusCheck;
use crate::background::prefs::{self, BackgroundPrefs, RollCall};
use crate::features::account::use_account;
use crate::features::student_details::use_details;
use crate::ui::primitives::{Card, ListRow, Section, Switch};
use crate::ui::theme::Tone;
use crate::ui::IconName;

/// Notifications that arrive while the app is closed (Android): hostel
/// roll-call reminders, the evening attendance summary, exam reminders, and campus presence
/// for friends. Each change is saved, handed to Android and, the first time,
/// asks for the permission it needs.
#[component]
pub fn NotificationsSection(spec: SectionSpec, state: SettingsState) -> Element {
    let account = use_account();
    let details = use_details();
    let for_student = details
        .get()
        .and_then(|d| RollCall::for_student(d.residence, d.gender));
    let mut bg = use_signal(prefs::load);
    let mut checking = use_signal(|| false);
    let toast = state.toast;
    let mut update = move |change: &dyn Fn(&mut BackgroundPrefs)| {
        let mut next = *bg.peek();
        change(&mut next);
        let next = next.resolve(for_student);
        if let Err(e) = prefs::save(next) {
            toast.show(e, Tone::Danger);
            return;
        }
        bg.set(next);
        prefs::request_permissions(next);
        prefs::push_schedule(next, account.signed_in());
    };
    let current = bg();
    let rollcall_note = match (details.get(), for_student) {
        (_, Some(rc)) => format!(
            "Before the {} roll call ({}), if the hostel log doesn't show you in",
            rc.label(),
            if rc == RollCall::Girls {
                "girls' hostels"
            } else {
                "boys' hostels"
            }
        ),
        (Some(d), None) if d.residence == Some(sastrakit::Residence::DayScholar) => {
            "Day scholars have no roll call".to_owned()
        }
        _ => "Needs hostel and gender: Account → Hostel, gender & date of birth".to_owned(),
    };
    let presence_note = if account.signed_in() {
        "Friends see your building, even with the app closed"
    } else {
        "Sign in with Google (Account, above) first"
    };

    rsx! {
        Section { title: spec.title,
            Card { padded: false,
                ListRow {
                    title: "Hostel roll call",
                    subtitle: rollcall_note,
                    leading: IconName::Building,
                    trailing: rsx! {
                        Switch {
                            checked: current.rollcall_reminders && for_student.is_some(),
                            label: "Hostel roll call",
                            disabled: for_student.is_none(),
                            onchange: move |v: bool| update(&|p| p.rollcall_reminders = v),
                        }
                    },
                }
                ListRow {
                    title: "Daily attendance",
                    subtitle: "Present, absent and not updated, between 5:30 and 6 PM",
                    leading: IconName::Bell,
                    trailing: rsx! {
                        Switch {
                            checked: current.daily_summary,
                            label: "Daily attendance",
                            onchange: move |v: bool| update(&|p| p.daily_summary = v),
                        }
                    },
                }
                ListRow {
                    title: "Exam reminders",
                    subtitle: "The evening before an exam and 3 days ahead, including dates you set",
                    leading: IconName::Clipboard,
                    trailing: rsx! {
                        Switch {
                            checked: current.exam_reminders,
                            label: "Exam reminders",
                            onchange: move |v: bool| update(&|p| p.exam_reminders = v),
                        }
                    },
                }
                ListRow {
                    title: "Share my building on campus",
                    subtitle: presence_note,
                    leading: IconName::Map,
                    trailing: rsx! {
                        Switch {
                            checked: current.campus_presence,
                            label: "Share my building on campus",
                            disabled: !account.signed_in(),
                            onchange: move |v: bool| update(&|p| p.campus_presence = v),
                        }
                    },
                }
                if current.campus_presence && account.signed_in() {
                    ListRow {
                        title: "Check campus sharing",
                        subtitle: "Permissions, phone location, geofence and the last share",
                        leading: IconName::Check,
                        value: if checking() { "Hide" } else { "Check" },
                        chevron: false,
                        onclick: move |_| checking.toggle(),
                    }
                    if checking() {
                        CampusCheck {}
                    }
                }
            }
        }
    }
}
