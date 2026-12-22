//! Top-level component launched from `main`: provider stack + router.

use dioxus::prelude::*;

use super::crash_screen::CrashScreen;
use super::offline_banner::Connectivity;
use super::route::Route;
use super::toast_host::ToastHandle;
use crate::features::account::use_account_provider;
use crate::features::auth::ui::StartupError;
use crate::features::auth::use_auth_provider;
use crate::features::student_details::use_details_provider;
use crate::ui::stylesheet::GlobalStyles;
use crate::ui::theme::ThemeProvider;

/// Phone viewport: no pinch zoom, draw under the notch/gesture bar.
const VIEWPORT: &str =
    "width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover";

/// Root of the app. Provider order (outer → inner), each provided once:
/// 1. `GlobalStyles` (single stylesheet) and `ThemeProvider` (data-theme root).
/// 2. `ErrorBoundary` rendering `CrashScreen` on a render error.
/// 3. Shell contexts: toast queue, connectivity signal, and the auth context
///    (the one sastrakit handle; see `features::auth::state`). `RefreshRegistry`
///    joins when the first feature is wired. Then the student-details context
///    (`features::student_details`), which follows the signed-in account. If sastrakit cannot open, a
///    full-screen `StartupError` replaces the router.
/// 4. `Router::<Route>`.
///
/// Feature state is NOT provided here; features create their own contexts
/// lazily inside their screens.
#[component]
pub fn AppRoot() -> Element {
    use_context_provider(ToastHandle::new);
    use_context_provider(crate::ui::primitives::OverlayStack::new);
    use_context_provider(|| Connectivity {
        online: Signal::new(true),
    });
    let auth = use_auth_provider();
    if cfg!(all(target_os = "android", not(feature = "farewell"))) {
        // Follow the open handle across switches and the signed-in flag
        // across login/logout, including a return to the same legacy slot.
        use_resource(move || async move {
            use sastrakit::{Event, Resource};
            use tokio::sync::broadcast::error::RecvError;
            let kit = auth.kit();
            let signed_in = auth.logged_in();
            crate::background::refresh_widgets(true);
            let Some(kit) = kit.filter(|_| signed_in) else {
                return;
            };
            let mut updates = kit.subscribe();
            loop {
                match updates.recv().await {
                    Ok(Event::ResourceUpdated {
                        resource:
                            Resource::AttendanceSummary | Resource::AttendanceLogs | Resource::Timetable,
                        ..
                    })
                    | Err(RecvError::Lagged(_)) => crate::background::refresh_widgets(false),
                    Err(RecvError::Closed) => break,
                    Ok(_) => {}
                }
            }
        });
    }
    use_account_provider();
    use_details_provider();
    crate::features::app_update::use_update_provider();
    rsx! {
        document::Meta { name: "viewport", content: VIEWPORT }
        GlobalStyles {}
        ThemeProvider {
            ErrorBoundary {
                handle_error: |errors: ErrorContext| {
                    let error = errors.error().map(|e| e.to_string()).unwrap_or_default();
                    rsx! {
                        CrashScreen { error, on_retry: move |()| errors.clear_errors() }
                    }
                },
                if let Some(message) = auth.open_error() {
                    StartupError { message }
                } else {
                    // Keyed by account: switching remounts every screen and
                    // feature context for the new account's data.
                    for id in [auth.active_id()] {
                        Router::<Route> { key: "{id}" }
                    }
                }
            }
        }
    }
}
