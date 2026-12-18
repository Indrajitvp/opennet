//! One-line banner explaining a non-standard day: "Follows Wednesday's
//! order", "Marked as no classes". Tapping it corrects the day order.

use dioxus::prelude::*;

use crate::features::timetable::model::{DayOrder, LocalDate, Weekday};
use crate::ui::{Banner, IconName, Tone};

/// Full weekday name ("Wednesday").
pub fn weekday_name(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

/// What the banner says, or `None` for an ordinary day (a weekday following
/// itself, not changed by the student). Empty days explain themselves
/// (`NoClassesDay`), so only a day with classes from another order or a
/// student correction gets a line.
pub fn day_note_text(weekday: Weekday, order: &DayOrder, edited: bool) -> Option<String> {
    match order {
        DayOrder::Follows(wd) if *wd != weekday => Some(format!(
            "Runs {}'s timetable{}",
            weekday_name(*wd),
            if edited { " (set by you)" } else { "" }
        )),
        DayOrder::Follows(_) if edited => Some("Day order set by you".to_string()),
        _ => None,
    }
}

/// Shown above the day's slots when `day_note_text` has something to say.
/// "Change" opens the day-order sheet for `date`.
#[component]
pub fn DayOrderNote(
    weekday: Weekday,
    date: LocalDate,
    order: DayOrder,
    edited: bool,
    on_edit: EventHandler<LocalDate>,
) -> Element {
    let Some(message) = day_note_text(weekday, &order, edited) else {
        return rsx! {};
    };
    rsx! {
        Banner {
            tone: Tone::Info,
            icon: IconName::Calendar,
            message,
            action_label: "Change",
            on_action: move |()| on_edit.call(date),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unusual_days_get_a_note() {
        let follows = DayOrder::Follows;
        assert_eq!(
            day_note_text(Weekday::Mon, &follows(Weekday::Mon), false),
            None
        );
        assert_eq!(
            day_note_text(Weekday::Sat, &follows(Weekday::Wed), false).as_deref(),
            Some("Runs Wednesday's timetable")
        );
        assert_eq!(
            day_note_text(Weekday::Tue, &follows(Weekday::Fri), true).as_deref(),
            Some("Runs Friday's timetable (set by you)")
        );
        assert_eq!(
            day_note_text(Weekday::Mon, &follows(Weekday::Mon), true).as_deref(),
            Some("Day order set by you")
        );
        assert_eq!(day_note_text(Weekday::Mon, &DayOrder::Unknown, true), None);
    }
}
