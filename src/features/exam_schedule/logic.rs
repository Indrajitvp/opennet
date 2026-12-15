//! Pure functions: parse portal strings, classify, derive rows, sort, group,
//! countdown and change text. `today` is always a parameter.

use std::cmp::Ordering;

use chrono::Datelike;

use super::model::{
    ClockTime, Exam, ExamChange, ExamGroup, ExamHint, ExamKey, ExamKind, ExamRow, ExamStatus,
    ExamTime, GroupBy, LocalDate, Session, SortDir, SortKey, Weekday,
};

// ── dates ──────────────────────────────────────────────────────────────────

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Builds a validated date.
pub fn make_date(year: i32, month: u8, day: u8) -> Option<LocalDate> {
    (1..=12)
        .contains(&month)
        .then(|| days_in_month(year, month))
        .filter(|max| (1..=*max).contains(&day))
        .map(|_| LocalDate { year, month, day })
}

/// Parses the portal date ("dd-mm-yyyy", also "dd/mm/yyyy", "yyyy-mm-dd").
/// Never falls back to a locale-dependent parser.
pub fn parse_date(raw: &str) -> Option<LocalDate> {
    let parts: Vec<&str> = raw.trim().split(['-', '/']).map(str::trim).collect();
    let [a, b, c] = parts.as_slice() else {
        return None;
    };
    if ![a, b, c]
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    let (year, month, day) = if a.len() == 4 {
        (a, b, c)
    } else if c.len() == 4 {
        (c, b, a)
    } else {
        return None;
    };
    make_date(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
}

/// Converts a chrono date (sastrakit's type) into the feature's date.
pub fn from_naive(date: chrono::NaiveDate) -> LocalDate {
    LocalDate {
        year: date.year(),
        month: date.month() as u8,
        day: date.day() as u8,
    }
}

/// Weekday of a date (Zeller/Sakamoto; no clock or locale).
pub fn weekday_of(date: LocalDate) -> Weekday {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let m = usize::from(date.month.clamp(1, 12)) - 1;
    let y = if date.month < 3 {
        date.year - 1
    } else {
        date.year
    };
    let n = (y + y / 4 - y / 100 + y / 400 + T[m] + i32::from(date.day)).rem_euclid(7);
    match n {
        0 => Weekday::Sun,
        1 => Weekday::Mon,
        2 => Weekday::Tue,
        3 => Weekday::Wed,
        4 => Weekday::Thu,
        5 => Weekday::Fri,
        _ => Weekday::Sat,
    }
}

/// Days since 1970-01-01 (proleptic Gregorian).
fn day_number(date: LocalDate) -> i64 {
    let y = i64::from(date.year) - i64::from(date.month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(date.month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(date.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Signed whole days from `today` to `date` (0 = today).
pub fn days_between(today: LocalDate, date: LocalDate) -> i32 {
    (day_number(date) - day_number(today)) as i32
}

/// "Mon".
pub fn weekday_short(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

/// "Dec".
pub fn month_short(month: u8) -> &'static str {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    NAMES
        .get(usize::from(month.saturating_sub(1)))
        .copied()
        .unwrap_or("?")
}

/// "08 Dec".
pub fn day_month_label(date: LocalDate) -> String {
    format!("{:02} {}", date.day, month_short(date.month))
}

/// "Mon 08 Dec" (toasts, compact rows).
pub fn date_label(date: LocalDate) -> String {
    format!(
        "{} {}",
        weekday_short(weekday_of(date)),
        day_month_label(date)
    )
}

// ── times ──────────────────────────────────────────────────────────────────

/// "FN"/"AN".
pub fn session_label(session: Session) -> &'static str {
    match session {
        Session::Forenoon => "FN",
        Session::Afternoon => "AN",
        Session::Unknown => "",
    }
}

/// Session implied by a start time.
pub fn session_from_start(start: Option<ClockTime>) -> Session {
    match start {
        Some(ClockTime(m)) if m < 12 * 60 => Session::Forenoon,
        Some(_) => Session::Afternoon,
        None => Session::Unknown,
    }
}

/// "10:00" (24-hour).
pub fn format_clock(time: ClockTime) -> String {
    format!("{:02}:{:02}", time.0 / 60, time.0 % 60)
}

/// "10:00–13:00", "10:00" or the raw portal text when nothing parsed.
pub fn time_range_label(time: &ExamTime) -> String {
    match (time.start, time.end) {
        (Some(s), Some(e)) => format!("{}\u{2013}{}", format_clock(s), format_clock(e)),
        (Some(s), None) => format_clock(s),
        _ => time.raw.clone(),
    }
}

/// One clock reading: "10:00 AM", "01.00 PM", "13:00". Hours without a meridiem stay as written.
fn parse_clock(segment: &str) -> Option<(u16, u16, Option<bool>)> {
    let upper = segment.to_ascii_uppercase();
    let start = upper.find(|c: char| c.is_ascii_digit())?;
    let rest = &upper[start..];
    let hour_len = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let hour: u16 = rest[..hour_len].parse().ok()?;
    let after = &rest[hour_len..];
    let (minute, tail) = match after.strip_prefix([':', '.']) {
        Some(m) => {
            let len = m.find(|c: char| !c.is_ascii_digit()).unwrap_or(m.len());
            (m[..len].parse::<u16>().ok()?, &m[len..])
        }
        None => (0, after),
    };
    let tail: String = tail.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let pm = if tail.starts_with("PM") {
        Some(true)
    } else if tail.starts_with("AM") {
        Some(false)
    } else {
        None
    };
    (hour < 24 && minute < 60).then_some((hour, minute, pm))
}

fn to_minutes(hour: u16, minute: u16, pm: Option<bool>) -> u16 {
    let h = match pm {
        Some(true) if hour < 12 => hour + 12,
        Some(false) if hour == 12 => 0,
        _ => hour,
    };
    h * 60 + minute
}

/// Parses "10:00 AM - 01:00 PM" / "FN" / "AN" into an `ExamTime`;
/// session derived from start when no label. Keeps `raw` on failure.
pub fn parse_time(raw: &str) -> ExamTime {
    let raw_trim = raw.trim();
    let normalized = raw_trim.replace(['\u{2013}', '\u{2014}'], "-");
    let mut segments = normalized.split('-');
    let first = segments.next().and_then(parse_clock);
    let second = segments.next().and_then(parse_clock);

    let start = first.map(|(h, m, pm)| to_minutes(h, m, pm));
    let mut end = second.map(|(h, m, pm)| to_minutes(h, m, pm));
    // "10:00 - 01:00" with no meridiem: the end must be in the afternoon.
    if let (Some(s), Some(e), Some((_, _, None))) = (start, end, second) {
        if e <= s && e + 12 * 60 < 24 * 60 {
            end = Some(e + 12 * 60);
        }
    }

    let label = raw_trim
        .to_ascii_uppercase()
        .split(|c: char| !c.is_ascii_alphabetic())
        .find_map(|w| match w {
            "FN" | "FORENOON" => Some(Session::Forenoon),
            "AN" | "AFTERNOON" => Some(Session::Afternoon),
            _ => None,
        });
    let start = start.map(ClockTime);
    ExamTime {
        start,
        end: end.map(ClockTime),
        session: label.unwrap_or_else(|| session_from_start(start)),
        raw: raw_trim.to_string(),
    }
}

// ── classification and normalisation ───────────────────────────────────────

/// Classifies an exam. Uses an explicit sastrakit kind when present (`kind_label` is the
/// portal's exam type text); else lab if `code` is in `lab_codes` (from the timetable),
/// else EndSem.
pub fn classify(code: &str, kind_label: &str, lab_codes: &[String]) -> ExamKind {
    let l = kind_label.to_ascii_lowercase();
    if l.contains("lab") || l.contains("practical") {
        ExamKind::Lab
    } else if l.contains("cia") || l.contains("internal") || l.contains("mid") {
        ExamKind::Cia
    } else if lab_codes.iter().any(|c| c.eq_ignore_ascii_case(code)) {
        ExamKind::Lab
    } else {
        ExamKind::EndSem
    }
}

/// Builds normalised exams from sastrakit rows: trims, parses, drops exact
/// duplicates and rows without a course code.
pub fn normalize(raw: &[sastrakit::ExamView], lab_codes: &[String]) -> Vec<Exam> {
    let mut out: Vec<Exam> = Vec::new();
    for row in raw {
        let code = row.course_code.trim();
        if code.is_empty() {
            continue;
        }
        let date = row.exam_date.map(from_naive);
        let clock = |t: chrono::NaiveTime| {
            use chrono::Timelike;
            ClockTime((t.hour() * 60 + t.minute()) as u16)
        };
        let label = row.session_label.as_deref().unwrap_or("").trim();
        let mut time = match (row.start_time, row.end_time) {
            (None, None) => parse_time(label),
            (s, e) => {
                let start = s.map(clock);
                let end = e.map(clock);
                let session = parse_time(label).session;
                ExamTime {
                    start,
                    end,
                    session: if session == Session::Unknown {
                        session_from_start(start)
                    } else {
                        session
                    },
                    raw: String::new(),
                }
            }
        };
        if time.raw.is_empty() {
            time.raw = time_range_label(&time);
        }
        let non_empty = |s: &Option<String>| {
            s.as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let exam = Exam {
            key: ExamKey {
                course_code: code.to_string(),
                kind: classify(code, &row.exam_type, lab_codes),
            },
            course_name: non_empty(&row.course_title).unwrap_or_else(|| code.to_string()),
            date,
            weekday: date.map(weekday_of),
            time,
            venue: non_empty(&row.venue),
            seat: non_empty(&row.seat),
            portal_status: row.status_note.as_deref().unwrap_or("").trim().to_string(),
            set_by_you: false,
        };
        if !out.contains(&exam) {
            out.push(exam);
        }
    }
    out
}

/// Stable table row key: course, kind and date.
pub fn row_key(exam: &Exam) -> String {
    let date = exam.date.map_or_else(
        || "tba".to_string(),
        |d| format!("{:04}{:02}{:02}", d.year, d.month, d.day),
    );
    format!("{}:{:?}:{date}", exam.key.course_code, exam.key.kind)
}

// ── rows, sorting, grouping ────────────────────────────────────────────────

/// Derives status + countdown for every exam. `Next` = all exams on the
/// earliest date strictly after today.
///
/// The semester's exams are over once every dated exam (the portal's or one
/// the student set) is in the past. Exams still without a date then move to
/// Past: the circular never came, or the student didn't set it. The end of
/// the exams differs every semester, so this follows the dates themselves.
pub fn build_rows(exams: &[Exam], today: LocalDate) -> Vec<ExamRow> {
    let days: Vec<Option<i32>> = exams
        .iter()
        .map(|e| e.date.map(|d| days_between(today, d)))
        .collect();
    let next = days.iter().flatten().copied().filter(|d| *d > 0).min();
    let semester_over = days.iter().flatten().max().is_some_and(|last| *last < 0);
    exams
        .iter()
        .zip(days)
        .map(|(exam, days_left)| {
            let status = match days_left {
                None if semester_over => ExamStatus::Past,
                None => ExamStatus::Undated,
                Some(d) if d < 0 => ExamStatus::Past,
                Some(0) => ExamStatus::Today,
                Some(d) if Some(d) == next => ExamStatus::Next,
                Some(_) => ExamStatus::Upcoming,
            };
            ExamRow {
                exam: exam.clone(),
                status,
                days_left,
            }
        })
        .collect()
}

/// Undated rows after dated ones, whatever the direction.
fn undated_last(a: &ExamRow, b: &ExamRow) -> Ordering {
    a.exam.date.is_none().cmp(&b.exam.date.is_none())
}

fn by_date_time_code(a: &ExamRow, b: &ExamRow) -> Ordering {
    a.exam
        .date
        .cmp(&b.exam.date)
        .then(a.exam.time.start.cmp(&b.exam.time.start))
        .then(a.exam.key.course_code.cmp(&b.exam.key.course_code))
}

/// Stable sort; ties break by date, start time, course code. Undated rows last.
pub fn sort_rows(rows: &mut [ExamRow], key: SortKey, dir: SortDir) {
    let flip = |o: Ordering| if dir == SortDir::Desc { o.reverse() } else { o };
    rows.sort_by(|a, b| {
        undated_last(a, b).then_with(|| match key {
            SortKey::Date => flip(by_date_time_code(a, b)),
            SortKey::Course => flip(a.exam.key.course_code.cmp(&b.exam.key.course_code))
                .then_with(|| by_date_time_code(a, b)),
            SortKey::Kind => {
                flip(a.exam.key.kind.cmp(&b.exam.key.kind)).then_with(|| by_date_time_code(a, b))
            }
        })
    });
}

fn kind_title(kind: ExamKind) -> &'static str {
    match kind {
        ExamKind::Cia => "CIA",
        ExamKind::EndSem => "End-sem",
        ExamKind::Lab => "Lab",
        ExamKind::Other => "Other",
    }
}

/// Header text for an exam kind ("End-sem").
pub fn kind_label(kind: ExamKind) -> &'static str {
    kind_title(kind)
}

fn group_status(rows: &[ExamRow]) -> ExamStatus {
    if rows.iter().any(|r| r.status == ExamStatus::Today) {
        ExamStatus::Today
    } else if !rows.is_empty() && rows.iter().all(|r| r.status == ExamStatus::Past) {
        ExamStatus::Past
    } else if rows.iter().any(|r| r.status == ExamStatus::Next) {
        ExamStatus::Next
    } else {
        ExamStatus::Upcoming
    }
}

/// Splits sorted rows into sticky-header groups (kind order: CIA, End-sem,
/// Lab, Other). `GroupBy::None` yields one untitled group.
pub fn group_rows(rows: Vec<ExamRow>, by: GroupBy) -> Vec<ExamGroup> {
    if rows.is_empty() {
        return Vec::new();
    }
    match by {
        GroupBy::None => vec![ExamGroup {
            title: String::new(),
            subtitle: None,
            status: group_status(&rows),
            rows,
        }],
        GroupBy::Date => {
            let mut groups: Vec<ExamGroup> = Vec::new();
            let mut current: Option<Option<LocalDate>> = None;
            for row in rows {
                if current != Some(row.exam.date) {
                    current = Some(row.exam.date);
                    let (title, subtitle) = match row.exam.date {
                        Some(d) => (
                            format!("{}, {}", weekday_short(weekday_of(d)), day_month_label(d)),
                            Some(countdown_label(row.days_left)),
                        ),
                        None => ("TBA".to_string(), None),
                    };
                    groups.push(ExamGroup {
                        title,
                        subtitle,
                        status: row.status,
                        rows: Vec::new(),
                    });
                }
                if let Some(g) = groups.last_mut() {
                    g.rows.push(row);
                }
            }
            groups
        }
        GroupBy::Kind => {
            let mut groups = Vec::new();
            for kind in [
                ExamKind::Cia,
                ExamKind::EndSem,
                ExamKind::Lab,
                ExamKind::Other,
            ] {
                let rows: Vec<ExamRow> = rows
                    .iter()
                    .filter(|r| r.exam.key.kind == kind)
                    .cloned()
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                let n = rows.len();
                groups.push(ExamGroup {
                    title: kind_title(kind).to_string(),
                    subtitle: Some(format!("{n} {}", if n == 1 { "exam" } else { "exams" })),
                    status: group_status(&rows),
                    rows,
                });
            }
            groups
        }
    }
}

// ── copy ───────────────────────────────────────────────────────────────────

/// Countdown text: "Today", "Tomorrow", "in 5 days", "3 days ago", "TBA".
pub fn countdown_label(days_left: Option<i32>) -> String {
    match days_left {
        None => "TBA".into(),
        Some(0) => "Today".into(),
        Some(1) => "Tomorrow".into(),
        Some(d) if d > 1 => format!("in {d} days"),
        Some(-1) => "1 day ago".into(),
        Some(d) => format!("{} days ago", -d),
    }
}

/// Short countdown for tight layouts: "Today", "5d", "3d ago", "TBA".
pub fn countdown_short(days_left: Option<i32>) -> String {
    match days_left {
        None => "TBA".into(),
        Some(0) => "Today".into(),
        Some(d) if d > 0 => format!("{d}d"),
        Some(d) => format!("{}d ago", -d),
    }
}

/// Home tile hint from the current rows.
pub fn exam_hint(rows: &[ExamRow]) -> ExamHint {
    let today: Vec<Exam> = rows
        .iter()
        .filter(|r| r.status == ExamStatus::Today)
        .map(|r| r.exam.clone())
        .collect();
    if !today.is_empty() {
        return ExamHint::Today(today);
    }
    rows.iter()
        .filter(|r| r.status == ExamStatus::Next)
        .min_by(|a, b| by_date_time_code(a, b))
        .and_then(|r| {
            r.days_left.map(|days_left| ExamHint::Next {
                exam: r.exam.clone(),
                days_left,
            })
        })
        .unwrap_or(ExamHint::None)
}

/// One toast line for a batch of changes ("Maths moved to Mon 08 Dec",
/// "3 exam dates changed"). `None` when nothing user-visible changed.
pub fn change_toast(changes: &[ExamChange], exams: &[Exam]) -> Option<String> {
    match changes {
        [] => None,
        [one] => Some(match one {
            ExamChange::Added(key) => {
                let date = exams
                    .iter()
                    .find(|e| &e.key == key)
                    .and_then(|e| e.date)
                    .map(|d| format!(" on {}", date_label(d)))
                    .unwrap_or_default();
                format!("New exam: {}{date}", key.course_code)
            }
            ExamChange::Rescheduled {
                key, to: Some(d), ..
            } => {
                format!("{} moved to {}", key.course_code, date_label(*d))
            }
            ExamChange::Rescheduled { key, to: None, .. } => {
                format!("{} date to be announced", key.course_code)
            }
            ExamChange::TimeChanged(key) => format!("{} time changed", key.course_code),
            ExamChange::Removed(key) => format!("{} removed from schedule", key.course_code),
        }),
        many if many.iter().all(|c| matches!(c, ExamChange::Added(_))) => {
            Some(format!("New exam schedule: {} exams", many.len()))
        }
        many => Some(format!("{} exam dates changed", many.len())),
    }
}

/// INTERIM until sastrakit emits `ExamChange`s: diff two schedules by `ExamKey`.
/// An exam dropping off after its date (before `today`) isn't news: the
/// portal clears last semester's schedule that way.
pub fn diff(old: &[Exam], new: &[Exam], today: LocalDate) -> Vec<ExamChange> {
    let mut out = Vec::new();
    for n in new {
        match old.iter().find(|o| o.key == n.key) {
            None => out.push(ExamChange::Added(n.key.clone())),
            Some(o) if o.date != n.date => out.push(ExamChange::Rescheduled {
                key: n.key.clone(),
                from: o.date,
                to: n.date,
            }),
            Some(o)
                if (o.time.start, o.time.end, o.time.session)
                    != (n.time.start, n.time.end, n.time.session) =>
            {
                out.push(ExamChange::TimeChanged(n.key.clone()));
            }
            Some(_) => {}
        }
    }
    for o in old {
        let over = o.date.is_some_and(|d| d < today);
        if !over && !new.iter().any(|n| n.key == o.key) {
            out.push(ExamChange::Removed(o.key.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(year: i32, month: u8, day: u8) -> LocalDate {
        LocalDate { year, month, day }
    }

    fn exam(code: &str, kind: ExamKind, date: Option<LocalDate>, start: Option<u16>) -> Exam {
        let start = start.map(ClockTime);
        Exam {
            key: ExamKey {
                course_code: code.into(),
                kind,
            },
            course_name: format!("{code} name"),
            date,
            weekday: date.map(weekday_of),
            time: ExamTime {
                start,
                end: None,
                session: session_from_start(start),
                raw: String::new(),
            },
            venue: None,
            seat: None,
            portal_status: String::new(),
            set_by_you: false,
        }
    }

    fn rows(exams: &[Exam], today: LocalDate) -> Vec<ExamRow> {
        build_rows(exams, today)
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("08-12-2026"), Some(d(2026, 12, 8)));
        assert_eq!(parse_date(" 08/12/2026 "), Some(d(2026, 12, 8)));
        assert_eq!(parse_date("2026-12-08"), Some(d(2026, 12, 8)));
        assert_eq!(parse_date("31-02-2026"), None);
        assert_eq!(parse_date("29-02-2028"), Some(d(2028, 2, 29)));
        assert_eq!(parse_date("29-02-2027"), None);
        assert_eq!(parse_date("TBA"), None);
        assert_eq!(parse_date(""), None);
        assert_eq!(parse_date("1-2-26"), None);
    }

    #[test]
    fn weekdays_and_day_math() {
        assert_eq!(weekday_of(d(2026, 12, 8)), Weekday::Tue);
        assert_eq!(weekday_of(d(2000, 1, 1)), Weekday::Sat);
        assert_eq!(weekday_of(d(2024, 2, 29)), Weekday::Thu);
        assert_eq!(days_between(d(2026, 12, 3), d(2026, 12, 8)), 5);
        assert_eq!(days_between(d(2026, 12, 31), d(2027, 1, 1)), 1);
        assert_eq!(days_between(d(2028, 2, 28), d(2028, 3, 1)), 2);
        assert_eq!(days_between(d(2026, 12, 8), d(2026, 12, 5)), -3);
    }

    #[test]
    fn times() {
        let t = parse_time("10:00 AM - 01:00 PM");
        assert_eq!(t.start, Some(ClockTime(600)));
        assert_eq!(t.end, Some(ClockTime(780)));
        assert_eq!(t.session, Session::Forenoon);
        assert_eq!(time_range_label(&t), "10:00\u{2013}13:00");

        let t = parse_time("02.00 PM - 05.00 PM");
        assert_eq!(t.start, Some(ClockTime(840)));
        assert_eq!(t.session, Session::Afternoon);

        let t = parse_time("10:00 - 01:00");
        assert_eq!(t.end, Some(ClockTime(780)));

        let t = parse_time("AN");
        assert_eq!(t.start, None);
        assert_eq!(t.session, Session::Afternoon);
        assert_eq!(time_range_label(&t), "AN");

        let t = parse_time("sometime");
        assert_eq!(t.session, Session::Unknown);
        assert_eq!(t.raw, "sometime");

        assert_eq!(parse_time("12:00 AM").start, Some(ClockTime(0)));
        assert_eq!(parse_time("12:30 PM").start, Some(ClockTime(750)));
    }

    #[test]
    fn classification() {
        let labs = vec!["CSE110".to_string()];
        assert_eq!(classify("CSE110", "", &labs), ExamKind::Lab);
        assert_eq!(classify("MAT101", "", &labs), ExamKind::EndSem);
        assert_eq!(classify("MAT101", "CIA I", &labs), ExamKind::Cia);
        assert_eq!(classify("MAT101", "Practical", &labs), ExamKind::Lab);
    }

    #[test]
    fn statuses_and_next_covers_whole_date() {
        let today = d(2026, 12, 3);
        let exams = vec![
            exam("A", ExamKind::EndSem, Some(d(2026, 12, 1)), Some(600)),
            exam("B", ExamKind::EndSem, Some(d(2026, 12, 3)), Some(600)),
            exam("C", ExamKind::EndSem, Some(d(2026, 12, 8)), Some(600)),
            exam("D", ExamKind::Lab, Some(d(2026, 12, 8)), Some(840)),
            exam("E", ExamKind::EndSem, Some(d(2026, 12, 10)), Some(600)),
            exam("F", ExamKind::EndSem, None, None),
        ];
        let st: Vec<ExamStatus> = rows(&exams, today).iter().map(|r| r.status).collect();
        assert_eq!(
            st,
            vec![
                ExamStatus::Past,
                ExamStatus::Today,
                ExamStatus::Next,
                ExamStatus::Next,
                ExamStatus::Upcoming,
                ExamStatus::Undated
            ]
        );
    }

    #[test]
    fn undated_exams_move_to_past_once_the_last_exam_is_over() {
        let labs = |today| -> Vec<ExamStatus> {
            let exams = vec![
                exam("A", ExamKind::EndSem, Some(d(2026, 12, 1)), Some(600)),
                exam("B", ExamKind::EndSem, Some(d(2026, 12, 10)), Some(600)),
                exam("LAB", ExamKind::Lab, None, None),
            ];
            rows(&exams, today).iter().map(|r| r.status).collect()
        };
        // B still ahead (or today): the lab may still come.
        assert_eq!(labs(d(2026, 12, 3))[2], ExamStatus::Undated);
        assert_eq!(labs(d(2026, 12, 10))[2], ExamStatus::Undated);
        // The day after the last exam, the semester's exams are over.
        assert_eq!(labs(d(2026, 12, 11))[2], ExamStatus::Past);
        // Nothing dated yet (schedule not out): stays upcoming.
        let only_tba = vec![exam("LAB", ExamKind::Lab, None, None)];
        assert_eq!(
            rows(&only_tba, d(2026, 12, 11))[0].status,
            ExamStatus::Undated
        );
    }

    #[test]
    fn sorts_with_undated_last_in_both_directions() {
        let today = d(2026, 12, 3);
        let exams = vec![
            exam("B", ExamKind::EndSem, Some(d(2026, 12, 8)), Some(840)),
            exam("X", ExamKind::EndSem, None, None),
            exam("A", ExamKind::Lab, Some(d(2026, 12, 8)), Some(600)),
            exam("C", ExamKind::Cia, Some(d(2026, 12, 5)), Some(600)),
        ];
        let mut r = rows(&exams, today);
        sort_rows(&mut r, SortKey::Date, SortDir::Asc);
        let codes = |r: &[ExamRow]| -> Vec<String> {
            r.iter().map(|x| x.exam.key.course_code.clone()).collect()
        };
        assert_eq!(codes(&r), ["C", "A", "B", "X"]);
        sort_rows(&mut r, SortKey::Date, SortDir::Desc);
        assert_eq!(codes(&r), ["B", "A", "C", "X"]);
        sort_rows(&mut r, SortKey::Course, SortDir::Desc);
        assert_eq!(codes(&r), ["C", "B", "A", "X"]);
        sort_rows(&mut r, SortKey::Kind, SortDir::Asc);
        assert_eq!(codes(&r), ["C", "B", "A", "X"]);
    }

    #[test]
    fn groups_by_date_kind_and_none() {
        let today = d(2026, 12, 3);
        let exams = vec![
            exam("A", ExamKind::Lab, Some(d(2026, 12, 8)), Some(600)),
            exam("B", ExamKind::EndSem, Some(d(2026, 12, 8)), Some(840)),
            exam("C", ExamKind::EndSem, Some(d(2026, 12, 10)), Some(600)),
            exam("X", ExamKind::Cia, None, None),
        ];
        let mut r = rows(&exams, today);
        sort_rows(&mut r, SortKey::Date, SortDir::Asc);

        let g = group_rows(r.clone(), GroupBy::Date);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].title, "Tue, 08 Dec");
        assert_eq!(g[0].subtitle.as_deref(), Some("in 5 days"));
        assert_eq!(g[0].rows.len(), 2);
        assert_eq!(g[0].status, ExamStatus::Next);
        assert_eq!(g[2].title, "TBA");

        let g = group_rows(r.clone(), GroupBy::Kind);
        let titles: Vec<&str> = g.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["CIA", "End-sem", "Lab"]);
        assert_eq!(g[1].subtitle.as_deref(), Some("2 exams"));
        assert_eq!(g[2].subtitle.as_deref(), Some("1 exam"));

        let g = group_rows(r, GroupBy::None);
        assert_eq!(g.len(), 1);
        assert!(g[0].title.is_empty());
        assert_eq!(g[0].rows.len(), 4);
        assert!(group_rows(vec![], GroupBy::Date).is_empty());
    }

    #[test]
    fn countdowns() {
        assert_eq!(countdown_label(None), "TBA");
        assert_eq!(countdown_label(Some(0)), "Today");
        assert_eq!(countdown_label(Some(1)), "Tomorrow");
        assert_eq!(countdown_label(Some(5)), "in 5 days");
        assert_eq!(countdown_label(Some(-3)), "3 days ago");
        assert_eq!(countdown_short(Some(5)), "5d");
        assert_eq!(countdown_short(Some(-3)), "3d ago");
    }

    #[test]
    fn hint() {
        let today = d(2026, 12, 3);
        let exams = vec![
            exam("B", ExamKind::EndSem, Some(d(2026, 12, 8)), Some(840)),
            exam("A", ExamKind::EndSem, Some(d(2026, 12, 8)), Some(600)),
            exam("C", ExamKind::EndSem, Some(d(2026, 12, 12)), Some(600)),
        ];
        match exam_hint(&rows(&exams, today)) {
            ExamHint::Next { exam, days_left } => {
                assert_eq!(exam.key.course_code, "A");
                assert_eq!(days_left, 5);
            }
            other => panic!("unexpected {other:?}"),
        }
        match exam_hint(&rows(&exams, d(2026, 12, 8))) {
            ExamHint::Today(v) => assert_eq!(v.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(exam_hint(&rows(&exams, d(2027, 1, 1))), ExamHint::None);
        assert_eq!(exam_hint(&[]), ExamHint::None);
    }

    #[test]
    fn new_semester_schedule_is_not_a_change() {
        let old = [
            exam("MA101", ExamKind::EndSem, Some(d(2026, 11, 20)), Some(600)),
            exam("PH102", ExamKind::EndSem, Some(d(2026, 11, 24)), Some(600)),
        ];
        let new = [
            exam("MA201", ExamKind::Cia, Some(d(2027, 2, 9)), Some(600)),
            exam("CS204", ExamKind::Cia, Some(d(2027, 2, 10)), Some(600)),
        ];
        let today = d(2027, 1, 20);
        // Last semester's exams are over: dropping them is not news.
        assert!(diff(&old, &[], today).is_empty());
        let ch = diff(&old, &new, today);
        assert_eq!(
            change_toast(&ch, &new).as_deref(),
            Some("New exam schedule: 2 exams")
        );
        // An upcoming exam that disappears still is.
        let ch = diff(&new, &new[..1], today);
        assert_eq!(
            change_toast(&ch, &new[..1]).as_deref(),
            Some("CS204 removed from schedule")
        );
    }

    #[test]
    fn diff_and_toasts() {
        let a = exam("MA101", ExamKind::EndSem, Some(d(2026, 12, 8)), Some(600));
        let b = exam("PH102", ExamKind::EndSem, Some(d(2026, 12, 9)), Some(600));
        let mut a2 = a.clone();
        a2.date = Some(d(2026, 12, 10));
        let c = exam("CS204", ExamKind::EndSem, Some(d(2026, 12, 9)), Some(600));
        let before = d(2026, 12, 1);

        assert!(diff(&[a.clone(), b.clone()], &[b.clone(), a.clone()], before).is_empty());

        let ch = diff(&[a.clone()], &[a2.clone()], before);
        assert_eq!(
            change_toast(&ch, &[a2.clone()]).as_deref(),
            Some("MA101 moved to Thu 10 Dec")
        );

        let ch = diff(&[a.clone()], &[a.clone(), c.clone()], before);
        assert_eq!(
            change_toast(&ch, &[a.clone(), c.clone()]).as_deref(),
            Some("New exam: CS204 on Wed 09 Dec")
        );

        let ch = diff(&[a.clone(), b.clone()], &[a.clone()], before);
        assert_eq!(
            change_toast(&ch, &[a.clone()]).as_deref(),
            Some("PH102 removed from schedule")
        );

        let ch = diff(&[a.clone(), b.clone()], &[a2, c], before);
        assert_eq!(ch.len(), 3);
        assert_eq!(
            change_toast(&ch, &[]).as_deref(),
            Some("3 exam dates changed")
        );
        assert_eq!(change_toast(&[], &[]), None);

        let mut t = a.clone();
        t.time.start = Some(ClockTime(840));
        assert_eq!(
            diff(&[a], &[t], before),
            vec![ExamChange::TimeChanged(ExamKey {
                course_code: "MA101".into(),
                kind: ExamKind::EndSem
            })]
        );
    }

    fn view(code: &str, date: Option<chrono::NaiveDate>) -> sastrakit::ExamView {
        sastrakit::ExamView {
            course_code: code.into(),
            base_code: code.into(),
            course_title: Some(" Data Structures ".into()),
            exam_type: "End Semester".into(),
            exam_date: date,
            start_time: chrono::NaiveTime::from_hms_opt(10, 0, 0),
            end_time: chrono::NaiveTime::from_hms_opt(13, 0, 0),
            session_label: None,
            venue: Some("  ".into()),
            seat: None,
            status_note: Some(" ok ".into()),
        }
    }

    #[test]
    fn normalizes_rows() {
        let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 8);
        let exams = normalize(
            &[
                view(" CS301 ", date),
                view("CS301", date),
                view("  ", date),
                view("CS302", None),
            ],
            &[],
        );
        assert_eq!(exams.len(), 2);
        let e = &exams[0];
        assert_eq!(e.key.course_code, "CS301");
        assert_eq!(e.key.kind, ExamKind::EndSem);
        assert_eq!(e.course_name, "Data Structures");
        assert_eq!(e.date, Some(d(2026, 12, 8)));
        assert_eq!(e.weekday, Some(Weekday::Tue));
        assert_eq!(e.time.session, Session::Forenoon);
        assert_eq!(e.time.raw, "10:00\u{2013}13:00");
        assert_eq!(e.venue, None);
        assert_eq!(e.portal_status, "ok");
        assert_eq!(exams[1].date, None);
    }
}
