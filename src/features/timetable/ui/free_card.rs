//! Row for a free or lunch slot, merged across consecutive free periods.

use dioxus::prelude::*;

use crate::features::timetable::logic::format_range;
use crate::features::timetable::model::FreeBlock;
use crate::ui::{ListRow, Tone};

/// "Arun free too", "Arun and Priya free too", "Arun, Priya +2 free too";
/// `None` when nobody is.
pub fn free_with_line(names: &[String]) -> Option<String> {
    let who = match names {
        [] => return None,
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} +{}", rest.len()),
    };
    Some(format!("{who} free too"))
}

/// "Free · 2:00–4:15" or "Lunch", as a day-list row. `free_with` lists the
/// nicknames of friends free for the whole block (see `free_together_at`).
#[component]
pub fn FreeCard(
    block: FreeBlock,
    is_now: bool,
    free_with: Vec<String>,
    onclick: Option<EventHandler<()>>,
) -> Element {
    // A lone lunch period reads "Lunch"; lunch inside a longer gap stays "Free".
    let title = if block.includes_lunch && block.from == block.to {
        "Lunch"
    } else {
        "Free"
    };
    let range = format_range(block.start, block.end);
    let subtitle = match free_with_line(&free_with) {
        Some(line) => format!("{range} · {line}"),
        None => range,
    };
    rsx! {
        ListRow {
            initial: title[..1].to_string(),
            title: title.to_string(),
            subtitle,
            value: is_now.then(|| "Now".to_string()),
            status_tone: is_now.then_some(Tone::Primary),
            chevron: false,
            onclick: onclick.map(|h| EventHandler::new(move |_: MouseEvent| h.call(()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_with_line_names_up_to_two() {
        let names = |n: &[&str]| n.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(free_with_line(&[]), None);
        assert_eq!(
            free_with_line(&names(&["Arun"])).as_deref(),
            Some("Arun free too")
        );
        assert_eq!(
            free_with_line(&names(&["Arun", "Priya"])).as_deref(),
            Some("Arun and Priya free too")
        );
        assert_eq!(
            free_with_line(&names(&["Arun", "Priya", "Kavin", "Meera"])).as_deref(),
            Some("Arun, Priya +2 free too")
        );
    }
}
