//! First screen (step 1 of onboarding): continue with Google. Shown until
//! the app has a Google account (or the user skips it for this run).

use dioxus::prelude::*;

use crate::features::account::use_account;
use crate::features::auth::logic::session_redirect;
use crate::features::auth::ui::{mark_step_done, Onboarding, RedirectTo};
use crate::features::auth::use_auth;
use crate::ui::layout::Route;
use crate::ui::primitives::{Banner, Button, ButtonVariant, Spinner};
use crate::ui::theme::Tone;

/// "Continue with Google" opens Google's account sheet (Android) or the
/// browser; the screen waits until it
/// comes back (or Cancel). Then the redirect moves on to the portal
/// login, or Home when that is already signed in.
#[component]
pub fn Welcome() -> Element {
    let account = use_account();
    let auth = use_auth();
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    // Bumped by Cancel, so a sign-in that finishes later is ignored.
    let mut attempt = use_signal(|| 0u32);

    if let Some(to) = session_redirect(
        &Route::Welcome {},
        account.passed_welcome(),
        auth.logged_in(),
    ) {
        return rsx! { RedirectTo { to } };
    }

    let start = move |()| {
        busy.set(true);
        error.set(None);
        let mine = attempt() + 1;
        attempt.set(mine);
        spawn(async move {
            let result = account.sign_in().await;
            if attempt() != mine {
                return;
            }
            match result {
                Ok(()) => mark_step_done(),
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    };

    rsx! {
        Onboarding {
            step: 1,
            title: "Sign in with Google",
            subtitle: "So your friends can find you on the campus map. Your portal login never leaves this device.",
            if let Some(message) = error() {
                div { class: "ob-pop",
                    Banner { tone: Tone::Danger, message }
                }
            }
            div { class: "ob-item ob__actions", style: "--d:1",
                GoogleButton { busy: busy(), onclick: start }
                if busy() {
                    p { class: "ob__hint ob-pop",
                        "Pick your Google account. If a browser opens instead, finish there and come back."
                    }
                    Button {
                        label: "Cancel",
                        variant: ButtonVariant::Ghost,
                        onclick: move |_| {
                            attempt += 1;
                            busy.set(false);
                        },
                    }
                } else {
                    Button {
                        label: "Skip for now",
                        variant: ButtonVariant::Ghost,
                        onclick: move |_| {
                            mark_step_done();
                            account.skip();
                        },
                    }
                }
            }
        }
    }
}

/// Google's sign-in button (light variant of their branding guidelines):
/// white pill, grey outline, multicolour "G". The mark becomes a spinner
/// while waiting.
#[component]
fn GoogleButton(busy: bool, onclick: EventHandler<()>) -> Element {
    rsx! {
        style { {GOOGLE_CSS} }
        button {
            class: "ob-google ui-press",
            r#type: "button",
            disabled: busy,
            "aria-busy": if busy { "true" },
            onclick: move |_| {
                if !busy {
                    onclick.call(());
                }
            },
            if busy {
                Spinner { size: 20 }
            } else {
                span { class: "ob-google__mark", "aria-hidden": "true", dangerous_inner_html: G_MARK }
            }
            span { if busy { "Waiting for Google…" } else { "Continue with Google" } }
        }
    }
}

/// Google's standard "G" mark (48×48 viewBox).
const G_MARK: &str = r##"<svg viewBox="0 0 48 48" width="20" height="20" xmlns="http://www.w3.org/2000/svg"><path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"/><path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"/><path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"/><path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"/></svg>"##;

/// Fixed colours on purpose: Google's button looks the same in every theme.
const GOOGLE_CSS: &str = "\
.ob-google{display:flex;align-items:center;justify-content:center;gap:12px;width:100%;height:56px;padding:0 var(--space-xl);border-radius:var(--radius-full);background:#FFFFFF;color:#1F1F1F;border:1px solid #747775;font-weight:600;font-size:var(--fs-md);white-space:nowrap;transition:transform 120ms ease,box-shadow 160ms ease,opacity 160ms ease}\
.ob-google:active:not(:disabled){box-shadow:0 1px 6px rgba(0,0,0,.2)}\
.ob-google:disabled{opacity:.8;cursor:default}\
.ob-google__mark{display:flex}\
.ob-google .ui-spinner__ring{border-color:#1F1F1F;border-top-color:transparent}";
