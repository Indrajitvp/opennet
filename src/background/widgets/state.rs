//! Rules shared by the native widget snapshots.

/// Age in whole units, measured against the portal's last successful sync.
pub fn updated(last_success: Option<i64>, now: i64) -> String {
    let Some(sync) = last_success.filter(|t| *t > 0) else {
        return "Tap to sync".into();
    };
    match now.saturating_sub(sync) / 60 {
        ..=0 => "Updated just now".into(),
        minutes @ 1..=59 => format!("Updated {minutes}m ago"),
        minutes @ 60..=1439 => format!("Updated {}h ago", minutes / 60),
        minutes => format!("Updated {}d ago", minutes / 1440),
    }
}

/// Pin the read to one slot, then validate it again after accessing the cache.
pub fn read_current<T>(
    active: impl Fn() -> Option<String>,
    read: impl FnOnce(&str) -> Option<T>,
) -> Option<T> {
    let slot = active()?;
    let data = read(&slot)?;
    (active()? == slot).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_counts_from_the_last_success_even_after_local_changes() {
        let last_success = Some(100);
        assert_eq!(updated(None, 100), "Tap to sync");
        assert_eq!(updated(last_success, 105), "Updated just now");
        assert_eq!(updated(last_success, 160), "Updated 1m ago");
        assert_eq!(updated(last_success, 7_300), "Updated 2h ago");
        assert_eq!(updated(last_success, 86_500), "Updated 1d ago");
    }

    #[test]
    fn switch_or_logout_during_a_read_discards_the_whole_snapshot() {
        use std::cell::Cell;

        let active = Cell::new(Some("first"));
        let current = || active.get().map(str::to_owned);
        assert_eq!(read_current(current, |_| Some(12)), Some(12));
        for next in [Some("second"), None] {
            active.set(Some("first"));
            let late = read_current(current, |_| {
                active.set(next);
                Some(12)
            });
            assert_eq!(late, None);
        }
        assert_eq!(read_current(current, |_| Some(12)), None);
    }
}
