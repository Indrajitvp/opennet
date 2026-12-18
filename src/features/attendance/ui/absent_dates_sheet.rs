//! Absent dates for one course.

use dioxus::prelude::*;

use super::course_row::hours;
use super::day_card::day_label;
use crate::features::attendance::logic::course_absences;
use crate::features::attendance::model::{
    DayRecord, HourCell, HourOverride, HourStatus, LocalDate,
};
use crate::features::attendance::overrides::logic::{absence_counts, reason_text};
use crate::features::attendance::overrides::model::{AbsenceReason, HourKey};
use crate::ui::patterns::{StatGrid, StatItem};
use crate::ui::primitives::{Card, Chip, IconName, ListRow, Sheet, Stack, Text, TextVariant};
use crate::ui::theme::{Space, Tone};

/// Words and colour for one listed hour.
pub fn absence_status(cell: &HourCell) -> (&'static str, Tone) {
    match (cell.effective, cell.override_kind) {
        (HourStatus::Present, HourOverride::Od) => ("On duty", Tone::Success),
        (HourStatus::Absent, HourOverride::ManualAbsent) => ("Not posted yet", Tone::Warning),
        _ => ("Absent", Tone::Danger),
    }
}

/// "Hour 3 · 10:00 – 10:50", or just "Hour 3" without a timetable.
pub fn hour_line(cell: &HourCell) -> String {
    match &cell.time_label {
        Some(t) => format!("Hour {} · {t}", cell.period.0),
        None => format!("Hour {}", cell.period.0),
    }
}

/// Sheet listing one course's missed hours (and OD-covered ones), newest day
/// first, with header counts (absent hours, days, OD hours). `days` is the
/// hour-wise grid with the student's marks applied. With `on_od`, each hour
/// the portal marked absent has a "Mark OD" chip; tapping an OD chip undoes it.
/// With `on_reason`, tapping an absent hour asks why (`reasons` shows the
/// saved ones under each hour).
#[component]
pub fn AbsentDatesSheet(
    course_code: String,
    course_name: String,
    days: Vec<DayRecord>,
    #[props(default)] reasons: Vec<(HourKey, AbsenceReason)>,
    on_od: Option<EventHandler<(LocalDate, HourCell)>>,
    on_reason: Option<EventHandler<(LocalDate, HourCell)>>,
    on_close: EventHandler<()>,
) -> Element {
    let missed = course_absences(&days, &course_code);
    let (absent_hours, absent_days, od_hours) = absence_counts(&missed);
    let stats = vec![
        StatItem {
            key: "hours",
            value: absent_hours.to_string(),
            label: "Absent hours".to_string(),
            hint: None,
            icon: Some(IconName::Alert),
            tone: if absent_hours == 0 {
                Tone::Neutral
            } else {
                Tone::Danger
            },
        },
        StatItem {
            key: "days",
            value: absent_days.to_string(),
            label: "Days".to_string(),
            hint: None,
            icon: None,
            tone: Tone::Neutral,
        },
        StatItem {
            key: "od",
            value: od_hours.to_string(),
            label: "On duty".to_string(),
            hint: Some(hours(od_hours)),
            icon: None,
            tone: Tone::Neutral,
        },
    ];
    let rows: Vec<(LocalDate, String, HourCell)> = missed
        .iter()
        .flat_map(|d| {
            let label = day_label(d.date);
            d.hours
                .iter()
                .map(move |h| (d.date, label.clone(), h.clone()))
        })
        .collect();
    rsx! {
        Sheet { open: true, on_close, title: format!("Absent dates · {course_name}"),
            Stack { gap: Space::Md,
                StatGrid { items: stats, columns: 3 }
                if rows.is_empty() {
                    Text { variant: TextVariant::Caption, "No absences for this course. Keep it up!" }
                } else {
                    Card { padded: false,
                        for (i , (date , label , cell)) in rows.into_iter().enumerate() {
                            {
                                let (status, tone) = absence_status(&cell);
                                let od = cell.override_kind == HourOverride::Od;
                                // OD is for hours the portal marked absent, not
                                // ones you marked absent yourself.
                                let chip = on_od
                                    .filter(|_| od || cell.override_kind == HourOverride::None)
                                    .map(|h| {
                                        let cell = cell.clone();
                                        rsx! {
                                            Chip {
                                                label: if od { "OD" } else { "Mark OD" },
                                                icon: od.then_some(IconName::Check),
                                                selected: od,
                                                tone: Tone::Success,
                                                onclick: move |_| h.call((date, cell.clone())),
                                            }
                                        }
                                    });
                                // The chip takes the value's place: say the status under it.
                                let mut subtitle = if chip.is_some() {
                                    format!("{} · {status}", hour_line(&cell))
                                } else {
                                    hour_line(&cell)
                                };
                                let key = HourKey { date, period: cell.period };
                                if let Some((_, r)) = reasons.iter().find(|(k, _)| *k == key) {
                                    subtitle.push_str(&format!(" · {}", reason_text(r)));
                                }
                                // Only real absences get a reason (not OD hours).
                                let onclick = on_reason
                                    .filter(|_| cell.effective == HourStatus::Absent)
                                    .map(|h| {
                                        let cell = cell.clone();
                                        EventHandler::new(move |_: MouseEvent| h.call((date, cell.clone())))
                                    });
                                rsx! {
                                    ListRow {
                                        key: "{i}",
                                        title: label,
                                        subtitle,
                                        initial: cell.period.0.to_string(),
                                        value: status.to_string(),
                                        status_tone: tone,
                                        trailing: chip,
                                        chevron: false,
                                        onclick,
                                    }
                                }
                            }
                        }
                    }
                    if on_od.is_some() {
                        Text { variant: TextVariant::Caption,
                            "Mark OD on hours you were on duty: they count as present in your numbers until the portal catches up."
                        }
                    }
                    if on_reason.is_some() {
                        Text { variant: TextVariant::Caption,
                            "Tap an absent hour to note why you missed it. Only you see it."
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::attendance::model::PlannedSlot;
    use crate::features::timetable::model::PeriodNo;

    fn cell(effective: HourStatus, kind: HourOverride, time: Option<&str>) -> HourCell {
        HourCell {
            portal_od: false,
            period: PeriodNo(3),
            raw: effective,
            effective,
            override_kind: kind,
            course_code: Some("CSE101".into()),
            course_name: None,
            time_label: time.map(str::to_string),
            planned: PlannedSlot::Unknown,
        }
    }

    #[test]
    fn status_words_for_each_kind() {
        let absent = cell(HourStatus::Absent, HourOverride::None, None);
        let manual = cell(HourStatus::Absent, HourOverride::ManualAbsent, None);
        let od = cell(HourStatus::Present, HourOverride::Od, None);
        assert_eq!(absence_status(&absent), ("Absent", Tone::Danger));
        assert_eq!(absence_status(&manual), ("Not posted yet", Tone::Warning));
        assert_eq!(absence_status(&od), ("On duty", Tone::Success));
    }

    #[test]
    fn hour_line_with_and_without_time() {
        let with = cell(
            HourStatus::Absent,
            HourOverride::None,
            Some("10:00 – 10:50"),
        );
        assert_eq!(hour_line(&with), "Hour 3 · 10:00 – 10:50");
        let without = cell(HourStatus::Absent, HourOverride::None, None);
        assert_eq!(hour_line(&without), "Hour 3");
    }
}
