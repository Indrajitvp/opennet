//! Pure helpers for the home dashboard (no IO, no clock): text and number
//! formatting derived from cached sastrakit rows. Unit-tested.

use sastrakit::{FeesView, MealView, SemesterResultView};

use crate::features::timetable::logic::{format_clock, weekday_short};
use crate::features::timetable::model::{ClockTime, DayOrder, NoClassReason, Weekday};

/// First word of the portal name, title-cased ("PUNITH KUMAR" -> "Punith").
pub fn first_name(full: &str) -> Option<String> {
    let word = full.split_whitespace().next()?;
    let mut chars = word.chars();
    let head = chars.next()?;
    Some(
        head.to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect(),
    )
}

/// Latest published CGPA ("8.42"); `None` before any result is stored.
pub fn latest_cgpa(results: &[SemesterResultView]) -> Option<String> {
    results
        .iter()
        .filter(|r| r.cgpa.is_some())
        .max_by_key(|r| r.semester_no)
        .and_then(|r| r.cgpa)
        .map(|c| format!("{c:.2}"))
}

/// Outstanding fee in whole rupees. `None` when sastrakit holds no fee data
/// at all (so "₹0" is never shown for "unknown").
pub fn fee_due_inr(fees: &FeesView) -> Option<u64> {
    if fees.dues.is_empty() && fees.receipts.is_empty() {
        return None;
    }
    let paise: i64 = fees
        .dues
        .iter()
        .map(|d| (d.amount_paise - d.paid_paise.unwrap_or(0)).max(0))
        .sum();
    Some(u64::try_from(paise / 100).unwrap_or(0))
}

/// Indian digit grouping with the rupee sign: 125000 -> "₹1,25,000".
pub fn format_inr(amount: u64) -> String {
    let digits = amount.to_string();
    let (head, tail) = digits.split_at(digits.len().saturating_sub(3));
    let mut groups: Vec<&str> = Vec::new();
    let mut rest = head;
    while rest.len() > 2 {
        let (a, b) = rest.split_at(rest.len() - 2);
        groups.push(b);
        rest = a;
    }
    if !rest.is_empty() {
        groups.push(rest);
    }
    groups.reverse();
    groups.push(tail);
    format!("₹{}", groups.join(","))
}

/// Value and hint for the "day type" stat tile.
pub fn day_type(order: &DayOrder, has_classes: bool) -> &'static str {
    match order {
        DayOrder::NoClasses(NoClassReason::Sunday) => "Sunday",
        DayOrder::NoClasses(NoClassReason::Holiday(_)) => "Holiday",
        DayOrder::NoClasses(NoClassReason::Exams(_)) => "Exam day",
        DayOrder::NoClasses(NoClassReason::Event(_)) => "No classes",
        DayOrder::Follows(_) | DayOrder::Unknown if has_classes => "Class day",
        _ => "No classes",
    }
}

/// Value and hint for the Today tile. `weekday` is today's real weekday,
/// `classes` the number of classes today's schedule holds.
/// "5 classes" / "Follows Mon's order" (a swapped day), "Holiday" / "Pongal",
/// "Exam day" / "CIA II", "Sunday".
pub fn today_tile(order: &DayOrder, weekday: Weekday, classes: usize) -> (String, Option<String>) {
    let named = |n: &String| (!n.trim().is_empty()).then(|| n.trim().to_string());
    match order {
        DayOrder::NoClasses(NoClassReason::Sunday) => ("Sunday".into(), None),
        DayOrder::NoClasses(NoClassReason::Holiday(n)) => ("Holiday".into(), named(n)),
        DayOrder::NoClasses(NoClassReason::Exams(n)) => ("Exam day".into(), named(n)),
        DayOrder::NoClasses(NoClassReason::Event(n)) => ("No classes".into(), named(n)),
        DayOrder::Follows(_) | DayOrder::Unknown => {
            let value = match classes {
                0 => "No classes".to_string(),
                1 => "1 class".to_string(),
                n => format!("{n} classes"),
            };
            let hint = match order {
                DayOrder::Follows(wd) if *wd != weekday => {
                    Some(format!("Follows {}'s order", weekday_short(*wd)))
                }
                _ => None,
            };
            (value, hint)
        }
    }
}

/// One class of today: start, end, course name. A lab block spanning two
/// periods is one class.
pub type TodayClass = (ClockTime, ClockTime, String);

/// Joins back-to-back periods of the same course (a 2-hour lab) into one class.
pub fn merge_blocks(periods: &[TodayClass]) -> Vec<TodayClass> {
    let mut out: Vec<TodayClass> = Vec::new();
    for (start, end, name) in periods {
        match out.last_mut() {
            // Same course right after (breaks between periods are short).
            Some(last) if last.2 == *name && start.0.saturating_sub(last.1 .0) <= 15 => {
                last.1 = *end;
            }
            _ => out.push((*start, *end, name.clone())),
        }
    }
    out
}

/// Second line of the Today tile on a class day: "Now: Physics · until
/// 11:40 AM", "Next: Physics · 11:00 AM", or "Done for today". `None`
/// when there are no classes.
pub fn next_class_line(classes: &[TodayClass], now: ClockTime) -> Option<String> {
    if classes.is_empty() {
        return None;
    }
    if let Some((_, end, name)) = classes.iter().find(|(s, e, _)| *s <= now && now < *e) {
        return Some(format!("Now: {name} · until {}", format_clock(*end)));
    }
    Some(match classes.iter().find(|(s, _, _)| now < *s) {
        Some((start, _, name)) => format!("Next: {name} · {}", format_clock(*start)),
        None => "Done for today".into(),
    })
}

/// Why there are no classes, for the empty state message.
pub fn no_class_message(order: &DayOrder) -> String {
    match order {
        DayOrder::NoClasses(NoClassReason::Sunday) => "It's Sunday. Enjoy the day off.".into(),
        DayOrder::NoClasses(
            NoClassReason::Holiday(n) | NoClassReason::Exams(n) | NoClassReason::Event(n),
        ) if !n.is_empty() => n.clone(),
        _ => "Nothing is scheduled for today.".into(),
    }
}

/// The meal to show at `hour` (0-23): breakfast until 10, lunch until 15,
/// snacks until 18, dinner after. Falls back to the first meal with items.
pub fn pick_meal(meals: &[MealView], hour: u32) -> Option<&MealView> {
    let want = match hour {
        0..=9 => "breakfast",
        10..=14 => "lunch",
        15..=17 => "snacks",
        _ => "dinner",
    };
    meals
        .iter()
        .find(|m| m.meal.eq_ignore_ascii_case(want) && !m.items.is_empty())
        .or_else(|| meals.iter().find(|m| !m.items.is_empty()))
}

/// "Sambar · Rasam · Poriyal · Curd +3 more" (at most four items shown).
pub fn items_line(items: &[String]) -> String {
    const SHOWN: usize = 4;
    let head = items
        .iter()
        .take(SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" · ");
    match items.len().saturating_sub(SHOWN) {
        0 => head,
        n => format!("{head} +{n} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sastrakit::FeeDueView;

    #[test]
    fn next_class_line_says_now_next_or_done() {
        let t = |h: u16, m: u16| ClockTime(h * 60 + m);
        let periods = vec![
            (t(8, 45), t(9, 35), "Maths".to_string()),
            (t(10, 0), t(10, 50), "Physics Lab".to_string()),
            (t(10, 50), t(11, 40), "Physics Lab".to_string()),
            (t(13, 30), t(14, 20), "Chemistry".to_string()),
        ];
        let classes = merge_blocks(&periods);
        assert_eq!(classes.len(), 3);
        assert_eq!(
            next_class_line(&classes, t(8, 0)).as_deref(),
            Some("Next: Maths · 8:45 AM")
        );
        // Inside the lab block: until its last period ends.
        assert_eq!(
            next_class_line(&classes, t(10, 55)).as_deref(),
            Some("Now: Physics Lab · until 11:40 AM")
        );
        // In a break: the next class.
        assert_eq!(
            next_class_line(&classes, t(12, 0)).as_deref(),
            Some("Next: Chemistry · 1:30 PM")
        );
        assert_eq!(
            next_class_line(&classes, t(14, 20)).as_deref(),
            Some("Done for today")
        );
        assert_eq!(next_class_line(&[], t(9, 0)), None);
    }

    #[test]
    fn today_tile_names_the_day() {
        use NoClassReason::{Event, Exams, Holiday, Sunday};
        let tile = |order, wd, n| today_tile(&order, wd, n);
        assert_eq!(
            tile(DayOrder::Follows(Weekday::Tue), Weekday::Tue, 5),
            ("5 classes".into(), None)
        );
        assert_eq!(
            tile(DayOrder::Follows(Weekday::Mon), Weekday::Sat, 1),
            ("1 class".into(), Some("Follows Mon's order".into()))
        );
        assert_eq!(
            tile(DayOrder::Follows(Weekday::Wed), Weekday::Wed, 0),
            ("No classes".into(), None)
        );
        assert_eq!(
            tile(
                DayOrder::NoClasses(Holiday("Pongal".into())),
                Weekday::Thu,
                0
            ),
            ("Holiday".into(), Some("Pongal".into()))
        );
        assert_eq!(
            tile(DayOrder::NoClasses(Exams("CIA II".into())), Weekday::Mon, 0),
            ("Exam day".into(), Some("CIA II".into()))
        );
        assert_eq!(
            tile(DayOrder::NoClasses(Event(" ".into())), Weekday::Fri, 0),
            ("No classes".into(), None)
        );
        assert_eq!(
            tile(DayOrder::NoClasses(Sunday), Weekday::Sun, 0),
            ("Sunday".into(), None)
        );
        assert_eq!(
            tile(DayOrder::Unknown, Weekday::Sat, 0),
            ("No classes".into(), None)
        );
    }

    fn due(amount: i64, paid: Option<i64>) -> FeeDueView {
        FeeDueView {
            demand_key: "k".into(),
            source: None,
            category: None,
            fee_type: "Tuition".into(),
            academic_year: None,
            amount_paise: amount,
            paid_paise: paid,
            due_date: None,
            status: None,
            semester: None,
        }
    }

    fn meal(name: &str, items: &[&str]) -> MealView {
        MealView {
            meal: name.into(),
            items: items.iter().map(|s| (*s).into()).collect(),
        }
    }

    #[test]
    fn first_name_title_cases() {
        assert_eq!(first_name("PUNITH KUMAR").as_deref(), Some("Punith"));
        assert_eq!(first_name("  "), None);
    }

    #[test]
    fn cgpa_takes_latest_semester_with_value() {
        let r = |s, c| SemesterResultView {
            semester_no: s,
            sgpa: None,
            cgpa: c,
        };
        assert_eq!(
            latest_cgpa(&[r(1, Some(8.0)), r(3, Some(8.416)), r(4, None)]).as_deref(),
            Some("8.42")
        );
        assert_eq!(latest_cgpa(&[]), None);
    }

    #[test]
    fn fee_due_sums_outstanding_only() {
        assert_eq!(fee_due_inr(&FeesView::default()), None);
        let fees = FeesView {
            dues: vec![due(1_000_00, Some(400_00)), due(500_00, Some(900_00))],
            receipts: vec![],
        };
        assert_eq!(fee_due_inr(&fees), Some(600));
    }

    #[test]
    fn inr_uses_indian_grouping() {
        assert_eq!(format_inr(0), "₹0");
        assert_eq!(format_inr(999), "₹999");
        assert_eq!(format_inr(1000), "₹1,000");
        assert_eq!(format_inr(125_000), "₹1,25,000");
        assert_eq!(format_inr(12_345_678), "₹1,23,45,678");
    }

    #[test]
    fn day_type_labels() {
        assert_eq!(
            day_type(&DayOrder::NoClasses(NoClassReason::Sunday), false),
            "Sunday"
        );
        assert_eq!(day_type(&DayOrder::Unknown, true), "Class day");
        assert_eq!(day_type(&DayOrder::Unknown, false), "No classes");
    }

    #[test]
    fn meal_follows_the_clock_with_fallback() {
        let meals = [
            meal("Breakfast", &["Idli"]),
            meal("Lunch", &["Rice", "Dal"]),
            meal("Dinner", &[]),
        ];
        assert_eq!(pick_meal(&meals, 12).unwrap().meal, "Lunch");
        assert_eq!(pick_meal(&meals, 20).unwrap().meal, "Breakfast");
        assert!(pick_meal(&[], 12).is_none());
    }

    #[test]
    fn items_line_truncates() {
        let items: Vec<String> = ["A", "B", "C", "D", "E", "F"]
            .iter()
            .map(|s| (*s).into())
            .collect();
        assert_eq!(items_line(&items), "A · B · C · D +2 more");
        assert_eq!(items_line(&items[..2]), "A · B");
    }
}
