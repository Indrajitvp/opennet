//! Modal surface: bottom sheet (default on phones) or centred dialog.
//! Replaces every bespoke modal (info, settings, permission prompts, captcha).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use dioxus::prelude::*;

use super::button::{Button, ButtonVariant};
use super::icon::IconName;

/// How long a closed sheet stays mounted for its exit animation (matches CSS).
const EXIT: Duration = Duration::from_millis(300);

static NEXT_DRAG_ID: AtomicU64 = AtomicU64::new(1);

/// Where the sheet appears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetPlacement {
    /// Slides up from the bottom, respects bottom safe-area inset.
    #[default]
    Bottom,
    /// Centred dialog for short confirmations.
    Center,
}

/// Open sheets, innermost last, so Android back can close the topmost one.
/// Provided once by `AppRoot`; each open `Sheet` registers itself while mounted.
#[derive(Clone, Copy)]
pub struct OverlayStack(Signal<Vec<(u64, Option<EventHandler<()>>)>>);

static NEXT_SHEET: AtomicU64 = AtomicU64::new(1);

impl OverlayStack {
    pub fn new() -> Self {
        Self(Signal::new(Vec::new()))
    }

    /// True while any sheet is open.
    pub fn is_open(&self) -> bool {
        !self.0.peek().is_empty()
    }

    /// Closes the topmost sheet (a non-dismissible one swallows the press).
    pub fn close_top(&self) {
        let top = self.0.peek().last().and_then(|(_, h)| *h);
        if let Some(handler) = top {
            handler.call(());
        }
    }
}

impl Default for OverlayStack {
    fn default() -> Self {
        Self::new()
    }
}

/// Registers an open sheet in `OverlayStack` for as long as it is mounted.
#[component]
fn OverlayRegistration(on_close: Option<EventHandler<()>>) -> Element {
    let stack = try_use_context::<OverlayStack>();
    let id = use_hook(move || {
        let id = NEXT_SHEET.fetch_add(1, Ordering::Relaxed);
        if let Some(OverlayStack(mut list)) = stack {
            list.write().push((id, on_close));
        }
        id
    });
    use_drop(move || {
        if let Some(OverlayStack(mut list)) = stack {
            list.write().retain(|(i, _)| *i != id);
        }
    });
    rsx! {}
}

/// Overlay with scrim. Renders nothing when `open` is false, after a short
/// exit animation (the sheet slides down / the dialog scales out).
/// - `open`: visibility (controlled by the caller's signal).
/// - `on_close`: called on scrim tap or close button.
/// - `title`: optional header (with a close button when `dismissible`).
/// - `placement`.
/// - `dismissible`: allow scrim/close button to close (default true; false for
///   blocking flows).
/// - `footer`: optional pinned action row (Buttons).
/// - `children`: scrollable body.
/// Android back closes the topmost dismissible sheet (`OverlayStack`); on a
/// keyboard, Escape does; a bottom sheet also closes when swiped down (from
/// its handle or header, or from its content once scrolled to the top). Focus moves into the sheet when it opens. The
/// scrim covers the screen, so nothing behind it scrolls or takes taps.
#[component]
pub fn Sheet(
    open: bool,
    on_close: EventHandler<()>,
    title: Option<String>,
    #[props(default)] placement: SheetPlacement,
    #[props(default = true)] dismissible: bool,
    footer: Option<Element>,
    children: Element,
) -> Element {
    // Stays mounted for `EXIT` after `open` turns false so the exit can play.
    // `was_open` is read in the render right after closing (before the effect
    // runs); `leaving` holds it for the rest; `round` drops stale timers when
    // the sheet is reopened and closed again quickly.
    let was_open = use_hook(|| Rc::new(Cell::new(open)));
    let round = use_hook(|| Rc::new(Cell::new(0u64)));
    let mut leaving = use_signal(|| false);
    {
        let was_open = was_open.clone();
        use_effect(use_reactive!(|open| {
            let before = was_open.replace(open);
            round.set(round.get() + 1);
            if open {
                leaving.set(false);
            } else if before {
                leaving.set(true);
                let mine = round.get();
                let round = round.clone();
                spawn(async move {
                    tokio::time::sleep(EXIT).await;
                    if round.get() == mine {
                        leaving.set(false);
                    }
                });
            }
        }));
    }
    if !open && !leaving() && !was_open.get() {
        return rsx! {};
    }
    let closing = if open { "" } else { " ui-sheet--closing" };
    let drag_id = use_hook(|| format!("ui-sheet-{}", NEXT_DRAG_ID.fetch_add(1, Ordering::Relaxed)));
    // Swipe-to-close runs in the page (like pull-to-refresh): a round trip to
    // Rust per finger move lags on phones. Rust only hears "dismiss".
    // Attached on every mount: a reopened sheet is a new element.
    let swipe = placement == SheetPlacement::Bottom && dismissible;
    let swipe_script = swipe.then(|| swipe_js(&drag_id));
    let placement_class = match placement {
        SheetPlacement::Bottom => "ui-sheet--bottom",
        SheetPlacement::Center => "ui-sheet--center",
    };
    rsx! {
        if open {
            OverlayRegistration { on_close: dismissible.then_some(on_close) }
        }
        div {
            class: if open { "ui-sheet__scrim" } else { "ui-sheet__scrim ui-sheet__scrim--closing" },
            onclick: move |_| {
                if dismissible && open {
                    on_close.call(());
                }
            },
            div {
                id: "{drag_id}",
                class: "ui-sheet {placement_class}{closing}",
                role: "dialog",
                "aria-modal": "true",
                tabindex: "-1",
                onclick: move |e| e.stop_propagation(),
                onmounted: move |e| {
                    if let Some(js) = &swipe_script {
                        document::eval(js);
                    }
                    async move {
                        let _ = e.set_focus(true).await;
                    }
                },
                onkeydown: move |e| {
                    if e.key() == Key::Escape && dismissible && open {
                        e.stop_propagation();
                        on_close.call(());
                    }
                },
                if swipe {
                    div { class: "ui-sheet__handle", "aria-hidden": "true" }
                    // Clicked by the swipe script when the sheet is flung down.
                    button {
                        class: "ui-sheet__dismiss",
                        r#type: "button",
                        tabindex: "-1",
                        "aria-hidden": "true",
                        onclick: move |_| {
                            if open {
                                on_close.call(());
                            }
                        },
                    }
                }
                if title.is_some() || dismissible {
                    div { class: "ui-sheet__header",
                        if let Some(t) = &title {
                            span { class: "ui-sheet__title", "{t}" }
                        }
                        if dismissible {
                            Button {
                                icon: IconName::Close,
                                aria_label: "Close",
                                variant: ButtonVariant::Ghost,
                                onclick: move |_| on_close.call(()),
                            }
                        }
                    }
                }
                div { class: "ui-sheet__body", {children} }
                if let Some(f) = footer {
                    div { class: "ui-sheet__footer", {f} }
                }
            }
        }
    }
}

/// Swipe-down-to-close for one bottom sheet, attached once. The drag starts
/// on the handle or header, or in the body when it is scrolled to the top;
/// the sheet follows the finger (no resistance), and a release past 90 px or
/// a quick flick clicks `.ui-sheet__dismiss`; otherwise it springs back.
fn swipe_js(id: &str) -> String {
    let id = serde_json::to_string(id).unwrap_or_default();
    format!(
        r#"(function () {{
  const sheet = document.getElementById({id});
  if (!sheet || sheet.__swipe) return;
  sheet.__swipe = true;
  const body = sheet.querySelector('.ui-sheet__body');
  const dismiss = sheet.querySelector('.ui-sheet__dismiss');
  let y0 = null, t0 = 0, dy = 0, dragging = false, lastY = 0, lastT = 0, v = 0;
  const reset = () => {{ y0 = null; dy = 0; dragging = false; }};
  sheet.addEventListener('touchstart', (e) => {{
    if (e.touches.length !== 1) {{ reset(); return; }}
    const t = e.target;
    const fromTop = t.closest('.ui-sheet__handle, .ui-sheet__header');
    const inBody = body && body.contains(t);
    // In the body, only once it is scrolled to the top (else it scrolls).
    if (!fromTop && inBody && body.scrollTop > 0) {{ reset(); return; }}
    // Text fields and sliders keep their own drags.
    if (t.closest('input, textarea, select, [role=slider]')) {{ reset(); return; }}
    y0 = lastY = e.touches[0].clientY; t0 = lastT = e.timeStamp; dy = 0; v = 0; dragging = false;
  }}, {{ passive: true }});
  sheet.addEventListener('touchmove', (e) => {{
    if (y0 === null) return;
    const y = e.touches[0].clientY;
    const d = y - y0;
    if (!dragging) {{
      if (d < -4) {{ reset(); return; }}       // going up: let the body scroll
      if (d < 6) return;                       // too small to tell yet
      dragging = true;
      sheet.style.transition = 'none';
    }}
    e.preventDefault();                        // no body scroll / page bounce
    dy = Math.max(d, 0);
    const dt = e.timeStamp - lastT;
    if (dt > 0) v = (y - lastY) / dt;
    lastY = y; lastT = e.timeStamp;
    sheet.style.transform = 'translateY(' + dy + 'px)';
  }}, {{ passive: false }});
  const end = () => {{
    if (y0 === null) return;
    const was = dragging, far = dy > 90, flick = v > 0.6 && dy > 24;
    reset();
    if (!was) return;
    const back = () => {{
      sheet.style.transition = 'transform 260ms cubic-bezier(.05,.7,.1,1)';
      sheet.style.transform = '';
      setTimeout(() => {{ sheet.style.transition = ''; }}, 280);
    }};
    if (far || flick) {{
      dismiss.click();                         // Rust closes; the exit animation continues from here
      // A sheet that refuses to close (busy) springs back instead of staying dragged.
      setTimeout(() => {{
        if (sheet.isConnected && !sheet.classList.contains('ui-sheet--closing')) back();
      }}, 400);
    }} else {{
      back();
    }}
  }};
  sheet.addEventListener('touchend', end, {{ passive: true }});
  sheet.addEventListener('touchcancel', end, {{ passive: true }});
}})();"#
    )
}

/// Bottom sheets rise on a soft spring (cubic fallback where `linear()` is
/// unsupported) and leave fast; a strip under the sheet covers the gap while
/// the spring overshoots. Dialogs scale in and out.
pub(crate) const CSS: &str = ".ui-sheet__scrim{position:fixed;inset:0;z-index:100;display:flex;background:var(--c-scrim);animation:ui-sheet-fade 330ms var(--ease-std)}\
.ui-sheet__scrim--closing{pointer-events:none;animation:ui-sheet-fade-out 300ms var(--ease-in) forwards}\
.ui-sheet{position:relative;outline:none;display:flex;flex-direction:column;background:var(--c-surface);color:var(--c-text);max-height:calc(100% - var(--safe-top) - 24px);min-width:0}\
.ui-sheet--bottom{align-self:flex-end;width:100%;border-radius:var(--radius-lg) var(--radius-lg) 0 0;padding-bottom:var(--safe-bottom);animation:ui-sheet-up 630ms var(--ease-out);animation-timing-function:linear(0,.06 2%,.24 6%,.5 12%,.75 20%,.92 30%,1.015 42%,1.02 50%,1.006 65%,1)}\
.ui-sheet--bottom::after{content:'';position:absolute;left:0;right:0;top:100%;height:48px;background:inherit}\
.ui-sheet__handle{flex:none;width:var(--m-sheet-handle-w);height:4px;border-radius:2px;background:var(--c-border);margin:10px auto 0}\
.ui-sheet__dismiss{position:absolute;width:1px;height:1px;opacity:0;pointer-events:none}\
.ui-sheet--bottom.ui-sheet--closing{animation:ui-sheet-down 300ms var(--ease-in) forwards}\
.ui-sheet--center{margin:auto;width:min(calc(100% - 2 * var(--space-xl)),360px);border-radius:var(--radius-lg);animation:ui-dialog-in 360ms var(--ease-out)}\
.ui-sheet--center.ui-sheet--closing{animation:ui-dialog-out 240ms var(--ease-in) forwards}\
.ui-sheet__header{display:flex;align-items:center;justify-content:space-between;gap:var(--space-sm);padding:var(--space-sm) var(--space-sm) 0 var(--space-xl)}.ui-sheet__title{font-size:var(--fs-lg);font-weight:700}.ui-sheet__body{padding:var(--space-lg) var(--space-xl);overflow-y:auto;min-height:0}.ui-sheet__footer{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:var(--space-sm);padding:var(--space-lg) var(--space-xl) var(--space-xl)}\
@keyframes ui-sheet-fade{from{opacity:0}}@keyframes ui-sheet-fade-out{to{opacity:0}}\
@keyframes ui-sheet-up{from{transform:translateY(100%)}}@keyframes ui-sheet-down{to{transform:translateY(100%)}}\
@keyframes ui-dialog-in{from{opacity:0;transform:scale(.94)}}@keyframes ui-dialog-out{to{opacity:0;transform:scale(.96)}}";
