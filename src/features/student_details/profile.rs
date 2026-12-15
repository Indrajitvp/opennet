//! Profile screen (`/profile`): avatar, name, the student's details and the
//! virtual ID card. Details are read from the local store (cache first, no
//! sync on open). The date of birth is write-only: only "Saved" / "Not set"
//! is ever shown. The ID card is the portal's PDF, saved on the device
//! (`id_card`) so it opens offline.

use dioxus::prelude::*;

use super::id_card;
use super::model::{residence_label, Gender};
use super::use_details;
use crate::features::auth::use_auth;
use crate::features::syllabus::ui::viewer::PdfView;
use crate::ui::layout::{Screen, TopBar};
use crate::ui::primitives::{
    Align, Avatar, AvatarSize, Banner, Button, ButtonSize, ButtonVariant, Card, EmptyState,
    IconName, ListRow, Section, Skeleton, Stack, Text, TextVariant,
};
use crate::ui::theme::{Space, Tone};

/// One labelled detail row.
#[derive(Clone, PartialEq)]
struct Detail {
    label: &'static str,
    value: String,
    icon: IconName,
}

#[component]
pub fn ProfileScreen() -> Element {
    let auth = use_auth();
    let details = use_details();
    let student = auth.kit().and_then(|k| k.profile().ok().flatten());
    let header = rsx! { TopBar { title: "Profile", back: true } };

    let Some(student) = student else {
        return rsx! {
            Screen { header,
                EmptyState {
                    icon: IconName::User,
                    title: "No profile yet",
                    message: if auth.logged_in() {
                        "Your details appear after the first sync."
                    } else {
                        "Sign in to see your details."
                    },
                }
            }
        };
    };

    let stored = details.get();
    let name = student.name.clone().unwrap_or_else(|| "Student".to_owned());
    let residence = stored
        .as_ref()
        .and_then(|d| d.residence)
        .or(student.residence)
        .map(|r| residence_label(r).to_owned());
    let mut rows = vec![Detail {
        label: "Register number",
        value: student.reg_number.clone(),
        icon: IconName::User,
    }];
    let optional = [
        ("Programme", student.program.clone(), IconName::Book),
        ("School", student.school.clone(), IconName::Building),
        ("Department", student.department.clone(), IconName::Building),
        (
            "Semester",
            student.current_semester.map(|s| s.to_string()),
            IconName::Calendar,
        ),
        ("Residence", residence, IconName::Building),
        (
            "Gender",
            stored
                .as_ref()
                .and_then(|d| d.gender)
                .map(|g: Gender| g.label().to_owned()),
            IconName::Users,
        ),
    ];
    rows.extend(
        optional
            .into_iter()
            .filter_map(|(label, value, icon)| value.map(|value| Detail { label, value, icon })),
    );
    let dob = if stored.as_ref().is_some_and(|d| d.dob_saved) {
        "Saved, never shown"
    } else {
        "Not set"
    };
    rows.push(Detail {
        label: "Date of birth",
        value: dob.to_owned(),
        icon: IconName::Calendar,
    });

    rsx! {
        Screen { header,
            Stack { gap: Space::Md, align: Align::Center,
                Avatar { name: name.clone(), size: AvatarSize::Lg }
                Text { variant: TextVariant::Heading, "{name}" }
            }
            Card { padded: false,
                for d in rows {
                    ListRow {
                        key: "{d.label}",
                        title: d.label,
                        subtitle: d.value,
                        leading: d.icon,
                    }
                }
            }
            IdCardSection {}
        }
    }
}

/// "Saved on this device · updated today" / "· updated 12 days ago".
fn saved_caption(saved_at: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let when = match now.saturating_sub(saved_at) / 86_400 {
        i64::MIN..=0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        n => format!("{n} days ago"),
    };
    format!("Saved on this device \u{b7} updated {when}")
}

/// The virtual ID card: downloaded the first time, then shown from the
/// device; "Refresh" downloads it again. A failed refresh keeps the saved
/// card and says why above it.
#[component]
fn IdCardSection() -> Element {
    let auth = use_auth();
    let mut saved = use_signal(|| auth.kit().and_then(|k| id_card::saved(&k)));
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let mut download = move || {
        let Some(kit) = auth.kit() else {
            error.set(Some("Sign in to the portal to get your ID card.".into()));
            return;
        };
        if *busy.peek() {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            match id_card::download(&kit).await {
                Ok(_) => saved.set(id_card::saved(&kit)),
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    };
    use_hook(move || {
        if saved.peek().is_none() && auth.logged_in() {
            download();
        }
    });

    let refresh = saved().is_some().then(|| {
        rsx! {
            Button {
                label: if busy() { "Refreshing\u{2026}" } else { "Refresh" },
                icon: IconName::Refresh,
                variant: ButtonVariant::Ghost,
                size: ButtonSize::Sm,
                loading: busy(),
                onclick: move |_| download(),
            }
        }
    });
    let body = match (saved(), error()) {
        (Some((path, at)), err) => {
            // Keyed by the save time: a refreshed card is drawn again.
            let pdf = rsx! {
                PdfView { key: "{at}", path: path.to_string_lossy().into_owned(), info: saved_caption(at) }
            };
            rsx! {
                if let Some(e) = err {
                    Banner { tone: Tone::Warning, message: format!("Couldn't refresh: {e}") }
                }
                {pdf}
            }
        }
        (None, _) if busy() => rsx! {
            Card {
                Stack { gap: Space::Sm,
                    Text { muted: true, "Downloading your ID card\u{2026}" }
                    Skeleton { height: 120, lines: 1 }
                }
            }
        },
        (None, err) => rsx! {
            EmptyState {
                icon: IconName::User,
                title: "No ID card yet",
                message: err.unwrap_or_else(|| "Download your virtual ID card from the portal to keep it on this device.".into()),
                tone: Tone::Neutral,
                action_label: "Download",
                on_action: move |()| download(),
            }
        },
    };

    rsx! {
        Section { title: "Virtual ID card", action: refresh,
            {body}
        }
    }
}
