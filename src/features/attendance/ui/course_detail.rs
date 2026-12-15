//! One course's attendance at a glance: present, absent, still to come.

use dioxus::prelude::*;

use crate::ui::patterns::{StatGrid, StatItem};
use crate::ui::primitives::{Button, ButtonVariant, IconName, Sheet, Stack, Text, TextVariant};
use crate::ui::theme::{Space, Tone};

/// The three numbers, in class hours. `left`: hours still timetabled after
/// today (None without a calendar or timetable to count them from).
pub fn course_stats(present: u32, absent: u32, left: Option<u32>) -> Vec<StatItem> {
    vec![
        StatItem {
            key: "present",
            value: present.to_string(),
            label: "Present".to_string(),
            hint: None,
            icon: None,
            tone: Tone::Success,
        },
        StatItem {
            key: "absent",
            value: absent.to_string(),
            label: "Absent".to_string(),
            hint: None,
            icon: None,
            tone: if absent == 0 {
                Tone::Neutral
            } else {
                Tone::Danger
            },
        },
        StatItem {
            key: "left",
            value: left.map_or_else(|| "–".to_string(), |n| n.to_string()),
            label: "Left".to_string(),
            hint: None,
            icon: None,
            tone: Tone::Neutral,
        },
    ]
}

/// Sheet for a tapped course: present / absent / left this semester, and an
/// "Absent dates" button (where hours can be marked OD).
#[component]
pub fn CourseDetailSheet(
    course_name: String,
    present: u32,
    absent: u32,
    left: Option<u32>,
    on_close: EventHandler<()>,
    on_absent_dates: EventHandler<()>,
) -> Element {
    rsx! {
        Sheet {
            open: true,
            on_close,
            title: course_name,
            footer: rsx! {
                Button {
                    label: "Absent dates",
                    icon: IconName::Calendar,
                    variant: ButtonVariant::Secondary,
                    full_width: true,
                    onclick: move |_| on_absent_dates.call(()),
                }
            },
            Stack { gap: Space::Md,
                StatGrid { items: course_stats(present, absent, left), columns: 3 }
                Text { variant: TextVariant::Caption,
                    if left.is_some() {
                        "Class hours. Left counts the hours still on your timetable after today, by the academic calendar."
                    } else {
                        "Class hours. Left needs the academic calendar and your timetable; open the Timetable tab once to load them."
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_numbers_and_a_dash_when_left_is_unknown() {
        let s = course_stats(30, 4, Some(18));
        let values: Vec<_> = s.iter().map(|i| i.value.as_str()).collect();
        assert_eq!(values, ["30", "4", "18"]);
        assert_eq!(s[1].tone, Tone::Danger);
        let s = course_stats(30, 0, None);
        assert_eq!(s[1].tone, Tone::Neutral);
        assert_eq!(s[2].value, "–");
    }
}
