//! Router layout wrapping every in-app route.

use dioxus::prelude::*;

use super::app_tab::{AppTab, TabVisibility};
use super::back_nav::{resolve_back, BackAction, EXIT_WINDOW_MS};
use super::offline_banner::{use_online, OfflineBanner};
use super::route::Route;
use super::tab_bar::TabBar;
use super::toast_host::{use_toast, ToastHost};
use crate::features::account::use_account;
use crate::features::auth::logic::session_redirect;
use crate::features::auth::ui::{CredentialsDialog, RedirectTo};
use crate::features::auth::use_auth;
use crate::features::student_details::ui::DetailsPrompt;
use crate::ui::primitives::OverlayStack;
use crate::ui::theme::Tone;

/// Smoothly scrolls the visible screen body back to the top.
fn scroll_to_top() {
    document::eval(
        "document.querySelector('.ui-screen__body')?.scrollTo({top:0,behavior:'smooth'})",
    );
}

/// Android hardware back. The WebView only handles back itself when its own
/// history can go back, otherwise the activity closes. The router keeps its
/// history in memory, so this keeps one sentinel entry on the WebView history:
/// a back press pops it (`popstate`), we tell Rust, and Rust re-adds it unless
/// the press armed "press again to exit" (then the next press within the window
/// finds no entry and Android closes the app).
const BACK_JS: &str = r"
window.__obArm = function () {
  if (!(history.state && history.state.opennetBack)) history.pushState({ opennetBack: 1 }, '');
};
window.__obSend = function () { dioxus.send('back'); };
if (!window.__obInstalled) {
  window.__obInstalled = true;
  window.addEventListener('popstate', function () { if (window.__obSend) window.__obSend(); });
}
window.__obArm();
await new Promise(function () {});
";

const REARM_JS: &str = "if (window.__obArm) window.__obArm();";

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Listens for back presses for as long as the shell is mounted.
fn use_back_handler() {
    let overlays = use_context::<OverlayStack>();
    let toast = use_toast();
    let router = dioxus::router::router();
    let nav = navigator();
    use_future(move || async move {
        let mut eval = document::eval(BACK_JS);
        let mut last_press = None;
        while eval.recv::<String>().await.is_ok() {
            let route: Route = router.current();
            let now = now_ms();
            let action = resolve_back(
                overlays.is_open(),
                &route,
                nav.can_go_back(),
                last_press,
                now,
            );
            match action {
                BackAction::CloseOverlay => overlays.close_top(),
                BackAction::Pop => nav.go_back(),
                BackAction::GoHome => {
                    nav.replace(Route::Home {});
                }
                BackAction::ArmExit => {
                    last_press = Some(now);
                    toast.show("Press back again to exit", Tone::Neutral);
                    document::eval(&format!(
                        "setTimeout(function () {{ {REARM_JS} }}, {EXIT_WINDOW_MS});"
                    ));
                    continue;
                }
                // The OS closes the app on the unarmed press; nothing to do.
                BackAction::Exit => continue,
            }
            document::eval(REARM_JS);
        }
    });
}

/// Only mounted after the session redirect. Wake the listener on cold and
/// warm starts. A stale JS callback after unmount cannot consume a tap.
#[component]
fn WidgetLanding() -> Element {
    let nav = navigator();
    use_future(move || async move {
        let mut taps = document::eval(
            "window.__opennetWidget = () => dioxus.send(true);
             window.__opennetWidget();
             await new Promise(() => {});",
        );
        while taps.recv::<bool>().await.is_ok() {
            let mut tap =
                document::eval("dioxus.send(window.OpennetAndroid?.takeWidgetTap?.() || '');");
            match tap.recv::<String>().await.as_deref() {
                Ok("attendance") => {
                    nav.replace(Route::Attendance {});
                }
                Ok("timetable") => {
                    nav.replace(Route::Timetable {});
                }
                Ok(other) => {
                    if let Some(landing) = crate::features::mess::widget::parse(other) {
                        if let Some(request) = landing.request {
                            crate::features::mess::widget::submit(request);
                        }
                        nav.replace(Route::Home {});
                    }
                }
                _ => {}
            }
        }
    });
    rsx! {}
}

/// Persistent chrome around `Outlet::<Route>`:
/// - `OfflineBanner` at the top (only when offline).
/// - the routed screen.
/// - `TabBar` at the bottom, shown only on tab-root routes.
/// - `ToastHost` overlay.
///
/// - the session redirect to `Route::Login` (`auth::logic::session_redirect`)
///   and the hard-failure `CredentialsDialog`.
/// - the student-details sheet (`DetailsPrompt`), shown once after sign-in
///   and whenever Settings opens it.
///
/// - Android back (`use_back_handler` + `back_nav::resolve_back`): closes a
///   sheet, pops a pushed screen, returns to Home, then double-press to exit.
///
/// - app-wide change toasts: new internal marks, exam schedule changes and fee
///   changes toast on whichever screen is open (`use_change_toasts`).
///
/// Not wired yet: foreground `RefreshRegistry::refresh_all`.
#[component]
pub fn AppShell() -> Element {
    let route = use_route::<Route>();
    let auth = use_auth();
    let account = use_account();
    let online = use_online();
    // Until portal data is wired in, every tab is shown.
    let visibility = TabVisibility {
        has_attendance: true,
    };
    let is_root = route.is_tab_root();
    let active = route.tab();

    use_back_handler();
    use_change_toasts();
    // Android keeps alarms and the campus geofence across restarts; refresh
    // them on launch and whenever Google sign-in changes (presence needs it).
    // Every launch, until allowed: roll-call and daily notifications need it
    // (Kotlin asks only when not granted; Android itself stops showing the
    // prompt after two refusals). The map asks for location when it opens.
    use_hook(|| {
        document::eval(
            "window.OpennetAndroid && window.OpennetAndroid.requestNotifications && window.OpennetAndroid.requestNotifications();",
        );
    });
    // The roll-call time follows your details (hostel + gender).
    let details = crate::features::student_details::use_details();
    use_effect(move || {
        use crate::background::prefs::{self, RollCall};
        let signed_in = account.signed_in();
        let stored = prefs::load();
        let next = if !auth.logged_in() {
            stored.resolve(None)
        } else if let Some(d) = details.get() {
            stored.resolve(RollCall::for_student(d.residence, d.gender))
        } else {
            stored // details still loading: keep what was worked out last time
        };
        if next != stored {
            if let Err(e) = prefs::save(next) {
                log::warn!("background prefs: {e}");
            }
        }
        prefs::push_schedule(next, signed_in);
    });
    // Campus sharing on: ask for location "Allow all the time" on every
    // launch until it is granted (Kotlin does nothing once it is, and sends
    // the user to Settings when Android stops showing its prompt). Once per
    // launch, as soon as Google sign-in is known.
    let mut asked_location = use_signal(|| false);
    use_effect(move || {
        if account.signed_in()
            && crate::background::prefs::load().campus_presence
            && !*asked_location.peek()
        {
            asked_location.set(true);
            crate::background::prefs::request_background_location();
        }
    });
    // Any navigation (including during the exit window) re-adds the sentinel.
    use_effect(use_reactive!(|route| {
        let _ = &route;
        document::eval(REARM_JS);
    }));

    let onselect = move |tab: AppTab| {
        let nav = navigator();
        if Some(tab) != active {
            nav.replace(tab.root());
        } else if is_root {
            scroll_to_top();
        } else if nav.can_go_back() {
            nav.go_back();
        } else {
            nav.replace(tab.root());
        }
    };

    let mut class = String::from("ui-shell");
    if !is_root {
        class.push_str(" ui-shell--detail");
    }
    if !online() {
        class.push_str(" ui-shell--offline");
    }

    // Signed out: nothing of the shell renders, the user goes to Login.
    if let Some(to) = session_redirect(&route, account.passed_welcome(), auth.logged_in()) {
        return rsx! { RedirectTo { to } };
    }

    rsx! {
        div { class,
            if cfg!(all(target_os = "android", not(feature = "farewell"))) && auth.logged_in() {
                WidgetLanding {}
            }
            OfflineBanner {}
            main { class: "ui-shell__main",
                Outlet::<Route> {}
                ToastHost {}
                CredentialsDialog {}
                DetailsPrompt {}
            }
            if is_root {
                TabBar { tabs: visibility.visible_tabs(), active, onselect }
            }
        }
    }
}

/// Portal news on any screen: new internal marks, exam schedule changes and
/// fee changes (new dues, due dates, payments) each show a toast. The exam and
/// fee contexts live here, so their screens read them instead of creating
/// their own.
fn use_change_toasts() {
    crate::features::internal_marks::state::use_new_marks_toasts();
    crate::features::exam_schedule::state::use_exam_schedule_provider();
    crate::features::fees::state::use_fees_provider();
}

pub(crate) const CSS: &str =
    ".ui-shell{position:absolute;inset:0;display:flex;flex-direction:column;overflow:hidden}\
.ui-shell__main{flex:1;min-height:0;position:relative;display:flex;flex-direction:column}";
