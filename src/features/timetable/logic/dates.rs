//! Calendar dates, weekdays and per-date day order.

use crate::features::timetable::model::{CalendarDay, DayOrder, LocalDate, NoClassReason, Weekday};

/// Days since 1970-01-01 (proleptic Gregorian, Howard Hinnant's algorithm).
fn days_from_civil(d: LocalDate) -> i64 {
    let y = i64::from(d.year) - i64::from(d.month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(d.month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> LocalDate {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    LocalDate { year, month, day }
}

/// Three-letter label ("Mon").
pub fn weekday_short(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

/// "Mon, 4 Jan" for compact labels.
pub fn short_date_label(date: LocalDate) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS
        .get(usize::from(date.month).wrapping_sub(1))
        .copied()
        .unwrap_or("?");
    format!("{}, {} {month}", weekday_short(weekday_of(date)), date.day)
}

/// Weekday of a calendar date (pure arithmetic, no timezone).
pub fn weekday_of(date: LocalDate) -> Weekday {
    // 1970-01-01 was a Thursday.
    match (days_from_civil(date) + 3).rem_euclid(7) {
        0 => Weekday::Mon,
        1 => Weekday::Tue,
        2 => Weekday::Wed,
        3 => Weekday::Thu,
        4 => Weekday::Fri,
        5 => Weekday::Sat,
        _ => Weekday::Sun,
    }
}

/// Adds (or subtracts) whole days to a date.
pub fn add_days(date: LocalDate, days: i32) -> LocalDate {
    civil_from_days(days_from_civil(date) + i64::from(days))
}

/// Monday of the week containing `date`; on Sunday, the *next* Monday
/// (the upcoming teaching week is what users want to see).
pub fn teaching_week_start(date: LocalDate) -> LocalDate {
    let back = match weekday_of(date) {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => -1,
    };
    add_days(date, -back)
}

/// Parses a weekday from free text ("Wednesday order", "45 - Wed",
/// "Monday"). Whole-word match only, so "month" is not Monday.
pub fn parse_weekday_label(text: &str) -> Option<Weekday> {
    todo!()
}

/// Holiday name used for a Saturday the academic calendar doesn't list as a
/// working day (Saturday classes are rare and always on the calendar).
pub const SATURDAY_HOLIDAY: &str = "Saturday";

/// Day order for a date. Precedence: user `day_orders` override, then the
/// calendar source, then the default (weekday follows itself Mon–Fri,
/// Sunday = no classes, Saturday = holiday). Applies to every date, not
/// only Saturdays, so weekday holidays are respected too.
pub fn day_order_for(
    date: LocalDate,
    user_overrides: &[CalendarDay],
    calendar: &[CalendarDay],
) -> DayOrder {
    if let Some(d) = user_overrides
        .iter()
        .chain(calendar)
        .find(|d| d.date == date)
    {
        return d.order.clone();
    }
    match weekday_of(date) {
        Weekday::Sun => DayOrder::NoClasses(NoClassReason::Sunday),
        Weekday::Sat => DayOrder::NoClasses(NoClassReason::Holiday(SATURDAY_HOLIDAY.into())),
        wd => DayOrder::Follows(wd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(year: i32, month: u8, day: u8) -> LocalDate {
        LocalDate { year, month, day }
    }

    #[test]
    fn short_date_labels() {
        assert_eq!(short_date_label(d(2027, 1, 4)), "Mon, 4 Jan");
        assert_eq!(short_date_label(d(2026, 12, 14)), "Mon, 14 Dec");
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday_of(d(2026, 12, 3)), Weekday::Thu);
        assert_eq!(weekday_of(d(2024, 2, 29)), Weekday::Thu);
        assert_eq!(weekday_of(d(2026, 12, 6)), Weekday::Sun);
        assert_eq!(weekday_of(d(1970, 1, 1)), Weekday::Thu);
    }

    #[test]
    fn add_across_boundaries() {
        assert_eq!(add_days(d(2026, 12, 31), 1), d(2027, 1, 1));
        assert_eq!(add_days(d(2024, 3, 1), -1), d(2024, 2, 29));
        assert_eq!(add_days(d(2026, 12, 3), 0), d(2026, 12, 3));
    }

    #[test]
    fn week_start() {
        assert_eq!(teaching_week_start(d(2026, 12, 3)), d(2026, 11, 30));
        assert_eq!(teaching_week_start(d(2026, 11, 30)), d(2026, 11, 30));
        // Sunday jumps to the upcoming Monday.
        assert_eq!(teaching_week_start(d(2026, 12, 6)), d(2026, 12, 7));
    }

    #[test]
    fn day_order_precedence() {
        let date = d(2026, 12, 5); // Saturday
        assert_eq!(
            day_order_for(date, &[], &[]),
            DayOrder::NoClasses(NoClassReason::Holiday(SATURDAY_HOLIDAY.into()))
        );
        let cal = [CalendarDay {
            date,
            order: DayOrder::Follows(Weekday::Wed),
        }];
        let user = [CalendarDay {
            date,
            order: DayOrder::Follows(Weekday::Mon),
        }];
        assert_eq!(
            day_order_for(date, &[], &cal),
            DayOrder::Follows(Weekday::Wed)
        );
        assert_eq!(
            day_order_for(date, &user, &cal),
            DayOrder::Follows(Weekday::Mon)
        );
        assert_eq!(
            day_order_for(d(2026, 12, 6), &[], &[]),
            DayOrder::NoClasses(NoClassReason::Sunday)
        );
        assert_eq!(
            day_order_for(d(2026, 12, 3), &[], &[]),
            DayOrder::Follows(Weekday::Thu)
        );
    }
}
