//! Pull-to-refresh scroll container (used by `Screen`; usable standalone for
//! inner scroll areas such as a sheet body).
//!
//! The drag runs in the page's own JavaScript (`gesture_js`): a round trip to
//! Rust per finger move lagged on phones, and a drag that missed its release
//! left the content shifted down, so sheets opened inside it were placed
//! against the shifted box instead of the screen. Rust only hears "pulled far
//! enough" (a click on a hidden button) and docks the spinner while
//! `refreshing`.

use std::sync::atomic::{AtomicU32, Ordering};

use dioxus::prelude::*;

use crate::ui::primitives::Spinner;

/// Distance (px) the indicator must travel before release triggers a refresh.
pub const PULL_THRESHOLD: u16 = 64;

/// Drag resistance: the indicator moves this fraction of the finger.
const RESISTANCE: f32 = 0.5;

/// Vertical scroll area. When scrolled to top, a downward drag reveals a
/// Spinner that follows the finger (resisted 0.5×); release past
/// `PULL_THRESHOLD` calls `on_refresh`. While `refreshing` the spinner stays
/// docked at the top; content is never blocked.
/// - `on_refresh`, `refreshing`, `children`.
/// - `class`: extra classes for the scroll element (e.g. the Screen body).
/// - `on_scrolled`: reports whether the body is scrolled past the top.
#[component]
pub fn PullRefresh(
    on_refresh: EventHandler<()>,
    refreshing: bool,
    #[props(default)] class: String,
    on_scrolled: Option<EventHandler<bool>>,
    children: Element,
) -> Element {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = use_hook(|| format!("ui-pull-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
    let mut scrolled = use_signal(|| false);
    let script = gesture_js(&id);
    use_effect(move || {
        document::eval(&script);
    });
    let docked = if refreshing {
        " ui-pull__indicator--docked"
    } else {
        ""
    };

    rsx! {
        div {
            id: "{id}",
            class: "ui-pull {class}",
            "data-refreshing": if refreshing { "1" } else { "" },
            onscroll: move |e| {
                let past = e.data().scroll_top() > 2.0;
                if past != *scrolled.peek() {
                    scrolled.set(past);
                    if let Some(cb) = on_scrolled {
                        cb.call(past);
                    }
                }
            },
            div { class: "ui-pull__indicator{docked}", aria_hidden: "true",
                Spinner { size: 22 }
            }
            // Clicked by the gesture script on a pull past the threshold.
            button {
                class: "ui-pull__trigger",
                r#type: "button",
                tabindex: "-1",
                aria_hidden: "true",
                onclick: move |_| on_refresh.call(()),
            }
            div { class: "ui-pull__content", {children} }
        }
    }
}

/// The drag, attached once per container. Inline styles exist only while a
/// finger (or the mouse, on desktop) is down and for the 200 ms settle after,
/// so at rest nothing shifts the content.
fn gesture_js(id: &str) -> String {
    let id = serde_json::to_string(id).unwrap_or_default();
    format!(
        r#"(function () {{
  const el = document.getElementById({id});
  if (!el || el.__pull) return;
  el.__pull = true;
  const content = el.querySelector(':scope > .ui-pull__content');
  const ind = el.querySelector(':scope > .ui-pull__indicator');
  const trigger = el.querySelector(':scope > .ui-pull__trigger');
  const T = {threshold}, R = {resistance}, CAP = T * 1.5;
  let start = null, off = 0, settle = 0;
  const clear = () => {{
    content.style.transition = content.style.transform = '';
    ind.style.transition = ind.style.transform = ind.style.opacity = '';
  }};
  const show = (px, animate) => {{
    clearTimeout(settle);
    const t = animate ? 'transform 200ms ease, opacity 200ms ease' : 'none';
    content.style.transition = t;
    ind.style.transition = t;
    content.style.transform = px > 0.5 ? 'translateY(' + px + 'px)' : 'none';
    const p = Math.min(px / T, 1);
    ind.style.transform = 'translate(-50%,' + (px - 40) + 'px) rotate(' + (p * 270) + 'deg)';
    ind.style.opacity = String(p);
    if (animate) settle = setTimeout(clear, 220);
  }};
  // A popup (sheet) sits inside the screen's tree: its drags are not pulls.
  const inSheet = (t) => !!(t && t.closest && t.closest('.ui-sheet__scrim'));
  const begin = (y, target) => {{
    start = (el.scrollTop <= 0.5 && !el.dataset.refreshing && !inSheet(target)) ? y : null;
    off = 0;
  }};
  const move = (y) => {{
    if (start === null) return;
    const next = Math.min(Math.max(y - start, 0) * R, CAP);
    if (Math.abs(next - off) < 0.5) return;
    off = next;
    show(off, false);
  }};
  const end = () => {{
    if (start === null) return;
    start = null;
    const pulled = off >= T;
    if (off > 0) show(0, true);
    off = 0;
    if (pulled) trigger.click();
  }};
  el.addEventListener('touchstart', (e) => {{
    if (e.touches.length === 1) begin(e.touches[0].clientY, e.target); else start = null;
  }}, {{ passive: true }});
  el.addEventListener('touchmove', (e) => move(e.touches[0].clientY), {{ passive: true }});
  el.addEventListener('touchend', end, {{ passive: true }});
  el.addEventListener('touchcancel', end, {{ passive: true }});
  el.addEventListener('mousedown', (e) => {{ if (e.button === 0) begin(e.clientY, e.target); }});
  window.addEventListener('mousemove', (e) => move(e.clientY));
  window.addEventListener('mouseup', end);
}})();"#,
        threshold = PULL_THRESHOLD,
        resistance = RESISTANCE,
    )
}

pub(crate) const CSS: &str = ".ui-pull{position:relative;overscroll-behavior-y:contain}\
.ui-pull__indicator{position:absolute;top:0;left:50%;z-index:2;display:flex;align-items:center;justify-content:center;width:40px;height:40px;border-radius:var(--radius-full);background:var(--c-surface);box-shadow:var(--shadow-low);color:var(--c-primary);pointer-events:none;opacity:0;transform:translate(-50%,-40px)}\
.ui-pull__indicator--docked{opacity:1;transform:translate(-50%,8px);transition:transform 200ms ease,opacity 200ms ease}\
.ui-pull__trigger{position:absolute;width:0;height:0;padding:0;border:0;opacity:0;pointer-events:none}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_targets_its_container_with_the_constants() {
        let js = gesture_js("ui-pull-3");
        assert!(js.contains(r#"getElementById("ui-pull-3")"#));
        assert!(js.contains("const T = 64, R = 0.5"));
        // Pulling needs twice the threshold of finger travel.
        assert!(js.contains("* R, CAP)"));
    }
}
