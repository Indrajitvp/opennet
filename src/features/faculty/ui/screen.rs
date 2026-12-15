//! Faculty screen: search, school filter chips, a position-sorted list with
//! photos, and a profile sheet per member.

use dioxus::prelude::*;

use crate::features::faculty::service::{self, Faculty};
use crate::ui::layout::{use_toast, Screen, TopBar};
use crate::ui::primitives::{
    Avatar, AvatarSize, Badge, Button, ButtonVariant, Card, EmptyState, FieldKind, IconName, Sheet,
    Skeleton, Stack, Text, TextField, TextVariant,
};
use crate::ui::theme::{Space, Tone};
use crate::ui::{ChipOption, ChipRow};

/// Most rows rendered at once; searching or a school filter narrows the rest.
const MAX_ROWS: usize = 150;

/// Chip key for "every school".
const ALL: &str = "__all";

/// Shows the saved directory at once (a month-long disk cache, see
/// `service`); with none saved, fetches it. A copy older than a month is
/// still shown while a quiet background check runs: a complete result
/// replaces it, a failed or half-done one is dropped without a word. Then
/// filters as the user types or picks a school; tapping a row opens the
/// profile sheet. States: Loading (Skeleton), Failed (`EmptyState` + Retry),
/// no match (`EmptyState`), Ready.
#[component]
pub fn FacultyScreen() -> Element {
    let saved = use_hook(service::cached);
    let mut all = use_signal({
        let saved = saved.clone();
        move || saved.map(|d| d.members.as_ref().clone())
    });
    let mut loading = use_signal(|| all.peek().is_none());
    let mut error = use_signal(|| None::<String>);
    let mut query = use_signal(String::new);
    let mut school = use_signal(|| None::<String>);
    let mut open = use_signal(|| None::<Faculty>);

    // Foreground fetch: nothing saved yet, or Retry.
    let mut load = move || {
        loading.set(true);
        error.set(None);
        spawn(async move {
            match service::fetch().await {
                Ok(Some(dir)) => all.set(Some(dir.members.as_ref().clone())),
                // The background check is already fetching; it fills the
                // memory copy when done.
                Ok(None) => {
                    if let Some(dir) = service::cached() {
                        all.set(Some(dir.members.as_ref().clone()));
                    }
                }
                Err(e) => error.set(Some(e)),
            }
            loading.set(false);
        });
    };
    use_hook(move || match saved {
        None => load(),
        Some(dir) if dir.stale(service::now_unix()) => {
            spawn(async move {
                match service::fetch().await {
                    Ok(Some(fresh)) => all.set(Some(fresh.members.as_ref().clone())),
                    Ok(None) => {}
                    Err(e) => log::info!("faculty: background check failed, keeping saved: {e}"),
                }
            });
        }
        Some(_) => {}
    });

    let list = all.read().clone();
    let body = if let Some(list) = list.as_ref() {
        let picked = school();
        let matches = service::search(list, &query.read(), picked.as_deref());
        let total = matches.len();
        let mut options = vec![ChipOption {
            key: ALL.to_string(),
            label: "All schools".to_string(),
            count: u32::try_from(list.len()).ok(),
        }];
        options.extend(
            service::schools(list)
                .into_iter()
                .map(|(name, n)| ChipOption {
                    label: service::school_short(&name).to_string(),
                    key: name,
                    count: Some(n),
                }),
        );
        let selected = vec![picked.clone().unwrap_or_else(|| ALL.to_string())];
        let chips = rsx! {
            ChipRow {
                options,
                selected,
                onchange: move |keys: Vec<String>| {
                    let key = keys.into_iter().next();
                    school.set(key.filter(|k| k != ALL));
                },
            }
        };
        if matches.is_empty() {
            rsx! {
                {chips}
                EmptyState {
                    icon: IconName::Search,
                    title: "No matches",
                    message: "Try a different name, subject or school.",
                }
            }
        } else {
            let shown: Vec<Faculty> = matches.into_iter().take(MAX_ROWS).collect();
            let more = total.saturating_sub(shown.len());
            rsx! {
                {chips}
                Text { variant: TextVariant::Caption, muted: true,
                    "{total} faculty · senior positions first"
                }
                Card { padded: false,
                    for m in shown {
                        FacultyRow { key: "{m.id}", member: m.clone(), onopen: move |m| open.set(Some(m)) }
                    }
                }
                if more > 0 {
                    Text { variant: TextVariant::Caption, muted: true,
                        "{more} more. Search or pick a school to narrow the list."
                    }
                }
            }
        }
    } else if loading() {
        rsx! {
            Card { Skeleton { height: 48, lines: 6 } }
        }
    } else {
        rsx! {
            EmptyState {
                icon: IconName::Users,
                title: "Couldn't load the directory",
                message: error().unwrap_or_else(|| "Check your connection and try again.".into()),
                tone: Tone::Danger,
                action_label: "Retry",
                on_action: move |()| load(),
            }
        }
    };

    rsx! {
        Screen {
            header: rsx! { TopBar { title: "Faculty", back: true } },
            Stack { gap: Space::Md,
                TextField {
                    placeholder: "Search name, subject or school",
                    value: query(),
                    kind: FieldKind::Text,
                    oninput: move |v: String| query.set(v),
                }
                {body}
            }
            if let Some(member) = open() {
                FacultySheet { member, on_close: move |()| open.set(None) }
            }
        }
    }
}

/// Photo, name and "designation · department".
#[component]
fn FacultyRow(member: Faculty, onopen: EventHandler<Faculty>) -> Element {
    let role = service::role_line(&member);
    let m = member.clone();
    rsx! {
        div {
            class: "ui-press",
            role: "button",
            style: "display:flex;align-items:center;gap:12px;padding:10px 16px;border-bottom:1px solid var(--c-border);cursor:pointer",
            onclick: move |_| onopen.call(m.clone()),
            Avatar { name: member.name.clone(), src: member.photo_url.clone(), size: AvatarSize::Md }
            div { style: "display:flex;flex-direction:column;gap:2px;min-width:0;flex:1",
                Text { variant: TextVariant::Body, truncate: true, "{member.name}" }
                Text { variant: TextVariant::Caption, muted: true, truncate: true, "{role}" }
            }
            span { style: "color:var(--c-text-muted);font-size:20px", "›" }
        }
    }
}

/// Full profile: photo, role, school, contact, qualifications, interests,
/// ORCID and the page it came from.
#[component]
fn FacultySheet(member: Faculty, on_close: EventHandler<()>) -> Element {
    let toast = use_toast();
    let open_url = move |url: String| {
        if webbrowser::open(&url).is_err() {
            toast.show("Couldn't open the link", Tone::Danger);
        }
    };
    let mail = member.email.clone();
    let orcid = member.orcid_url.clone();
    let source = member.source_url.clone();
    rsx! {
        Sheet { open: true, on_close, title: "Faculty profile",
            Stack { gap: Space::Lg,
                div { style: "display:flex;align-items:center;gap:16px",
                    Avatar { name: member.name.clone(), src: member.photo_url.clone(), size: AvatarSize::Lg }
                    Stack { gap: Space::Xs,
                        Text { variant: TextVariant::Heading, "{member.name}" }
                        if !member.designation.is_empty() {
                            Text { variant: TextVariant::Body, "{member.designation}" }
                        }
                        if !member.department.is_empty() {
                            Text { variant: TextVariant::Caption, muted: true, "{member.department}" }
                        }
                        if !member.school.is_empty() {
                            Text { variant: TextVariant::Caption, muted: true, "{member.school}" }
                        }
                    }
                }
                if let Some(addr) = mail {
                    Stack { gap: Space::Xs,
                        Text { variant: TextVariant::Label, muted: true, "Email" }
                        Text { variant: TextVariant::Body, "{addr}" }
                        Button {
                            label: "Send an email",
                            icon: IconName::Bell,
                            variant: ButtonVariant::Secondary,
                            full_width: true,
                            onclick: move |_| open_url(format!("mailto:{addr}")),
                        }
                    }
                }
                if !member.qualifications.is_empty() {
                    Stack { gap: Space::Xs,
                        Text { variant: TextVariant::Label, muted: true, "Qualifications" }
                        for (i, q) in member.qualifications.iter().enumerate() {
                            Text { key: "{i}", variant: TextVariant::Body, "{q}" }
                        }
                    }
                }
                if !member.areas_of_interest.is_empty() {
                    Stack { gap: Space::Xs,
                        Text { variant: TextVariant::Label, muted: true, "Areas of interest" }
                        div { style: "display:flex;flex-wrap:wrap;gap:6px",
                            for (i, t) in member.areas_of_interest.iter().enumerate() {
                                Badge { key: "{i}", label: t.clone(), tone: Tone::Primary }
                            }
                        }
                    }
                }
                Stack { gap: Space::Sm,
                    if let Some(url) = orcid {
                        Button {
                            label: "ORCID profile",
                            icon: IconName::User,
                            variant: ButtonVariant::Ghost,
                            full_width: true,
                            onclick: move |_| open_url(url.clone()),
                        }
                    }
                    if !source.is_empty() {
                        Button {
                            label: "View on sastra.edu",
                            icon: IconName::Compass,
                            variant: ButtonVariant::Ghost,
                            full_width: true,
                            onclick: move |_| open_url(source.clone()),
                        }
                    }
                }
            }
        }
    }
}
