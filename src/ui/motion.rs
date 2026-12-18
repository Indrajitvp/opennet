//! Shared motion: easing tokens, the first-visit entrance, and count-up
//! numbers. CSS only: no timers drive animations.
//!
//! - Easing lives in `BASE_CSS` as `--ease-out` (enter), `--ease-std`
//!   (state changes) and `--ease-in` (exit).
//! - `Screen` adds `ui-enter` to its content on the first visit to a route in
//!   this run; its direct children then fade up 8px, 60ms apart. Anything
//!   mounted later inside it (content replacing a skeleton) rises the same way,
//!   and progress fills and `CountUp` numbers animate only inside it, so
//!   returning to a screen is calm.
//! - Animations use `backwards` fill: once finished they leave no transform
//!   behind (a lingering transform would trap `position:fixed` overlays).

use std::collections::HashSet;
use std::sync::Mutex;

use dioxus::prelude::*;

/// Routes already shown in this run.
static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// True the first time `key` is seen in this run, false after.
pub fn first_visit(key: &str) -> bool {
    let Ok(mut seen) = SEEN.lock() else {
        return false;
    };
    seen.get_or_insert_with(HashSet::new).insert(key.to_owned())
}

/// A number split for `CountUp`: integer part, optional 1–2 digit fraction,
/// and the text after it ("%", " / 175").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Countable {
    pub whole: u32,
    pub frac: Option<(u32, usize)>,
    pub suffix: String,
}

/// Parses "87", "87%", "8.42", "142 / 175". Anything else ("₹12,345", "—",
/// "A+") is shown as is, without counting.
pub fn countable(value: &str) -> Option<Countable> {
    let digits = value.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 6 {
        return None;
    }
    let whole = value[..digits].parse().ok()?;
    let rest = &value[digits..];
    let (frac, suffix) = match rest.strip_prefix('.') {
        Some(after) => {
            let n = after.bytes().take_while(u8::is_ascii_digit).count();
            if !(1..=2).contains(&n) {
                return None;
            }
            (Some((after[..n].parse().ok()?, n)), &after[n..])
        }
        None => (None, rest),
    };
    // A digit or separator right after means a grouped or odd number.
    if suffix.starts_with([',', '.']) || suffix.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(Countable {
        whole,
        frac,
        suffix: suffix.to_owned(),
    })
}

/// `value` as text that counts up from zero the first time its screen opens.
/// Screen readers get the plain value.
#[component]
pub fn CountUp(value: String) -> Element {
    let Some(c) = countable(&value) else {
        return rsx! { "{value}" };
    };
    let (class, style) = match c.frac {
        Some((f, 1)) => (
            "ui-count ui-count--f1",
            format!("--to:{};--tf:{f}", c.whole),
        ),
        Some((f, _)) => (
            "ui-count ui-count--f2",
            format!("--to:{};--tf:{f}", c.whole),
        ),
        None => ("ui-count", format!("--to:{}", c.whole)),
    };
    rsx! {
        span { class: "ui-sr", "{value}" }
        span { "aria-hidden": "true",
            span { class, style }
            "{c.suffix}"
        }
    }
}

pub(crate) const CSS: &str = "\
.ui-sr{position:absolute;width:1px;height:1px;margin:-1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}\
.ui-enter>:not(.ui-sheet__scrim):not(.ui-fab){animation:ui-rise 450ms var(--ease-out) backwards}\
.ui-enter>:nth-child(2){animation-delay:60ms}\
.ui-enter>:nth-child(3){animation-delay:120ms}\
.ui-enter>:nth-child(4){animation-delay:180ms}\
.ui-enter>:nth-child(5){animation-delay:240ms}\
.ui-enter>:nth-child(6){animation-delay:300ms}\
.ui-enter>:nth-child(7){animation-delay:360ms}\
.ui-enter>:nth-child(n+8){animation-delay:420ms}\
@keyframes ui-rise{from{opacity:0;transform:translateY(8px)}}\
@property --ui-n{syntax:'<integer>';inherits:false;initial-value:0}\
@property --ui-f{syntax:'<integer>';inherits:false;initial-value:0}\
.ui-count{--ui-n:var(--to);--ui-f:var(--tf,0);counter-reset:ui-n var(--ui-n) ui-f var(--ui-f)}\
.ui-count::before{content:counter(ui-n)}\
.ui-count--f1::before{content:counter(ui-n) '.' counter(ui-f)}\
.ui-count--f2::before{content:counter(ui-n) '.' counter(ui-f,decimal-leading-zero)}\
.ui-enter .ui-count{animation:ui-count 1350ms var(--ease-std) 180ms backwards}\
@keyframes ui-count{from{--ui-n:0;--ui-f:0}}";

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::unnecessary_wraps)]
    fn c(whole: u32, frac: Option<(u32, usize)>, suffix: &str) -> Option<Countable> {
        Some(Countable {
            whole,
            frac,
            suffix: suffix.into(),
        })
    }

    #[test]
    fn counts_plain_numbers() {
        assert_eq!(countable("87"), c(87, None, ""));
        assert_eq!(countable("87%"), c(87, None, "%"));
        assert_eq!(countable("8.42"), c(8, Some((42, 2)), ""));
        assert_eq!(countable("8.05"), c(8, Some((5, 2)), ""));
        assert_eq!(countable("7.5"), c(7, Some((5, 1)), ""));
        assert_eq!(countable("142 / 175"), c(142, None, " / 175"));
    }

    #[test]
    fn leaves_other_text_alone() {
        for v in [
            "",
            "—",
            "A+",
            "₹12,345",
            "12,345",
            "1.234",
            "8.",
            "1234567",
            "-3",
        ] {
            assert_eq!(countable(v), None, "{v}");
        }
    }

    #[test]
    fn first_visit_only_once() {
        assert!(first_visit("/test-route"));
        assert!(!first_visit("/test-route"));
    }
}
