//! Taps from the Android mess widget. The widget can open the week sheet or
//! the mess picker, but both live on the Home card, which may not exist yet
//! when the tap arrives. So the request waits here (briefly) until the card
//! mounts and applies it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::model::LocalDate;

/// What a widget tap asks the Home mess card to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// The mess picker.
    Picker,
    /// The week sheet on the week of this date.
    Sheet(LocalDate),
}

/// A tap older than this belongs to a screen the student has left.
const FRESH: Duration = Duration::from_secs(10);

static PENDING: Mutex<Option<(Request, Instant)>> = Mutex::new(None);
static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Where a widget tap goes: Home, optionally with something to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    pub request: Option<Request>,
}

/// Parses the widget's `home` and `mess:<picker | YYYY-MM-DD>` destinations.
pub fn parse(tap: &str) -> Option<Landing> {
    if tap == "home" {
        return Some(Landing { request: None });
    }
    let rest = tap.strip_prefix("mess:")?;
    let request = if rest == "picker" {
        Request::Picker
    } else {
        Request::Sheet(parse_date(rest)?)
    };
    Some(Landing {
        request: Some(request),
    })
}

fn parse_date(text: &str) -> Option<LocalDate> {
    let mut parts = text.split('-');
    let date = LocalDate {
        year: parts.next()?.parse().ok()?,
        month: parts.next()?.parse().ok()?,
        day: parts.next()?.parse().ok()?,
    };
    let valid =
        parts.next().is_none() && (1..=12).contains(&date.month) && (1..=31).contains(&date.day);
    valid.then_some(date)
}

/// Queues `request` for the Home mess card.
pub fn submit(request: Request) {
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some((request, Instant::now()));
    }
    WAKE.notify_one();
}

/// The queued request, if it is still fresh. Taken once.
pub fn take() -> Option<Request> {
    let taken = PENDING.lock().ok()?.take()?;
    (taken.1.elapsed() <= FRESH).then_some(taken.0)
}

/// Resolves after the next `submit`.
pub async fn wait() {
    WAKE.notified().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations_parse_to_one_landing() {
        assert_eq!(parse("home"), Some(Landing { request: None }));
        assert_eq!(
            parse("mess:picker"),
            Some(Landing {
                request: Some(Request::Picker)
            })
        );
        assert_eq!(
            parse("mess:2026-12-21"),
            Some(Landing {
                request: Some(Request::Sheet(LocalDate {
                    year: 2026,
                    month: 12,
                    day: 21
                }))
            })
        );
    }

    #[test]
    fn anything_else_is_ignored() {
        for bad in [
            "",
            "mess",
            "mess:",
            "mess:2026-13-01",
            "mess:2026-12",
            "mess:2026-12-01-02",
            "mess:x-y-z",
            "Mess:picker",
            "attendance",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
