//! Map friends: ghost mode, your invite code, add a friend by code, and the
//! friend list with remove.

use std::rc::Rc;

use dioxus::prelude::*;

use super::map_view::CAMPUS_GEOJSON;
use crate::features::account::state::use_account;
use crate::features::campus_map::presence::{self, FriendPresence, Invite};
use crate::features::campus_map::zones::ZoneIndex;
use crate::features::share::{copy_to_clipboard, whatsapp_url};
use crate::ui::layout::{use_toast, Route, Screen, TopBar};
use crate::ui::primitives::{
    Button, ButtonVariant, Card, ConfirmDialog, IconName, ListRow, Section, Stack, Switch, Text,
    TextField, TextVariant,
};
use crate::ui::theme::{Space, Tone};

const CSS: &str = "\
.mf-code{font:700 32px/1.2 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;letter-spacing:0.12em;text-align:center;color:var(--c-text);padding:var(--space-sm) 0;user-select:all;-webkit-user-select:all}\
.mf-row{display:flex;gap:var(--space-sm)}\
.mf-row>*{flex:1}";

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

/// "valid for 23 h" / "valid for 40 min" / "expired".
fn valid_for(expires_at: i64, now: i64) -> String {
    let left = expires_at - now;
    if left <= 0 {
        "expired".to_owned()
    } else if left >= 3600 {
        format!("valid for {} h, one friend", left / 3600)
    } else {
        format!("valid for {} min, one friend", (left / 60).max(1))
    }
}

#[component]
pub fn MapFriendsScreen() -> Element {
    let account = use_account();
    let toast = use_toast();
    let index = use_hook(|| {
        Rc::new(ZoneIndex::from_geojson(CAMPUS_GEOJSON).expect("bundled campus.geojson is valid"))
    });

    let mut friends = use_signal(Vec::<FriendPresence>::new);
    let mut loaded = use_signal(|| false);
    let mut load_error = use_signal(|| None::<String>);
    let mut invite = use_signal(|| None::<Invite>);
    let mut inviting = use_signal(|| false);
    let mut code_input = use_signal(String::new);
    let mut code_error = use_signal(|| None::<String>);
    let mut adding = use_signal(|| false);
    let mut removing = use_signal(|| None::<FriendPresence>);
    let mut remove_busy = use_signal(|| false);
    let mut sharing_busy = use_signal(|| false);

    let reload = move || {
        spawn(async move {
            match presence::friends(account).await {
                Ok(list) => {
                    friends.set(presence::sorted(list));
                    load_error.set(None);
                }
                Err(e) => load_error.set(Some(e.message())),
            }
            loaded.set(true);
        });
    };
    use_hook(move || {
        if account.signed_in() {
            reload();
        }
    });

    let mut new_invite = move |()| {
        inviting.set(true);
        spawn(async move {
            match presence::create_invite(account).await {
                Ok(i) => invite.set(Some(i)),
                Err(e) => toast.show(e.message(), Tone::Danger),
            }
            inviting.set(false);
        });
    };

    let mut add_friend = move || {
        let Some(code) = presence::normalize_code(&code_input.peek()) else {
            code_error.set(Some(
                "Codes are 8 letters and digits, like K7QX 2M9P.".into(),
            ));
            return;
        };
        code_error.set(None);
        adding.set(true);
        spawn(async move {
            match presence::redeem_invite(account, &code).await {
                Ok(Some(name)) => {
                    let who = if name.is_empty() {
                        "your friend".to_owned()
                    } else {
                        name
                    };
                    toast.show(format!("You and {who} are now friends"), Tone::Success);
                    code_input.set(String::new());
                    reload();
                }
                Ok(None) => code_error.set(Some(
                    "That code is wrong, already used or expired. Ask for a new one.".into(),
                )),
                Err(e) => code_error.set(Some(e.message())),
            }
            adding.set(false);
        });
    };

    let set_sharing = move |on: bool| {
        sharing_busy.set(true);
        spawn(async move {
            match presence::set_sharing(account, on).await {
                Ok(()) => {
                    account.reload_profile().await;
                    toast.show(
                        if on {
                            "Friends can see which building you're in"
                        } else {
                            "Ghost mode: friends can't see you"
                        },
                        Tone::Success,
                    );
                }
                Err(e) => toast.show(e.message(), Tone::Danger),
            }
            sharing_busy.set(false);
        });
    };

    let confirm_remove = move |()| {
        let Some(f) = removing.peek().clone() else {
            return;
        };
        remove_busy.set(true);
        spawn(async move {
            match presence::remove_friend(account, &f.id).await {
                Ok(()) => {
                    friends.write().retain(|x| x.id != f.id);
                    toast.show(format!("Removed {}", f.name), Tone::Success);
                }
                Err(e) => toast.show(e.message(), Tone::Danger),
            }
            remove_busy.set(false);
            removing.set(None);
        });
    };

    let header = rsx! { TopBar { title: "Map friends", back: true } };

    if !account.signed_in() {
        return rsx! {
            Screen { header,
                Card {
                    Stack { gap: Space::Sm,
                        Text { variant: TextVariant::Heading, "Sign in to add friends" }
                        Text { variant: TextVariant::Caption,
                            "Friends on the map use your Google account. Sign in from Settings, then come back here."
                        }
                        Button {
                            label: "Open settings",
                            variant: ButtonVariant::Secondary,
                            full_width: true,
                            onclick: move |_| { navigator().push(Route::Settings {}); },
                        }
                    }
                }
            }
        };
    }

    let sharing = account.profile().is_none_or(|p| p.sharing);
    let now = now_secs();
    let rows = friends.read().clone().into_iter().map(|f| {
        let place = f
            .zone_id
            .as_deref()
            .and_then(|code| {
                crate::features::campus_map::grid::SharedPlace::from_code(&index, code)
            })
            .map(|p| p.label().to_owned());
        let subtitle = match (place, f.updated_at) {
            (Some(p), Some(t)) => format!("{p} · {}", presence::ago(t, now)),
            (Some(p), None) => p,
            (None, _) => presence::no_place_label(&f).to_owned(),
        };
        let name = if f.name.is_empty() {
            "Friend".to_owned()
        } else {
            f.name.clone()
        };
        let target = f.clone();
        rsx! {
            ListRow {
                key: "{f.id}",
                title: name.clone(),
                subtitle,
                initial: presence::initial(&name),
                trailing: rsx! {
                    Button {
                        icon: IconName::Close,
                        aria_label: "Remove {name}",
                        variant: ButtonVariant::Ghost,
                        onclick: move |_| removing.set(Some(target.clone())),
                    }
                },
            }
        }
    });
    let count = friends.read().len();
    let removing_name = removing
        .read()
        .as_ref()
        .map_or_else(String::new, |f| f.name.clone());

    rsx! {
        style { {CSS} }
        Screen { header,
            Stack { gap: Space::Lg,
                Card {
                    Stack { gap: Space::Sm,
                        Switch {
                            checked: sharing,
                            label: "Share my building with friends",
                            disabled: sharing_busy(),
                            onchange: set_sharing,
                        }
                        Text { variant: TextVariant::Caption, muted: true,
                            if sharing {
                                "Friends see which building you're in while the map is open. Never your exact location."
                            } else {
                                "Ghost mode is on: friends see nothing. You can still see friends who share."
                            }
                        }
                    }
                }

                Section { title: "Invite a friend",
                    Card {
                        Stack { gap: Space::Sm,
                            if let Some(i) = invite() {
                                div { class: "mf-code", "{presence::display_code(&i.code)}" }
                                Text { variant: TextVariant::Caption, muted: true,
                                    "Send this code to your friend: {valid_for(i.expires_at, now)}."
                                }
                                div { class: "mf-row",
                                    Button {
                                        label: "WhatsApp",
                                        icon: IconName::Users,
                                        onclick: {
                                            let url = whatsapp_url(&presence::invite_message(&i.code));
                                            move |_| {
                                                if webbrowser::open(&url).is_err() {
                                                    toast.show("Couldn't open WhatsApp", Tone::Danger);
                                                }
                                            }
                                        },
                                    }
                                    Button {
                                        label: "Copy",
                                        icon: IconName::FileText,
                                        variant: ButtonVariant::Secondary,
                                        onclick: {
                                            let msg = presence::invite_message(&i.code);
                                            move |_| {
                                                copy_to_clipboard(&msg);
                                                toast.show("Copied. Paste it in any chat.", Tone::Success);
                                            }
                                        },
                                    }
                                }
                            } else {
                                Text { variant: TextVariant::Caption,
                                    "Get a one-time code and send it to a friend. When they enter it, you're friends both ways."
                                }
                                Button {
                                    label: "Get my invite code",
                                    full_width: true,
                                    loading: inviting(),
                                    onclick: move |_| new_invite(()),
                                }
                            }
                        }
                    }
                }

                Section { title: "Add a friend",
                    Card {
                        Stack { gap: Space::Sm,
                            TextField {
                                label: "Friend's code",
                                placeholder: "K7QX 2M9P",
                                value: code_input(),
                                error: code_error(),
                                disabled: adding(),
                                oninput: move |v: String| {
                                    code_input.set(v);
                                    code_error.set(None);
                                },
                                onsubmit: move |()| add_friend(),
                            }
                            Button {
                                label: "Add friend",
                                full_width: true,
                                loading: adding(),
                                disabled: code_input.read().trim().is_empty(),
                                onclick: move |_| add_friend(),
                            }
                        }
                    }
                }

                Section { title: if count > 0 { format!("Friends ({count})") } else { "Friends".to_owned() },
                    if let Some(e) = load_error() {
                        Text { variant: TextVariant::Caption, tone: Tone::Warning, "{e}" }
                    } else if loaded() && count == 0 {
                        Text { variant: TextVariant::Caption, muted: true,
                            "No friends yet. Share your code, or enter one a friend sent you."
                        }
                    } else {
                        Card { padded: false, {rows} }
                    }
                }
            }
            ConfirmDialog {
                open: removing.read().is_some(),
                title: "Remove friend?",
                message: "You and {removing_name} will stop seeing each other on the map. You can add each other again with a new code.",
                confirm_label: "Remove",
                destructive: true,
                busy: remove_busy(),
                on_confirm: confirm_remove,
                on_cancel: move |()| removing.set(None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::valid_for;

    #[test]
    fn validity_text() {
        assert_eq!(valid_for(100, 200), "expired");
        assert_eq!(valid_for(90_000, 3_600), "valid for 24 h, one friend");
        assert_eq!(valid_for(3_000, 600), "valid for 40 min, one friend");
        assert_eq!(valid_for(630, 600), "valid for 1 min, one friend");
    }
}
