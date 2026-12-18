//! Portal sign-in (step 2 of onboarding). The captcha is solved on-device by sastrakit, so there is
//! no captcha field.

use dioxus::prelude::*;

use super::onboarding::Onboarding;
use super::redirect::RedirectTo;
use crate::features::account::use_account;
use crate::features::auth::logic::{can_submit, session_redirect, SIGNING_IN_STATUS};
use crate::features::auth::{service, use_auth};
use crate::ui::layout::Route;
use crate::ui::primitives::{Banner, Button, ButtonSize, ButtonVariant, FieldKind, TextField};
use crate::ui::theme::Tone;

/// Register number (prefilled with the last one used), password with a
/// show/hide toggle, and a Sign in button with a busy state. A successful
/// sign-in flips `logged_in`, and the redirect below moves to Home.
#[component]
pub fn Login() -> Element {
    let auth = use_auth();
    let account = use_account();
    let adding = auth.adding_account();
    // A new account starts blank instead of the last register number.
    let mut reg_no = use_signal(move || {
        if adding {
            String::new()
        } else {
            service::load_last_reg_no()
        }
    });
    let mut password = use_signal(String::new);
    let mut show_password = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let mut submit = move |()| {
        if !can_submit(&reg_no(), &password(), busy()) {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            let result = auth.sign_in(&reg_no(), &password()).await;
            match result {
                Ok(()) => password.set(String::new()),
                Err(failure) => error.set(Some(failure.message())),
            }
            busy.set(false);
        });
    };

    if let Some(to) = session_redirect(&Route::Login {}, account.passed_welcome(), auth.logged_in())
    {
        return rsx! { RedirectTo { to } };
    }

    let pw_kind = if show_password() {
        FieldKind::Text
    } else {
        FieldKind::Password
    };
    let toggle_label = if show_password() { "Hide" } else { "Show" };
    let (step, title) = if adding {
        (0, "Add account")
    } else {
        (2, "Sign in to the portal")
    };
    rsx! {
        Onboarding {
            step,
            title,
            subtitle: "Use your SASTRA student portal login. It stays on this device.",
            div { class: "ob-item", style: "--d:1",
                TextField {
                    label: "Register number",
                    value: reg_no(),
                    kind: FieldKind::Number,
                    disabled: busy(),
                    oninput: move |v| reg_no.set(v),
                }
            }
            div { class: "ob-item", style: "--d:2",
                TextField {
                    label: "Password",
                    value: password(),
                    kind: pw_kind,
                    disabled: busy(),
                    oninput: move |v| password.set(v),
                    onsubmit: submit,
                    trailing: rsx! {
                        Button {
                            label: toggle_label,
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            onclick: move |_| show_password.toggle(),
                        }
                    },
                }
            }
            if let Some(message) = error() {
                div { class: "ob-pop",
                    Banner { tone: Tone::Danger, message }
                }
            }
            div { class: "ob-item ob__actions", style: "--d:3",
                Button {
                    label: if busy() { "Signing in…" } else { "Sign in" },
                    size: ButtonSize::Lg,
                    full_width: true,
                    loading: busy(),
                    disabled: !can_submit(&reg_no(), &password(), busy()),
                    onclick: move |_| submit(()),
                }
                if busy() {
                    p { class: "ob__hint ob-pop", "{SIGNING_IN_STATUS}" }
                }
                if adding && !busy() {
                    Button {
                        label: "Cancel",
                        variant: ButtonVariant::Ghost,
                        full_width: true,
                        onclick: move |_| {
                            if let Err(e) = auth.cancel_add_account() {
                                error.set(Some(e));
                            }
                        },
                    }
                }
            }
        }
    }
}
