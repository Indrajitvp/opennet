//! Pure bunk-planner math. Inputs: calendar day orders (timetable model),
//! timetable entries already run through the timetable pipeline (lab
//! preferences + slot overrides applied), and `today`. No IO, no clock.

use super::model::DayOrder;
use super::model::{
    CalendarDay, CourseBunkPlan, CoursePlanGap, DailyHours, ExamKind, LabDayPreference,
    OverallBunkPlan, PlannerInputs, RawEntry, RotationGroup, SemesterBounds, WeeklyPeriods,
    WorkingDayCorrection, WorkingDays,
};
use crate::features::attendance::logic::normalize_course_code;
use crate::features::attendance::model::{
    AttendanceRecord, LocalDate, PerWeekday, Target, Weekday,
};
use crate::features::timetable::logic::{add_days, is_placeholder_subject, weekday_of};
use crate::features::timetable::model::NoClassReason;

/// Parses an exam label ("CIA I", "CIA - II", "Model Exam III", "End Semester") exactly,
/// matching whole roman numerals (no substring tricks).
pub fn exam_kind(label: &str) -> ExamKind {
    // Split into whole words: "CIA - II" -> ["CIA", "II"], "End-Semester" -> ["END", "SEMESTER"].
    let words: Vec<String> = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_uppercase)
        .collect();
    let has = |w: &str| words.iter().any(|x| x == w);
    if has("END") && words.iter().any(|x| x.starts_with("SEM")) {
        return ExamKind::EndSemester;
    }
    if !(has("CIA") || has("MODEL") || has("EXAM")) {
        return ExamKind::Other;
    }
    // The number must be its own word: "III" is CIA 3, never CIA 1 + "II".
    match words.last().map(String::as_str) {
        Some("I" | "1") => ExamKind::Cia1,
        Some("II" | "2") => ExamKind::Cia2,
        Some("III" | "3") => ExamKind::Cia3,
        _ => ExamKind::Other,
    }
}

/// Bounds of the semester containing `today`: the run of instructional days
/// around `today`, split from the neighbouring semester at the exam/vacation
/// gap after CIA III / end-sem. No hard-coded month cutoffs.
pub fn semester_bounds(calendar: &[CalendarDay], today: LocalDate) -> Option<SemesterBounds> {
    let mut days: Vec<&CalendarDay> = calendar.iter().collect();
    days.sort_by_key(|d| d.date);
    // Runs of instructional days. A new run starts after an end-semester exam
    // day, after CIA III once a break follows it, or after a long gap with
    // no teaching (a vacation the calendar doesn't list day by day).
    let mut runs: Vec<SemesterBounds> = Vec::new();
    let mut split_pending = false; // end-sem seen since the last teaching day
    let mut cia3_seen = false; // CIA III seen since the last teaching day
    for day in days {
        match &day.order {
            DayOrder::Follows(_) => {
                let new_run = match runs.last() {
                    None => true,
                    Some(run) => {
                        split_pending
                            || (cia3_seen && add_days(run.end, MIN_BREAK_AFTER_CIA3) < day.date)
                            || add_days(run.end, LONG_GAP_DAYS) < day.date
                    }
                };
                if new_run {
                    runs.push(SemesterBounds {
                        start: day.date,
                        end: day.date,
                    });
                } else if let Some(run) = runs.last_mut() {
                    run.end = day.date;
                }
                split_pending = false;
                cia3_seen = false;
            }
            DayOrder::NoClasses(NoClassReason::Exams(label)) => match exam_kind(label) {
                ExamKind::EndSemester => split_pending = true,
                ExamKind::Cia3 => cia3_seen = true,
                _ => {}
            },
            _ => {}
        }
    }
    // The run around today; between semesters, the next one to start
    // (same rule as the academic calendar's `semester_for`).
    runs.into_iter().find(|r| today <= r.end)
}

/// Days without teaching after CIA III that mark the end of a semester.
const MIN_BREAK_AFTER_CIA3: i32 = 7;
/// Days without any teaching that always split two semesters.
const LONG_GAP_DAYS: i32 = 28;

/// Instructional days per weekday in [from, to]; Saturdays credited to the
/// weekday they follow; holidays / exams / Unknown skipped.
pub fn count_working_days(calendar: &[CalendarDay], from: LocalDate, to: LocalDate) -> WorkingDays {
    let mut out = WorkingDays::default();
    for day in calendar.iter().filter(|d| from <= d.date && d.date <= to) {
        let DayOrder::Follows(follows) = day.order else {
            continue;
        };
        let bucket = if weekday_of(day.date) == Weekday::Sat {
            &mut out.saturdays_following
        } else {
            &mut out.weekdays
        };
        if let Some(n) = slot_mut(bucket, follows) {
            *n += 1;
        }
    }
    out
}

/// Mutable Mon..Fri slot; `None` for Sat/Sun (no timetable of their own).
pub(crate) fn slot_mut<T>(pw: &mut PerWeekday<T>, day: Weekday) -> Option<&mut T> {
    match day {
        Weekday::Mon => Some(&mut pw.mon),
        Weekday::Tue => Some(&mut pw.tue),
        Weekday::Wed => Some(&mut pw.wed),
        Weekday::Thu => Some(&mut pw.thu),
        Weekday::Fri => Some(&mut pw.fri),
        Weekday::Sat | Weekday::Sun => None,
    }
}

/// Mon..Fri slot by value; 0/default for Sat/Sun.
pub(crate) fn slot<T: Copy + Default>(pw: &PerWeekday<T>, day: Weekday) -> T {
    match day {
        Weekday::Mon => pw.mon,
        Weekday::Tue => pw.tue,
        Weekday::Wed => pw.wed,
        Weekday::Thu => pw.thu,
        Weekday::Fri => pw.fri,
        Weekday::Sat | Weekday::Sun => T::default(),
    }
}

/// The five teaching weekdays, in order.
pub const TEACHING_DAYS: [Weekday; 5] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
];

/// weekdays + saturdays_following + correction, clamped at 0 per weekday.
pub fn effective_days(days: &WorkingDays, correction: &WorkingDayCorrection) -> PerWeekday<u32> {
    let mut out = PerWeekday::<u32>::default();
    for d in TEACHING_DAYS {
        let base =
            i64::from(slot(&days.weekdays, d)) + i64::from(slot(&days.saturdays_following, d));
        let value = (base + i64::from(slot(correction, d))).clamp(0, i64::from(u32::MAX));
        if let Some(n) = slot_mut(&mut out, d) {
            *n = u32::try_from(value).unwrap_or(0);
        }
    }
    out
}

/// Working days still ahead after today, per weekday: the semester's
/// (corrected) count minus the days already done (as in [`plan_for`]).
pub fn days_left(inputs: &PlannerInputs, correction: &WorkingDayCorrection) -> PerWeekday<u32> {
    let total = effective_days(&inputs.working, correction);
    let done = effective_days(&inputs.working_done, &WorkingDayCorrection::default());
    let mut out = PerWeekday::<u32>::default();
    for d in TEACHING_DAYS {
        if let Some(n) = slot_mut(&mut out, d) {
            *n = slot(&total, d).saturating_sub(slot(&done, d));
        }
    }
    out
}

/// Distinct periods with a class per weekday (default daily hours).
pub fn daily_hours_from_entries(entries: &[RawEntry]) -> DailyHours {
    use std::collections::BTreeSet;
    // A set per weekday, so two batches sharing a period count it once.
    let mut periods: [BTreeSet<u8>; 5] = Default::default();
    for e in entries.iter().filter(|e| !e.subject_raw.trim().is_empty()) {
        let slot = match e.day {
            Weekday::Mon => 0,
            Weekday::Tue => 1,
            Weekday::Wed => 2,
            Weekday::Thu => 3,
            Weekday::Fri => 4,
            // Saturdays run a weekday's order (credited via the calendar).
            Weekday::Sat | Weekday::Sun => continue,
        };
        periods[slot].insert(e.period.0);
    }
    let n = |i: usize| periods[i].len() as u32;
    PerWeekday {
        mon: n(0),
        tue: n(1),
        wed: n(2),
        thu: n(3),
        fri: n(4),
    }
}

/// Σ_d days[d] * hours[d].
pub fn semester_hours(days: &PerWeekday<u32>, hours: &DailyHours) -> u32 {
    TEACHING_DAYS
        .into_iter()
        .map(|d| slot(days, d).saturating_mul(slot(hours, d)))
        .fold(0u32, u32::saturating_add)
}

/// Hours that may be missed over the semester: total - ceil(total * t / 100).
pub fn max_bunkable(total: u32, target: Target) -> u32 {
    let t = u64::from(target.0.min(100));
    let must_attend = (u64::from(total) * t).div_ceil(100);
    u32::try_from(u64::from(total) - must_attend).unwrap_or(0)
}

/// Overall plan. `hours_left` = semester_hours(remaining days after today).
/// projected_if_attend_all = (present + left) / (present + absent + left);
/// projected_if_use_all    = (present + left - min(remaining, left)) / (present + absent + left).
pub fn overall_plan(
    semester_hours: u32,
    present: u32,
    absent: u32,
    hours_left: u32,
    target: Target,
) -> OverallBunkPlan {
    let max = max_bunkable(semester_hours, target);
    let remaining = max.saturating_sub(absent);
    let denom = u64::from(present) + u64::from(absent) + u64::from(hours_left);
    #[allow(clippy::cast_precision_loss)]
    let pct = |attended: u64| (denom > 0).then(|| attended as f32 * 100.0 / denom as f32);
    let attend_all = u64::from(present) + u64::from(hours_left);
    OverallBunkPlan {
        semester_hours,
        max_bunkable: max,
        used: absent,
        remaining,
        over_by: absent.saturating_sub(max),
        projected_if_attend_all: pct(attend_all),
        projected_if_use_all: pct(attend_all - u64::from(remaining.min(hours_left))),
    }
}

/// Overall plan for the current inputs, hours and corrections. Corrections are
/// treated as changes still ahead (unplanned holidays / extra days), so they
/// move both the semester total and the hours left. `None` when the semester
/// has no teaching hours (no timetable, or every day corrected away).
pub fn plan_for(
    inputs: &PlannerInputs,
    hours: &DailyHours,
    correction: &WorkingDayCorrection,
    present: u32,
    absent: u32,
    target: Target,
) -> Option<OverallBunkPlan> {
    let total = semester_hours(&effective_days(&inputs.working, correction), hours);
    if total == 0 {
        return None;
    }
    let done = semester_hours(
        &effective_days(&inputs.working_done, &WorkingDayCorrection::default()),
        hours,
    );
    Some(overall_plan(
        total,
        present,
        absent,
        total.saturating_sub(done),
        target,
    ))
}

/// Union-find over (day, period) slots that hold more than one course.
pub fn detect_rotation_groups(entries: &[RawEntry]) -> Vec<RotationGroup> {
    let slots = slot_codes(entries);
    let shared: Vec<&(Weekday, u8, Vec<String>)> = slots
        .iter()
        .filter(|(_, _, codes)| codes.len() > 1)
        .collect();
    // Every course seen in a shared slot gets an index; `parent` is the forest.
    let mut names: Vec<String> = shared
        .iter()
        .flat_map(|(_, _, codes)| codes.iter().cloned())
        .collect();
    names.sort();
    names.dedup();
    let index = |code: &str| names.binary_search_by(|n| n.as_str().cmp(code)).ok();
    let mut parent: Vec<usize> = (0..names.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]]; // path halving
            i = parent[i];
        }
        i
    }
    // Courses sharing a slot end up under one root.
    for (_, _, codes) in &shared {
        let mut ids = codes.iter().filter_map(|c| index(c));
        if let Some(first) = ids.next() {
            for other in ids {
                let (a, b) = (root(&mut parent, first), root(&mut parent, other));
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    // One group per root: its courses (sorted, as `names` is), and its shared slots per weekday.
    let mut groups: Vec<(usize, RotationGroup)> = Vec::new();
    for i in 0..names.len() {
        let r = root(&mut parent, i);
        match groups.iter_mut().find(|(gr, _)| *gr == r) {
            Some((_, g)) => g.courses.push(names[i].clone()),
            None => groups.push((
                r,
                RotationGroup {
                    courses: vec![names[i].clone()],
                    slots_per_day: PerWeekday::default(),
                },
            )),
        }
    }
    for (day, _, codes) in &shared {
        let Some(r) = index(&codes[0]).map(|i| root(&mut parent, i)) else {
            continue;
        };
        if let Some((_, g)) = groups.iter_mut().find(|(gr, _)| *gr == r) {
            if let Some(n) = slot_mut(&mut g.slots_per_day, *day) {
                *n += 1;
            }
        }
    }
    groups.into_iter().map(|(_, g)| g).collect()
}

/// Distinct normalised course codes per (weekday, period), Mon..Fri only,
/// placeholders skipped; sorted by day, period, then code.
fn slot_codes(entries: &[RawEntry]) -> Vec<(Weekday, u8, Vec<String>)> {
    let mut out: Vec<(Weekday, u8, Vec<String>)> = Vec::new();
    for e in entries {
        if !TEACHING_DAYS.contains(&e.day) || is_placeholder_subject(&e.subject_raw) {
            continue;
        }
        let code = normalize_course_code(&e.subject_raw);
        if code.is_empty() {
            continue;
        }
        match out
            .iter_mut()
            .find(|(d, p, _)| *d == e.day && *p == e.period.0)
        {
            Some((_, _, codes)) => {
                if !codes.contains(&code) {
                    codes.push(code);
                }
            }
            None => out.push((e.day, e.period.0, vec![code])),
        }
    }
    for (_, _, codes) in &mut out {
        codes.sort();
    }
    out.sort_by_key(|(d, p, _)| (*d, *p));
    out
}

/// Weekly periods per course, excluding rotation slots. A slot is a rotation
/// slot when more than one course is listed in it (the same test
/// `detect_rotation_groups` uses), so `_rotation` isn't needed to find them.
pub fn weekly_periods(entries: &[RawEntry], _rotation: &[RotationGroup]) -> Vec<WeeklyPeriods> {
    let mut out: Vec<WeeklyPeriods> = Vec::new();
    for (day, _, codes) in slot_codes(entries) {
        let [code] = codes.as_slice() else {
            continue; // shared slot: counted through the rotation share
        };
        let i = match out.iter().position(|w| &w.course_code == code) {
            Some(i) => i,
            None => {
                out.push(WeeklyPeriods {
                    course_code: code.clone(),
                    per_day: PerWeekday::default(),
                });
                out.len() - 1
            }
        };
        if let Some(n) = slot_mut(&mut out[i].per_day, day) {
            *n += 1;
        }
    }
    out.sort_by(|a, b| a.course_code.cmp(&b.course_code));
    out
}

/// Rotation share for `course`: Σ_groups containing it of
/// (Σ_d group.slots_per_day[d] * days[d]) / group.courses.len(), rounded down once.
pub fn rotation_share(course: &str, rotation: &[RotationGroup], days: &PerWeekday<u32>) -> u32 {
    fn gcd(a: u64, b: u64) -> u64 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    let code = normalize_course_code(course);
    // Exact sum of fractions num/den, kept over a common denominator.
    let (mut num, mut den) = (0u64, 1u64);
    for g in rotation.iter().filter(|g| g.courses.contains(&code)) {
        let n = g.courses.len() as u64;
        let slots: u64 = TEACHING_DAYS
            .into_iter()
            .map(|d| u64::from(slot(&g.slots_per_day, d)) * u64::from(slot(days, d)))
            .sum();
        // num/den + slots/n
        let l = den / gcd(den, n) * n;
        num = num * (l / den) + slots * (l / n);
        den = l;
        let g = gcd(num, den).max(1);
        (num, den) = (num / g, den / g);
    }
    u32::try_from(num / den).unwrap_or(u32::MAX)
}

/// Σ_d weekly[d] * days[d] + rotation share (budget is applied to this total, not per part).
pub fn course_semester_periods(
    weekly: &PerWeekday<u32>,
    rotation_share: u32,
    days: &PerWeekday<u32>,
) -> u32 {
    semester_hours(days, weekly).saturating_add(rotation_share)
}

/// Per-course plans for every portal course, matched by normalised code.
/// Missing data yields `gap` instead of a fallback to hours conducted so far.
/// `labs_needing_day` comes from timetable::logic::labs_needing_choice.
pub fn course_plans(
    courses: &[AttendanceRecord],
    entries: &[RawEntry],
    labs_needing_day: &[(String, Vec<Weekday>)],
    days: &PerWeekday<u32>,
    target: Target,
) -> Vec<CourseBunkPlan> {
    let rotation = detect_rotation_groups(entries);
    let weekly = weekly_periods(entries, &rotation);
    let no_calendar = *days == PerWeekday::default();
    courses
        .iter()
        .map(|c| {
            let code = normalize_course_code(&c.course_code);
            let used = c.absent_hours;
            let in_rotation = rotation.iter().any(|g| g.courses.contains(&code));
            let own = weekly.iter().find(|w| w.course_code == code);
            let needs_day = labs_needing_day
                .iter()
                .find(|(lab, _)| normalize_course_code(lab) == code);
            let gap = if no_calendar {
                Some(CoursePlanGap::NoCalendar)
            } else if let (Some((_, options)), false) = (needs_day, in_rotation) {
                // A lab listed alone on several days: which one counts is the
                // student's pick. Split labs are covered by the rotation share.
                Some(CoursePlanGap::NeedsLabDay {
                    options: options.clone(),
                })
            } else if own.is_none() && !in_rotation {
                Some(CoursePlanGap::NotInTimetable)
            } else {
                None
            };
            if gap.is_some() {
                return CourseBunkPlan {
                    course_code: c.course_code.clone(),
                    semester_periods: 0,
                    max_bunkable: 0,
                    used,
                    remaining: 0,
                    over_by: 0,
                    gap,
                };
            }
            let own = own.map(|w| w.per_day).unwrap_or_default();
            let periods =
                course_semester_periods(&own, rotation_share(&code, &rotation, days), days);
            let max = max_bunkable(periods, target);
            CourseBunkPlan {
                course_code: c.course_code.clone(),
                semester_periods: periods,
                max_bunkable: max,
                used,
                remaining: max.saturating_sub(used),
                over_by: used.saturating_sub(max),
                gap: None,
            }
        })
        .collect()
}

/// The saved lab-day picks after choosing `day` for the lab `course_code`:
/// any earlier pick for that lab is replaced, other labs' picks are kept.
pub fn with_lab_day(
    prefs: &[LabDayPreference],
    course_code: &str,
    day: Weekday,
) -> Vec<LabDayPreference> {
    let code = normalize_course_code(course_code);
    let mut out: Vec<LabDayPreference> = prefs
        .iter()
        .filter(|p| normalize_course_code(&p.course_code) != code)
        .cloned()
        .collect();
    out.push(LabDayPreference {
        course_code: course_code.to_string(),
        day,
    });
    out
}

/// Keeps a picked lab only on its picked day: drops its entries on other
/// days where it sits alone in the slot (shared slots are rotation slots and
/// stay as they are). Stale picks are ignored.
pub fn apply_lab_days(entries: &[RawEntry], prefs: &[LabDayPreference]) -> Vec<RawEntry> {
    let slots = slot_codes(entries);
    let shared = |day: Weekday, period: u8| {
        slots
            .iter()
            .any(|(d, p, codes)| *d == day && *p == period && codes.len() > 1)
    };
    let live: Vec<(String, Weekday)> = prefs
        .iter()
        .filter(|p| !is_stale_lab_preference(p, entries))
        .map(|p| (normalize_course_code(&p.course_code), p.day))
        .collect();
    entries
        .iter()
        .filter(|e| {
            let code = normalize_course_code(&e.subject_raw);
            !live
                .iter()
                .any(|(lab, day)| *lab == code && *day != e.day && !shared(e.day, e.period.0))
        })
        .cloned()
        .collect()
}

/// True when a saved preference points at a day the lab never runs (stale after a timetable change).
pub fn is_stale_lab_preference(pref: &LabDayPreference, entries: &[RawEntry]) -> bool {
    let code = normalize_course_code(&pref.course_code);
    !entries.iter().any(|e| {
        e.day == pref.day
            && !is_placeholder_subject(&e.subject_raw)
            && normalize_course_code(&e.subject_raw) == code
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exam_kind_reads_the_published_cia_labels() {
        // Exact labels from the 2026-27 calendar.
        assert_eq!(exam_kind("CIA I"), ExamKind::Cia1);
        assert_eq!(exam_kind("CIA II"), ExamKind::Cia2);
        assert_eq!(exam_kind("CIA III"), ExamKind::Cia3);
    }

    #[test]
    fn exam_kind_accepts_other_spellings() {
        assert_eq!(exam_kind("CIA - II"), ExamKind::Cia2);
        assert_eq!(exam_kind("cia-3"), ExamKind::Cia3);
        assert_eq!(exam_kind("Model Exam III"), ExamKind::Cia3);
        assert_eq!(exam_kind("End Semester"), ExamKind::EndSemester);
        assert_eq!(exam_kind("End-Sem Exams"), ExamKind::EndSemester);
    }

    fn entry(day: Weekday, period: u8, subject: &str) -> RawEntry {
        RawEntry {
            day,
            period: crate::features::attendance::model::PeriodNo(period),
            subject_raw: subject.into(),
            room: None,
            faculty: None,
        }
    }

    #[test]
    fn daily_hours_counts_distinct_class_periods() {
        let entries = [
            entry(Weekday::Mon, 1, "CSE301"),
            entry(Weekday::Mon, 2, "CSE302"),
            // Two batches in the same period: still one hour.
            entry(Weekday::Mon, 2, "CSE303"),
            entry(Weekday::Tue, 5, "MAT201"),
            // Blank cells and Saturday rows don't count.
            entry(Weekday::Wed, 3, "  "),
            entry(Weekday::Sat, 1, "CSE301"),
        ];
        let h = daily_hours_from_entries(&entries);
        assert_eq!(
            h,
            PerWeekday {
                mon: 2,
                tue: 1,
                wed: 0,
                thu: 0,
                fri: 0
            }
        );
        assert_eq!(daily_hours_from_entries(&[]), PerWeekday::default());
    }

    fn day(y: i32, m: u8, d: u8, order: DayOrder) -> CalendarDay {
        CalendarDay {
            date: LocalDate {
                year: y,
                month: m,
                day: d,
            },
            order,
        }
    }

    fn date(y: i32, m: u8, d: u8) -> LocalDate {
        LocalDate {
            year: y,
            month: m,
            day: d,
        }
    }

    #[test]
    fn working_days_credit_saturdays_to_the_day_they_follow() {
        use crate::features::timetable::model::NoClassReason;
        // 2026-12-07 is a Monday; 2026-12-12 a Saturday.
        let cal = [
            day(2026, 12, 7, DayOrder::Follows(Weekday::Mon)),
            day(2026, 12, 8, DayOrder::Follows(Weekday::Tue)),
            day(
                2026,
                12,
                9,
                DayOrder::NoClasses(NoClassReason::Holiday(String::new())),
            ),
            day(2026, 12, 10, DayOrder::Unknown),
            day(2026, 12, 12, DayOrder::Follows(Weekday::Wed)),
            // Outside the range.
            day(2026, 12, 14, DayOrder::Follows(Weekday::Mon)),
        ];
        let w = count_working_days(&cal, date(2026, 12, 7), date(2026, 12, 13));
        assert_eq!((w.weekdays.mon, w.weekdays.tue, w.weekdays.wed), (1, 1, 0));
        assert_eq!(w.saturdays_following.wed, 1);
        let fix = PerWeekday {
            mon: -3,
            tue: 0,
            wed: 2,
            thu: 0,
            fri: 0,
        };
        let e = effective_days(&w, &fix);
        // Clamped at 0, Saturday added to Wednesday, correction applied.
        assert_eq!((e.mon, e.tue, e.wed), (0, 1, 3));
    }

    #[test]
    fn semester_hours_and_budget() {
        let days = PerWeekday {
            mon: 10,
            tue: 10,
            wed: 10,
            thu: 10,
            fri: 9,
        };
        let hours = PerWeekday {
            mon: 2,
            tue: 2,
            wed: 2,
            thu: 2,
            fri: 1,
        };
        assert_eq!(semester_hours(&days, &hours), 89);
        // H not divisible by 4: 87 - ceil(65.25) = 21.
        assert_eq!(max_bunkable(87, Target(75)), 21);
        assert_eq!(max_bunkable(100, Target(75)), 25);
        assert_eq!(max_bunkable(100, Target(100)), 0);
        assert_eq!(max_bunkable(100, Target(0)), 100);
        assert_eq!(max_bunkable(0, Target(75)), 0);
    }

    #[test]
    fn overall_plan_tracks_remaining_and_projections() {
        let p = overall_plan(400, 150, 30, 200, Target(75));
        assert_eq!((p.max_bunkable, p.remaining, p.over_by), (100, 70, 0));
        let all = p.projected_if_attend_all.unwrap_or_default();
        assert!((all - 350.0 * 100.0 / 380.0).abs() < 1e-3);
        let use_all = p.projected_if_use_all.unwrap_or_default();
        assert!((use_all - 280.0 * 100.0 / 380.0).abs() < 1e-3);

        let over = overall_plan(100, 50, 40, 10, Target(75));
        assert_eq!((over.remaining, over.over_by), (0, 15));
        assert!(overall_plan(0, 0, 0, 0, Target(75))
            .projected_if_attend_all
            .is_none());
    }

    #[test]
    fn semester_bounds_split_at_end_sem_and_long_breaks() {
        let exam = |label: &str| DayOrder::NoClasses(NoClassReason::Exams(label.into()));
        let teach = DayOrder::Follows(Weekday::Mon);
        // Teaching every Monday from `from` up to `to`.
        let weekly = |from: LocalDate, to: LocalDate| {
            let mut out = Vec::new();
            let mut d = from;
            while d <= to {
                out.push(CalendarDay {
                    date: d,
                    order: teach.clone(),
                });
                d = add_days(d, 7);
            }
            out
        };
        let mut cal = Vec::new();
        // Odd semester: Jul 6 .. Nov 23, CIA III mid-way, then end-sem exams.
        cal.extend(weekly(date(2026, 7, 6), date(2026, 10, 26)));
        cal.push(day(2026, 10, 30, exam("CIA III")));
        cal.extend(weekly(date(2026, 11, 2), date(2026, 11, 23)));
        cal.push(day(2026, 11, 25, exam("End Semester")));
        // Even semester right after the exams.
        cal.extend(weekly(date(2026, 12, 7), date(2027, 4, 5)));
        // CIA III, then a short break: still the even semester's end.
        cal.push(day(2027, 4, 9, exam("CIA III")));
        // A summer term after a break with no rows at all.
        cal.extend(weekly(date(2027, 4, 26), date(2027, 5, 17)));
        cal.extend(weekly(date(2027, 7, 5), date(2027, 7, 26)));
        let b = |y, m, d, y2, m2, d2| SemesterBounds {
            start: date(y, m, d),
            end: date(y2, m2, d2),
        };
        // CIA III doesn't split when teaching resumes within a week.
        assert_eq!(
            semester_bounds(&cal, date(2026, 11, 1)),
            Some(b(2026, 7, 6, 2026, 11, 23))
        );
        assert_eq!(
            semester_bounds(&cal, date(2026, 12, 12)),
            Some(b(2026, 12, 7, 2027, 4, 5))
        );
        // Between semesters: the next one to start.
        assert_eq!(
            semester_bounds(&cal, date(2026, 11, 30)),
            Some(b(2026, 12, 7, 2027, 4, 5))
        );
        // CIA III followed by a 3-week break splits off the next term.
        assert_eq!(
            semester_bounds(&cal, date(2027, 4, 20)),
            Some(b(2027, 4, 26, 2027, 5, 17))
        );
        // A 7-week gap with no rows splits too.
        assert_eq!(
            semester_bounds(&cal, date(2027, 6, 1)),
            Some(b(2027, 7, 5, 2027, 7, 26))
        );
        assert_eq!(semester_bounds(&cal, date(2027, 8, 1)), None);
        assert_eq!(semester_bounds(&[], date(2026, 12, 12)), None);
    }

    #[test]
    fn rotation_groups_join_courses_that_share_slots() {
        let entries = [
            // Split labs: PHY/CHE share Tue P5-6 and Thu P5-6.
            entry(Weekday::Tue, 5, "PHY101"),
            entry(Weekday::Tue, 5, "CHE101"),
            entry(Weekday::Tue, 6, "PHY101"),
            entry(Weekday::Tue, 6, "CHE101-B"),
            entry(Weekday::Thu, 5, "CHE101"),
            entry(Weekday::Thu, 5, "PHY101"),
            // Electives: A/B share Mon P1, B/C share Wed P2 -> one group A,B,C.
            entry(Weekday::Mon, 1, "ELA"),
            entry(Weekday::Mon, 1, "ELB"),
            entry(Weekday::Wed, 2, "ELB"),
            entry(Weekday::Wed, 2, "ELC"),
            // A course alone in its slot (even listed twice) is no rotation.
            entry(Weekday::Fri, 3, "MAT201"),
            entry(Weekday::Fri, 3, "MAT201"),
            entry(Weekday::Fri, 4, "MAT201"),
            entry(Weekday::Fri, 4, "Free"),
            // Saturday rows are ignored.
            entry(Weekday::Sat, 1, "MAT201"),
            entry(Weekday::Sat, 1, "PHY101"),
        ];
        let groups = detect_rotation_groups(&entries);
        assert_eq!(groups.len(), 2);
        let labs = groups
            .iter()
            .find(|g| g.courses.contains(&"PHY101".to_string()));
        assert_eq!(
            labs,
            Some(&RotationGroup {
                courses: vec!["CHE101".into(), "PHY101".into()],
                slots_per_day: PerWeekday {
                    mon: 0,
                    tue: 2,
                    wed: 0,
                    thu: 1,
                    fri: 0
                },
            })
        );
        let electives = groups
            .iter()
            .find(|g| g.courses.contains(&"ELA".to_string()));
        assert_eq!(
            electives.map(|g| (g.courses.clone(), g.slots_per_day.mon, g.slots_per_day.wed)),
            Some((vec!["ELA".into(), "ELB".into(), "ELC".into()], 1, 1))
        );
        assert!(detect_rotation_groups(&[]).is_empty());
    }

    #[test]
    fn weekly_periods_count_own_slots_only() {
        let entries = [
            entry(Weekday::Mon, 1, "MAT201"),
            entry(Weekday::Mon, 2, "MAT201"),
            entry(Weekday::Wed, 4, "mat 201-A"),
            // Listed twice in one slot: one period.
            entry(Weekday::Fri, 1, "CSE301"),
            entry(Weekday::Fri, 1, "CSE301"),
            // Shared with CHE101: a rotation slot, not PHY101's own.
            entry(Weekday::Tue, 5, "PHY101"),
            entry(Weekday::Tue, 5, "CHE101"),
            entry(Weekday::Thu, 2, "nil"),
        ];
        let groups = detect_rotation_groups(&entries);
        let w = weekly_periods(&entries, &groups);
        let codes: Vec<&str> = w.iter().map(|x| x.course_code.as_str()).collect();
        assert_eq!(codes, ["CSE301", "MAT201"]);
        assert_eq!(
            w[1].per_day,
            PerWeekday {
                mon: 2,
                tue: 0,
                wed: 1,
                thu: 0,
                fri: 0
            }
        );
        assert_eq!(w[0].per_day.fri, 1);
    }

    #[test]
    fn rotation_share_splits_shared_slots_and_rounds_down_once() {
        let days = PerWeekday {
            mon: 13,
            tue: 13,
            wed: 12,
            thu: 12,
            fri: 11,
        };
        let group = |courses: &[&str], tue: u32, thu: u32| RotationGroup {
            courses: courses.iter().map(|c| (*c).to_string()).collect(),
            slots_per_day: PerWeekday {
                mon: 0,
                tue,
                wed: 0,
                thu,
                fri: 0,
            },
        };
        // 2*13 + 2*12 = 50 shared periods between two labs: 25 each.
        let labs = [group(&["CHE101", "PHY101"], 2, 2)];
        assert_eq!(rotation_share("PHY101", &labs, &days), 25);
        assert_eq!(rotation_share("phy101-a", &labs, &days), 25);
        assert_eq!(rotation_share("MAT201", &labs, &days), 0);
        // 13/3 + 12/3 = 8.33 -> 8.
        let thirds = [group(&["A", "B", "C"], 1, 0), group(&["A", "D", "E"], 0, 1)];
        assert_eq!(rotation_share("A", &thirds, &days), 8);
        // 13/2 + 13/2 = 13; rounding each half down first would give 12.
        let halves = [group(&["A", "B"], 1, 0), group(&["A", "C"], 1, 0)];
        assert_eq!(rotation_share("A", &halves, &days), 13);
    }

    #[test]
    fn course_semester_periods_adds_own_slots_and_share() {
        let days = PerWeekday {
            mon: 13,
            tue: 13,
            wed: 12,
            thu: 12,
            fri: 11,
        };
        let weekly = PerWeekday {
            mon: 1,
            tue: 0,
            wed: 2,
            thu: 0,
            fri: 1,
        };
        // 13 + 24 + 11 own periods + 25 from the rotation.
        assert_eq!(course_semester_periods(&weekly, 25, &days), 73);
        assert_eq!(course_semester_periods(&PerWeekday::default(), 0, &days), 0);
    }

    #[test]
    fn lab_preference_is_stale_when_the_lab_no_longer_runs_that_day() {
        let entries = [
            entry(Weekday::Tue, 5, "CSE310-A"),
            entry(Weekday::Thu, 5, "CSE310"),
        ];
        let pref = |day| LabDayPreference {
            course_code: "CSE310".into(),
            day,
        };
        assert!(!is_stale_lab_preference(&pref(Weekday::Tue), &entries));
        assert!(!is_stale_lab_preference(&pref(Weekday::Thu), &entries));
        assert!(is_stale_lab_preference(&pref(Weekday::Mon), &entries));
        assert!(is_stale_lab_preference(&pref(Weekday::Tue), &[]));
    }

    fn record(code: &str, absent: u32) -> AttendanceRecord {
        AttendanceRecord {
            course_code: code.into(),
            base_code: code.into(),
            course_title: None,
            semester_no: None,
            total_hours: 0,
            present_hours: 0,
            absent_hours: absent,
            portal_percentage: None,
        }
    }

    #[test]
    fn course_plans_cover_own_slots_rotation_and_gaps() {
        let days = PerWeekday {
            mon: 13,
            tue: 13,
            wed: 12,
            thu: 12,
            fri: 11,
        };
        let entries = [
            // MAT201: Mon P1 + Wed P1 + Wed P2 -> 13 + 24 = 37 periods.
            entry(Weekday::Mon, 1, "MAT201"),
            entry(Weekday::Wed, 1, "MAT201"),
            entry(Weekday::Wed, 2, "MAT201"),
            // Split labs on Tue P5-6: 26 shared periods, 13 each.
            entry(Weekday::Tue, 5, "PHY101"),
            entry(Weekday::Tue, 5, "CHE101"),
            entry(Weekday::Tue, 6, "PHY101"),
            entry(Weekday::Tue, 6, "CHE101"),
            // CSE310 lab alone on Thu and Fri, no pick yet.
            entry(Weekday::Thu, 5, "CSE310"),
            entry(Weekday::Fri, 5, "CSE310"),
        ];
        let labs = [("CSE310".to_string(), vec![Weekday::Thu, Weekday::Fri])];
        let courses = [
            record("MAT201-A", 12),
            record("PHY101", 1),
            record("CSE310", 0),
            record("HUM100", 2),
        ];
        let plans = course_plans(&courses, &entries, &labs, &days, Target(75));
        // 37 - ceil(27.75) = 9 may be missed; 12 used -> 3 over.
        let mat = &plans[0];
        assert_eq!(mat.course_code, "MAT201-A");
        assert_eq!(
            (
                mat.semester_periods,
                mat.max_bunkable,
                mat.remaining,
                mat.over_by
            ),
            (37, 9, 0, 3)
        );
        // 13 - ceil(9.75) = 3 may be missed; 1 used.
        let phy = &plans[1];
        assert_eq!(
            (
                phy.semester_periods,
                phy.max_bunkable,
                phy.remaining,
                phy.gap.clone()
            ),
            (13, 3, 2, None)
        );
        assert_eq!(
            plans[2].gap,
            Some(CoursePlanGap::NeedsLabDay {
                options: vec![Weekday::Thu, Weekday::Fri]
            })
        );
        assert_eq!(plans[3].gap, Some(CoursePlanGap::NotInTimetable));
        assert_eq!(plans[3].used, 2);

        // With a pick, the lab counts on its day only: 12 Thursdays.
        let picked = apply_lab_days(
            &entries,
            &[LabDayPreference {
                course_code: "CSE310".into(),
                day: Weekday::Thu,
            }],
        );
        let plans = course_plans(&courses, &picked, &[], &days, Target(75));
        assert_eq!(
            (plans[2].semester_periods, plans[2].gap.clone()),
            (12, None)
        );

        // No calendar: every course says so instead of guessing.
        let none = course_plans(
            &courses,
            &entries,
            &labs,
            &PerWeekday::default(),
            Target(75),
        );
        assert!(none
            .iter()
            .all(|p| p.gap == Some(CoursePlanGap::NoCalendar)));
    }

    #[test]
    fn apply_lab_days_keeps_shared_slots_and_ignores_stale_picks() {
        let entries = [
            entry(Weekday::Tue, 5, "PHY101"),
            entry(Weekday::Tue, 5, "CHE101"),
            entry(Weekday::Thu, 5, "PHY101"),
        ];
        let pick = |day| LabDayPreference {
            course_code: "PHY101".into(),
            day,
        };
        // Picked Thursday: the shared Tuesday slot stays (rotation).
        assert_eq!(apply_lab_days(&entries, &[pick(Weekday::Thu)]).len(), 3);
        // Picked Tuesday: the lone Thursday entry goes.
        assert_eq!(apply_lab_days(&entries, &[pick(Weekday::Tue)]).len(), 2);
        // A pick for a day the lab never runs changes nothing.
        assert_eq!(apply_lab_days(&entries, &[pick(Weekday::Mon)]).len(), 3);
    }

    #[test]
    fn with_lab_day_replaces_only_that_labs_pick() {
        let pick = |code: &str, day| LabDayPreference {
            course_code: code.into(),
            day,
        };
        let saved = [pick("CSE310", Weekday::Thu), pick("PHY101", Weekday::Tue)];
        assert_eq!(
            with_lab_day(&saved, "CSE310", Weekday::Fri),
            vec![pick("PHY101", Weekday::Tue), pick("CSE310", Weekday::Fri)]
        );
        assert_eq!(
            with_lab_day(&[], "CSE310", Weekday::Thu),
            vec![pick("CSE310", Weekday::Thu)]
        );
    }

    #[test]
    fn exam_kind_never_guesses() {
        assert_eq!(exam_kind("CIA"), ExamKind::Other);
        assert_eq!(exam_kind("CIA IV"), ExamKind::Other);
        assert_eq!(exam_kind("Kuruksastra"), ExamKind::Other);
        assert_eq!(exam_kind("CIAIII"), ExamKind::Other);
        assert_eq!(exam_kind(""), ExamKind::Other);
    }
}
