//! Screen scaffold every feature screen renders as its root.

use dioxus::prelude::*;

/// Whether the enclosing `Screen` has pull-to-refresh; `EmptyState` reads it
/// to show its "Pull down to refresh" hint only where pulling works.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PullRefreshAvailable(pub bool);

/// Full-height column on `bg`:
/// - `header`: usually a `TopBar`; stays fixed while content scrolls, and
///   gets a `surface` fill + hairline once the body is scrolled.
/// - `scroll`: content scrolls (default true); false for full-bleed screens (map).
/// - `padded`: horizontal gutter `Space::Lg` (default true).
/// - `on_refresh`: enables pull-to-refresh on the scrolling body (see
///   `PullRefresh`); `refreshing` docks its spinner and shows a thin progress
///   strip under the header, for at most `refresh_feedback::SPINNER_MAX`:
///   after that the refresh carries on in the background. A pull also
///   watches the sync it starts and toasts the reason if it fails.
/// - `children`: body. The TabBar sits in flow below the screen, so it never
///   covers content.
#[component]
pub fn Screen(
    header: Option<Element>,
    #[props(default = true)] scroll: bool,
    #[props(default = true)] padded: bool,
    on_refresh: Option<EventHandler<()>>,
    #[props(default)] refreshing: bool,
    children: Element,
) -> Element {
    let mut scrolled = use_signal(|| false);
    let refreshing = use_capped(refreshing);
    let on_refresh = on_refresh.map(with_failure_toast);
    let available = PullRefreshAvailable(scroll && on_refresh.is_some());
    let mut pull = use_context_provider(|| Signal::new(available));
    if *pull.peek() != available {
        pull.set(available);
    }
    let header_class = if scrolled() {
        "ui-screen__header ui-screen__header--scrolled"
    } else {
        "ui-screen__header"
    };
    let body_class = if scroll {
        "ui-screen__body ui-screen__body--scroll"
    } else {
        "ui-screen__body"
    };
    // First visit to this route in this run: the content staggers in.
    let entering = use_hook(|| {
        dioxus::router::try_router()
            .is_some_and(|r| crate::ui::motion::first_visit(&r.full_route_string()))
    });
    let content_class = match (padded, entering) {
        (true, true) => "ui-screen__content ui-screen__content--padded ui-enter",
        (true, false) => "ui-screen__content ui-screen__content--padded",
        (false, true) => "ui-screen__content ui-enter",
        (false, false) => "ui-screen__content",
    };
    rsx! {
        div { class: "ui-screen",
            if let Some(h) = header {
                div { class: header_class, {h} }
            }
            if refreshing {
                div { class: "ui-screen__progress" }
            }
            if let (true, Some(on_refresh)) = (scroll, on_refresh) {
                super::PullRefresh {
                    class: body_class,
                    on_refresh,
                    refreshing,
                    on_scrolled: move |past: bool| {
                        if past != *scrolled.peek() {
                            scrolled.set(past);
                        }
                    },
                    div { class: content_class, {children} }
                }
            } else {
                div {
                    class: body_class,
                    onscroll: move |e| {
                        let past = e.data().scroll_top() > 2.0;
                        if past != *scrolled.peek() {
                            scrolled.set(past);
                        }
                    },
                    div { class: content_class, {children} }
                }
            }
        }
    }
}

/// `refreshing`, but false again `SPINNER_MAX` after it turned true.
fn use_capped(refreshing: bool) -> bool {
    let mut shown = use_signal(|| refreshing);
    let mut generation = use_signal(|| 0_u32);
    use_effect(use_reactive!(|refreshing| {
        let current = *generation.peek() + 1;
        generation.set(current);
        shown.set(refreshing);
        if refreshing {
            spawn(async move {
                tokio::time::sleep(super::refresh_feedback::SPINNER_MAX).await;
                if *generation.peek() == current {
                    shown.set(false);
                }
            });
        }
    }));
    refreshing && shown()
}

/// Wraps a screen's refresh: subscribes to sastrakit before the refresh
/// starts, then reports the sync's failure as a toast (one watcher at a time).
fn with_failure_toast(on_refresh: EventHandler<()>) -> EventHandler<()> {
    let auth = crate::features::auth::use_auth();
    let toast = super::use_toast();
    let mut watching = use_signal(|| false);
    EventHandler::new(move |()| {
        let events = (!*watching.peek())
            .then(|| auth.kit())
            .flatten()
            .map(|k| k.subscribe());
        on_refresh.call(());
        if let Some(events) = events {
            watching.set(true);
            spawn(async move {
                super::refresh_feedback::report_failure(events, toast).await;
                watching.set(false);
            });
        }
    })
}

pub(crate) const CSS: &str = ".ui-screen{flex:1;min-height:0;display:flex;flex-direction:column;background:var(--c-bg);animation:ui-fade-in 330ms var(--ease-std)}\
.ui-shell--detail .ui-screen{animation:ui-push-in 450ms var(--ease-out)}\
.ui-screen__header{flex:none;padding-top:var(--safe-top);background:var(--c-bg);position:relative;z-index:2}\
.ui-shell--offline .ui-screen__header{padding-top:0}\
.ui-screen__header--scrolled{background:var(--c-bg)}\
.ui-screen__progress{flex:none;height:2px;background:linear-gradient(90deg,transparent,var(--c-primary),transparent);background-size:50% 100%;background-repeat:no-repeat;animation:ui-progress 1.1s linear infinite}\
.ui-screen__body{flex:1;min-height:0;position:relative;display:flex;flex-direction:column;overflow:hidden}\
.ui-screen__body--scroll{overflow-y:auto;overscroll-behavior:contain;-webkit-overflow-scrolling:touch}\
.ui-screen__content{flex:1;display:flex;flex-direction:column;width:100%}\
.ui-screen__content--padded{gap:var(--space-md);max-width:var(--m-content-max-w);margin:0 auto;flex:none;padding:var(--space-sm) max(var(--space-lg),var(--safe-right)) var(--space-xl) max(var(--space-lg),var(--safe-left))}\
.ui-shell--detail .ui-screen__content--padded{padding-bottom:calc(var(--space-xl) + var(--safe-bottom))}\
@keyframes ui-fade-in{from{opacity:0;transform:translateY(6px)}}\
@keyframes ui-push-in{from{opacity:0;transform:translateX(32px)}}\
@keyframes ui-progress{from{background-position:-50% 0}to{background-position:150% 0}}";
