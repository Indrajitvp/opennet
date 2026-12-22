//! The mess menu card: which meal is on the card, and what it serves.
//! Pure: the campus (IST) clock, the chosen mess and its cached menu are
//! parameters, so every rule is unit-testable.

use crate::features::mess::{
    logic::{day_menu, parity_on},
    model::{ClockTime, LocalDate, LocalDateTime, MealKind, MessMenu, UserPin},
};
use crate::features::timetable::logic::{add_days, short_date_label, weekday_of};

/// Meal switch times on the campus clock, fixed for every mess and weekday.
const LUNCH: u16 = 11 * 60;
const SNACKS: u16 = 15 * 60;
const DINNER: u16 = 18 * 60 + 30;

/// Display strings only. No account, mess id or student detail.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct MessCard {
    /// `ready`, `empty`, `no_menu`, `no_mess` or `day_scholar`.
    pub state: &'static str,
    /// The meal ("Lunch"), or the card's name when there is no meal to show.
    pub title: String,
    /// "Boys Mess · Odd week · Mon, 21 Dec".
    pub subtitle: String,
    pub items: Vec<String>,
    /// The day's highlight line, when the menu has one.
    pub special: String,
    /// Explains the states that have no menu to show.
    pub message: String,
    /// Where a tap goes: `mess:YYYY-MM-DD`, `mess:picker` or `home`.
    pub tap: String,
}

/// What the card is built from.
pub struct Source<'a> {
    pub day_scholar: bool,
    /// Display name of the chosen mess; `None` until the student picks one.
    pub mess: Option<&'a str>,
    /// Cached menu of that mess; `None` before it was ever downloaded.
    pub menu: Option<&'a MessMenu>,
    pub pin: Option<&'a UserPin>,
}

/// The meal on the card at `time`: breakfast from midnight, then lunch,
/// snacks and dinner.
pub fn meal_at(time: ClockTime) -> MealKind {
    match time.0 {
        t if t < LUNCH => MealKind::Breakfast,
        t if t < SNACKS => MealKind::Lunch,
        t if t < DINNER => MealKind::Snacks,
        _ => MealKind::Dinner,
    }
}

/// Next moment the meal or the date changes: the next switch time, else
/// midnight.
pub fn next_change(now: LocalDateTime) -> LocalDateTime {
    match [LUNCH, SNACKS, DINNER]
        .into_iter()
        .find(|&t| t > now.time.0)
    {
        Some(t) => LocalDateTime {
            date: now.date,
            time: ClockTime(t),
        },
        None => LocalDateTime {
            date: add_days(now.date, 1),
            time: ClockTime(0),
        },
    }
}

fn message(state: &'static str, title: &str, text: &str, tap: &str) -> MessCard {
    MessCard {
        state,
        title: title.into(),
        subtitle: String::new(),
        items: Vec::new(),
        special: String::new(),
        message: text.into(),
        tap: tap.into(),
    }
}

pub fn mess_card(now: LocalDateTime, source: &Source) -> MessCard {
    if source.day_scholar {
        return message(
            "day_scholar",
            "Mess menu",
            "Day scholars don't have a mess menu.",
            "home",
        );
    }
    let Some(name) = source.mess else {
        return message(
            "no_mess",
            "Mess menu",
            "Choose your mess in OpenNet.",
            "mess:picker",
        );
    };
    let date: LocalDate = now.date;
    let tap = format!("mess:{}", date_key(date));
    let Some(menu) = source.menu else {
        return message(
            "no_menu",
            "Mess menu",
            "Open OpenNet to download the menu.",
            "home",
        );
    };
    let kind = meal_at(now.time);
    let parity = parity_on(date, source.pin, menu.anchors.as_ref()).0;
    let day = day_menu(menu, parity, weekday_of(date));
    let items: Vec<String> = day
        .and_then(|d| d.meals.iter().find(|m| m.kind == kind))
        .map_or_else(Vec::new, |m| {
            m.items.iter().map(|i| i.name.clone()).collect()
        });
    let state = if items.is_empty() { "empty" } else { "ready" };
    MessCard {
        state,
        title: kind.label().into(),
        subtitle: format!("{name} · {} · {}", parity.label(), short_date_label(date)),
        items,
        special: day.and_then(|d| d.special.clone()).unwrap_or_default(),
        message: if state == "empty" {
            "No items listed.".into()
        } else {
            String::new()
        },
        tap,
    }
}

fn date_key(d: LocalDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::mess::{
        logic::{default_timings, pin_for},
        model::{DayMenu, Diet, Meal, MenuItem, MessId, WeekParity, Weekday},
    };

    fn at(day: u8, h: u16, m: u16) -> LocalDateTime {
        LocalDateTime {
            date: LocalDate {
                year: 2026,
                month: 12,
                day,
            },
            time: ClockTime(h * 60 + m),
        }
    }

    fn item(name: &str) -> MenuItem {
        MenuItem {
            name: name.into(),
            diet: Diet::Veg,
        }
    }

    /// Every meal of every weekday names the week and meal, so a wrong
    /// parity or meal shows up in the text.
    fn menu() -> MessMenu {
        let week = |tag: &str| {
            [
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
                Weekday::Sat,
                Weekday::Sun,
            ]
            .into_iter()
            .map(|weekday| DayMenu {
                weekday,
                meals: [
                    MealKind::Breakfast,
                    MealKind::Lunch,
                    MealKind::Snacks,
                    MealKind::Dinner,
                ]
                .into_iter()
                .map(|kind| Meal {
                    kind,
                    items: vec![item(&format!("{tag} {weekday:?} {}", kind.label()))],
                })
                .collect(),
                special: (weekday == Weekday::Sun).then(|| format!("{tag} feast")),
            })
            .collect()
        };
        MessMenu {
            mess: MessId("boys_mess".into()),
            odd: week("odd"),
            even: week("even"),
            timings: default_timings(),
            anchors: None,
            revision: "r1".into(),
        }
    }

    fn card(now: LocalDateTime, menu: &MessMenu, pin: Option<&UserPin>) -> MessCard {
        mess_card(
            now,
            &Source {
                day_scholar: false,
                mess: Some("Boys Mess"),
                menu: Some(menu),
                pin,
            },
        )
    }

    #[test]
    fn meals_switch_at_the_campus_times() {
        let m = |h: u16, min: u16| meal_at(ClockTime(h * 60 + min));
        assert_eq!(m(0, 0), MealKind::Breakfast);
        assert_eq!(m(10, 59), MealKind::Breakfast);
        assert_eq!(m(11, 0), MealKind::Lunch);
        assert_eq!(m(14, 59), MealKind::Lunch);
        assert_eq!(m(15, 0), MealKind::Snacks);
        assert_eq!(m(18, 29), MealKind::Snacks);
        assert_eq!(m(18, 30), MealKind::Dinner);
        assert_eq!(m(23, 59), MealKind::Dinner);
    }

    #[test]
    fn next_change_is_the_next_switch_or_midnight() {
        assert_eq!(next_change(at(2, 0, 0)), at(2, 11, 0));
        assert_eq!(next_change(at(2, 10, 59)), at(2, 11, 0));
        assert_eq!(next_change(at(2, 11, 0)), at(2, 15, 0));
        assert_eq!(next_change(at(2, 15, 0)), at(2, 18, 30));
        assert_eq!(next_change(at(2, 18, 30)), at(3, 0, 0));
        assert_eq!(next_change(at(31, 23, 59)).date.day, 1);
    }

    #[test]
    fn the_card_serves_the_meal_of_the_clock() {
        let menu = menu();
        // 2026-12-14 is a Monday; the built-in anchor decides its parity.
        let breakfast = card(at(14, 10, 59), &menu, None);
        let lunch = card(at(14, 11, 0), &menu, None);
        assert_eq!(breakfast.title, "Breakfast");
        assert_eq!(lunch.title, "Lunch");
        assert!(breakfast.items[0].ends_with("Mon Breakfast"));
        assert!(lunch.items[0].ends_with("Mon Lunch"));
        assert_eq!(lunch.state, "ready");
        assert_eq!(lunch.tap, "mess:2026-12-14");
        assert!(lunch.subtitle.starts_with("Boys Mess · "));
        assert!(lunch.subtitle.ends_with("Mon, 14 Dec"));
    }

    #[test]
    fn sunday_dinner_hands_over_to_the_next_weeks_breakfast() {
        let menu = menu();
        // Pin the week of Mon 14 Dec as odd, so Mon 21 Dec is even.
        let pin = pin_for(at(14, 0, 0).date, WeekParity::Odd, at(14, 0, 0).date);
        let dinner = card(at(20, 18, 30), &menu, Some(&pin));
        let breakfast = card(at(21, 0, 0), &menu, Some(&pin));
        assert_eq!(dinner.items, ["odd Sun Dinner"]);
        assert!(dinner.subtitle.contains("Odd week"));
        assert_eq!(dinner.special, "odd feast");
        assert_eq!(breakfast.items, ["even Mon Breakfast"]);
        assert!(breakfast.subtitle.contains("Even week"));
        assert_eq!(breakfast.special, "");
        assert_eq!(breakfast.tap, "mess:2026-12-21");
    }

    #[test]
    fn a_pinned_week_flips_the_menu() {
        let menu = menu();
        let week = at(14, 0, 0).date;
        let odd = pin_for(week, WeekParity::Odd, week);
        let even = pin_for(week, WeekParity::Even, week);
        assert!(card(at(16, 12, 0), &menu, Some(&odd)).items[0].starts_with("odd "));
        assert!(card(at(16, 12, 0), &menu, Some(&even)).items[0].starts_with("even "));
    }

    #[test]
    fn states_without_a_menu_stay_separate() {
        let menu = menu();
        let source = |day_scholar, mess, menu| Source {
            day_scholar,
            mess,
            menu,
            pin: None,
        };
        let now = at(14, 12, 0);

        let no_mess = mess_card(now, &source(false, None, None));
        assert_eq!(
            (no_mess.state, no_mess.tap.as_str()),
            ("no_mess", "mess:picker")
        );

        let no_menu = mess_card(now, &source(false, Some("Boys Mess"), None));
        assert_eq!((no_menu.state, no_menu.tap.as_str()), ("no_menu", "home"));
        assert_eq!(no_menu.items.len(), 0);

        let scholar = mess_card(now, &source(true, Some("Boys Mess"), Some(&menu)));
        assert_eq!(
            (scholar.state, scholar.tap.as_str()),
            ("day_scholar", "home")
        );
        assert_eq!(scholar.items.len(), 0);
    }

    #[test]
    fn a_meal_without_items_says_so_instead_of_showing_another_meal() {
        let mut menu = menu();
        for day in menu.odd.iter_mut().chain(menu.even.iter_mut()) {
            for meal in &mut day.meals {
                if meal.kind == MealKind::Snacks {
                    meal.items.clear();
                }
            }
        }
        let card = card(at(14, 16, 0), &menu, None);
        assert_eq!(card.state, "empty");
        assert_eq!(card.title, "Snacks");
        assert_eq!(card.items.len(), 0);
        assert_eq!(card.message, "No items listed.");
        assert_eq!(card.tap, "mess:2026-12-14");
    }
}
