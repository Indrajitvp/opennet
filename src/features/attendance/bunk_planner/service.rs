//! IO for the bunk planner. The calendar comes from the academic calendar
//! (see `semester_progress::service`) and lab preferences from the
//! timetable's `UserEdits`; only planner-specific settings live here, as
//! small text files in the app data dir (same approach as the theme mode).

use sastrakit::Sastrakit;

use super::logic::{apply_lab_days, count_working_days, daily_hours_from_entries, with_lab_day};
use super::model::{CourseInputs, DailyHours, PlannerInputs, SemesterBounds, WorkingDayCorrection};
use crate::features::academic_calendar::logic::query;
use crate::features::academic_calendar::model::AcademicCalendar;
use crate::features::attendance::model::{LocalDate, PerWeekday, Weekday};
use crate::features::timetable::logic::labs_needing_choice;
use crate::features::timetable::service::TimetableService;

/// Planner inputs for the semester around `today`, from the saved calendar and
/// timetable. `None` without a semester or without a saved timetable.
pub fn inputs_from(
    cal: &AcademicCalendar,
    kit: &Sastrakit,
    today: LocalDate,
) -> Option<PlannerInputs> {
    let b = query::semester_bounds(cal, today)?;
    let bounds = SemesterBounds {
        start: b.start,
        end: b.end,
    };
    let entries = TimetableService::new(kit.clone()).cached()?.entries;
    let days = query::calendar_days(cal, bounds.start, bounds.end);
    Some(PlannerInputs {
        bounds,
        working: count_working_days(&days, bounds.start, bounds.end),
        working_done: count_working_days(&days, bounds.start, today.min(bounds.end)),
        timetable_hours: daily_hours_from_entries(&entries),
    })
}

/// Timetable entries (lab picks applied) and labs still needing a pick, for
/// the per-course plans. `None` without a saved timetable.
pub fn course_inputs(kit: &Sastrakit) -> Option<CourseInputs> {
    let service = TimetableService::new(kit.clone());
    let timetable = service.cached()?;
    let picks = service.load_edits().lab_days;
    let labs_needing_day = labs_needing_choice(&service.bell(), &timetable, &picks)
        .into_iter()
        .map(|c| (c.course.code, c.allowed_days))
        .collect();
    Some(CourseInputs {
        entries: apply_lab_days(&timetable.entries, &picks),
        labs_needing_day,
    })
}

/// Saves "I attend lab `course_code` on `day`" with the timetable's lab-day
/// picks, so the Timetable tab shows the same choice.
pub fn save_lab_day(kit: &Sastrakit, course_code: &str, day: Weekday) -> Result<(), String> {
    let service = TimetableService::new(kit.clone());
    let mut edits = service.load_edits();
    edits.lab_days = with_lab_day(&edits.lab_days, course_code, day);
    service.save_edits(&edits).map_err(|e| format!("{e:?}"))
}

const HOURS_FILE: &str = "bunk-daily-hours";
const CORRECTIONS_FILE: &str = "bunk-corrections";

fn read(file: &str) -> Option<String> {
    let dir = crate::ui::theme::prefs::data_dir()?;
    std::fs::read_to_string(dir.join(file)).ok()
}

fn write(file: &str, text: Option<&str>) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        log::warn!("bunk planner: no data dir; {file} not saved");
        return;
    };
    let path = dir.join(file);
    let result = match text {
        Some(text) => std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text)),
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    };
    if let Err(e) = result {
        log::warn!("bunk planner: could not save {file}: {e}");
    }
}

/// "a,b,c,d,e" (Mon..Fri).
fn encode<T: std::fmt::Display>(pw: &PerWeekday<T>) -> String {
    format!("{},{},{},{},{}", pw.mon, pw.tue, pw.wed, pw.thu, pw.fri)
}

fn decode<T: std::str::FromStr>(text: &str) -> Option<PerWeekday<T>> {
    let mut parts = text.trim().split(',').map(|p| p.trim().parse::<T>().ok());
    let mut next = || parts.next().flatten();
    let pw = PerWeekday {
        mon: next()?,
        tue: next()?,
        wed: next()?,
        thu: next()?,
        fri: next()?,
    };
    parts.next().is_none().then_some(pw)
}

fn semester_key(s: &SemesterBounds) -> String {
    let d = |x: LocalDate| format!("{:04}-{:02}-{:02}", x.year, x.month, x.day);
    d(s.start)
}

/// User-edited hours per weekday (None -> derive from the timetable).
pub fn load_daily_hours() -> Option<DailyHours> {
    decode(&read(HOURS_FILE)?)
}

/// Saves user-edited hours per weekday; `None` clears back to timetable-derived.
pub fn save_daily_hours(hours: Option<&DailyHours>) {
    write(HOURS_FILE, hours.map(encode).as_deref());
}

/// Corrections saved for this semester (keyed by its start date); other semesters' are ignored.
pub fn load_corrections(semester: &SemesterBounds) -> WorkingDayCorrection {
    read(CORRECTIONS_FILE)
        .and_then(|text| {
            let (key, values) = text.trim().split_once('|')?;
            (key == semester_key(semester)).then(|| decode(values))?
        })
        .unwrap_or_default()
}

/// Saves corrections for this semester; all-zero corrections remove the file.
pub fn save_corrections(semester: &SemesterBounds, c: &WorkingDayCorrection) {
    let text = (*c != WorkingDayCorrection::default())
        .then(|| format!("{}|{}", semester_key(semester), encode(c)));
    write(CORRECTIONS_FILE, text.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_weekday_round_trips_and_rejects_junk() {
        let pw = PerWeekday {
            mon: 1,
            tue: -2,
            wed: 0,
            thu: 3,
            fri: 4,
        };
        assert_eq!(decode::<i32>(&encode(&pw)), Some(pw));
        assert_eq!(decode::<u32>("1,2,3,4"), None);
        assert_eq!(decode::<u32>("1,2,3,4,5,6"), None);
        assert_eq!(decode::<u32>("1,2,x,4,5"), None);
        assert_eq!(decode::<u32>(" 8, 8,7 ,8,6\n").map(|p| p.wed), Some(7));
    }
}
