//! Shared look of the two sign-in steps (Google, then the portal): logo hero
//! over a slow glow, a step indicator and a card holding the step's form.
//!
//! Motion is CSS only. On first open the logo ring draws itself and every
//! block fades up in turn (`ob-in` in the hero, `ob-item` in the card,
//! ordered by `--d`). Going from one step to the next keeps the hero still
//! and slides only the card in, so the two screens read as one flow.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use dioxus::prelude::*;

/// Line under the wordmark.
const TAGLINE: &str = "The open-source SASTRA student app";

/// How long a finished step counts as "just finished" for the next screen.
const HANDOFF: Duration = Duration::from_secs(3);

/// When the previous step finished, if it did in this run.
static STEP_DONE_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Call when a step completes and the next step's screen is about to mount:
/// that screen then slides its card in instead of replaying the full entrance.
pub fn mark_step_done() {
    if let Ok(mut at) = STEP_DONE_AT.lock() {
        *at = Some(Instant::now());
    }
}

/// True (once) when the previous step finished moments ago.
fn take_handoff() -> bool {
    STEP_DONE_AT
        .lock()
        .ok()
        .and_then(|mut at| at.take())
        .is_some_and(|t| t.elapsed() < HANDOFF)
}

/// Full-screen onboarding scaffold.
/// - `step`: 1-based position in the two-step flow; 0 hides the dots
///   (e.g. "Add account").
/// - `title`, `subtitle`: the card heading.
/// - `children`: the card body. Wrap each block in
///   `div { class: "ob-item", style: "--d:N" }` (N = 1, 2, …) to stagger it;
///   use `ob-pop` for blocks that appear later (errors, status lines).
#[component]
pub fn Onboarding(
    #[props(default)] step: u8,
    title: String,
    subtitle: String,
    children: Element,
) -> Element {
    let handoff = use_hook(take_handoff);
    let class = if handoff { "ob ob--still" } else { "ob" };
    rsx! {
        style { {CSS} }
        div { class,
            div { class: "ob__glow", "aria-hidden": "true",
                div { class: "ob__blob ob__blob--a" }
                div { class: "ob__blob ob__blob--b" }
            }
            div { class: "ob__scroll",
                div { class: "ob__col",
                    div { class: "ob__hero",
                        div {
                            class: "ob__logo ob-in",
                            "aria-hidden": "true",
                            dangerous_inner_html: LOGO_SVG,
                        }
                        h1 { class: "ob__name ob-in", style: "--d:1", "opennet" }
                        p { class: "ob__tag ob-in", style: "--d:2", "{TAGLINE}" }
                    }
                    div { class: "ob__card ob-in", style: "--d:3",
                        div { class: "ob__head ob-item", style: "--d:0",
                            if step > 0 {
                                StepDots { step, total: 2 }
                            }
                            h2 { class: "ob__title", "{title}" }
                            p { class: "ob__sub", "{subtitle}" }
                        }
                        {children}
                    }
                }
            }
        }
    }
}

/// Pill for the current step, dots for the others, plus "Step n of N".
#[component]
fn StepDots(step: u8, total: u8) -> Element {
    rsx! {
        div { class: "ob__steps", role: "img", "aria-label": "Step {step} of {total}",
            for i in 1..=total {
                span {
                    key: "{i}",
                    class: if i == step { "ob__dot ob__dot--on" } else { "ob__dot" },
                }
            }
            span { class: "ob__steps-label", "Step {step} of {total}" }
        }
    }
}

/// The app logo (`.github/assets/logo.svg`) with hooks for the entrance:
/// `ob__ring` draws itself (normalised `pathLength`), `ob__spark` fades in.
const LOGO_SVG: &str = r##"<svg viewBox="0 0 512 512" width="100%" height="100%" xmlns="http://www.w3.org/2000/svg"><defs><linearGradient id="ob-logo-g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4C7449"/><stop offset="1" stop-color="#2C4A2A"/></linearGradient></defs><rect width="512" height="512" rx="112" fill="url(#ob-logo-g)"/><path class="ob__ring" pathLength="1" d="M 348.9 257.6 A 127 127 0 1 1 281.6 149.9" fill="none" stroke="#F6F8EF" stroke-width="52" stroke-linecap="round"/><g class="ob__spark"><path d="M 289.6 149.9 L 395 152 L 352.9 243.6" fill="none" stroke="#C5E3B5" stroke-width="11" stroke-linejoin="round" stroke-linecap="round"/><circle cx="395" cy="152" r="30" fill="#C5E3B5"/><circle cx="395" cy="152" r="13" fill="#2C4A2A"/></g></svg>"##;

/// The hero sits at a fixed offset from the top (not centred in the space
/// left by the card), so it stays put when the next step's card is taller.
/// Glows are radial gradients (no `filter: blur`, cheap on Android webviews).
/// `--base` offsets the card items' stagger: after the hero on a full
/// entrance, right away on a step handoff.
const CSS: &str = "\
.ob{--base:4;--ease:cubic-bezier(.2,.8,.2,1);position:relative;flex:1;min-height:0;overflow:hidden;background:var(--c-bg)}\
.ob__glow{position:absolute;inset:0;pointer-events:none;overflow:hidden}\
.ob__blob{position:absolute;left:50%;border-radius:50%;background:radial-gradient(closest-side,var(--c-primary),transparent);will-change:transform}\
.ob__blob--a{width:440px;height:440px;top:-150px;margin-left:-280px;opacity:.22;animation:ob-drift-a 18s ease-in-out infinite alternate}\
.ob__blob--b{width:340px;height:340px;top:40px;margin-left:-40px;opacity:.14;animation:ob-drift-b 23s ease-in-out infinite alternate}\
@keyframes ob-drift-a{to{transform:translate3d(70px,50px,0) scale(1.12)}}\
@keyframes ob-drift-b{to{transform:translate3d(-80px,30px,0) scale(.9)}}\
.ob__scroll{position:absolute;inset:0;overflow-x:hidden;overflow-y:auto;display:flex;flex-direction:column;padding:calc(var(--safe-top) + var(--space-xl)) calc(var(--safe-right) + var(--space-lg)) calc(var(--safe-bottom) + var(--space-lg)) calc(var(--safe-left) + var(--space-lg))}\
.ob__col{position:relative;width:100%;max-width:440px;margin:0 auto;flex:1;display:flex;flex-direction:column}\
.ob__hero{display:flex;flex-direction:column;align-items:center;gap:var(--space-xs);text-align:center;padding:clamp(var(--space-xl),11vh,120px) 0 var(--space-xxl)}\
.ob__logo{width:88px;height:88px;margin-bottom:var(--space-md);border-radius:20px;box-shadow:0 14px 32px -12px rgba(0,0,0,.45)}\
.ob__name{font-size:32px;font-weight:800;letter-spacing:-0.025em;line-height:1.1}\
.ob__tag{font-size:var(--fs-md);color:var(--c-text-secondary)}\
.ob__card{margin-top:auto;display:flex;flex-direction:column;gap:var(--space-lg);padding:var(--space-xl) var(--space-lg) var(--space-lg);background:var(--c-surface);border:1px solid var(--c-border);border-radius:var(--radius-lg);box-shadow:var(--shadow-high)}\
.ob__head{display:flex;flex-direction:column;gap:var(--space-xs)}\
.ob__steps{display:flex;align-items:center;gap:6px;margin-bottom:var(--space-sm)}\
.ob__dot{width:6px;height:6px;border-radius:3px;background:var(--c-border)}\
.ob__dot--on{width:20px;background:var(--c-primary)}\
.ob__steps-label{margin-left:6px;font-size:var(--fs-xs);font-weight:700;letter-spacing:.08em;text-transform:uppercase;color:var(--c-text-muted)}\
.ob__title{font-size:24px;font-weight:700;letter-spacing:-0.01em;line-height:1.2}\
.ob__sub{font-size:var(--fs-sm);line-height:1.5;color:var(--c-text-secondary)}\
.ob__actions{display:flex;flex-direction:column;align-items:center;gap:var(--space-sm)}\
.ob__hint{font-size:var(--fs-sm);text-align:center;color:var(--c-text-muted)}\
.ob-in{animation:ob-rise 840ms var(--ease) both;animation-delay:calc(var(--d,0) * 105ms)}\
.ob-item{animation:ob-rise 780ms var(--ease) both;animation-delay:calc((var(--base) + var(--d,0)) * 105ms)}\
.ob-pop{animation:ob-rise 480ms var(--ease) both}\
.ob__logo.ob-in{animation-name:ob-pop-scale}\
.ob__ring{stroke-dasharray:1;stroke-dashoffset:1;animation:ob-draw 1350ms cubic-bezier(.65,0,.35,1) 270ms forwards}\
.ob__spark{opacity:0;animation:ob-fade 630ms ease 1230ms forwards}\
@keyframes ob-rise{from{opacity:0;transform:translate3d(0,14px,0)}to{opacity:1;transform:none}}\
@keyframes ob-pop-scale{from{opacity:0;transform:scale(.8)}to{opacity:1;transform:none}}\
@keyframes ob-draw{to{stroke-dashoffset:0}}\
@keyframes ob-fade{to{opacity:1}}\
@keyframes ob-slide{from{opacity:0;transform:translate3d(48px,0,0)}to{opacity:1;transform:none}}\
.ob--still{--base:1}\
.ob--still .ob__hero .ob-in{animation:none}\
.ob--still .ob__ring{animation:none;stroke-dashoffset:0}\
.ob--still .ob__spark{animation:none;opacity:1}\
.ob--still .ob__card.ob-in{animation:ob-slide 690ms var(--ease) both}\
@media (prefers-reduced-motion: reduce){.ob-in,.ob-item,.ob__ring,.ob__spark{animation-delay:0s!important}.ob__blob{animation:none}}";
