//! IO edge: gathers the evidence from sastrakit's local store, the saved
//! academic calendar and the remembered finished semester. No network.

use std::path::PathBuf;

use sastrakit::Sastrakit;

use super::logic::{finished_semester, next_term, Evidence, SemesterStatus};
use crate::features::academic_calendar::model::LocalDate;
use crate::features::attendance::semester_progress::service as calendar;
use crate::features::exam_schedule::model::ExamKind;
use crate::features::exam_schedule::service as exams;

/// Today on the device clock.
pub fn today() -> LocalDate {
    calendar::today()
}

/// The student's semester status from data already on the device. Saves a
/// newly finished semester so later checks keep it.
pub fn status(kit: &Sastrakit, today: LocalDate) -> SemesterStatus {
    let courses = kit.courses(None).unwrap_or_default();
    let latest = courses.iter().filter_map(|c| c.semester_no).max();
    let course_codes = latest.map(|s| {
        (
            s,
            courses
                .iter()
                .filter(|c| c.semester_no == Some(s))
                .map(|c| c.course_code.clone())
                .collect(),
        )
    });
    let end_sem_exams = exams::read_with_dates(kit, today)
        .into_iter()
        .filter(|e| matches!(e.key.kind, ExamKind::EndSem | ExamKind::Lab))
        .filter_map(|e| Some((e.key.course_code, e.date?)))
        .collect();
    let attendance_semester = kit
        .attendance_summary()
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r.semester_no)
        .max();
    let last_class = last_attendance_date(kit);
    let cal = calendar::cached(kit);
    let semesters = cal.as_ref().map_or(&[][..], |c| c.semesters.as_slice());
    let remembered = load(kit);

    let finished = finished_semester(&Evidence {
        today,
        courses: course_codes,
        end_sem_exams,
        attendance: attendance_semester.map(|s| (s, last_class)),
        calendar: semesters,
        remembered,
    });
    if finished > remembered {
        if let Some(s) = finished {
            save(kit, s);
        }
    }
    SemesterStatus {
        finished,
        next: finished.and_then(|_| next_term(semesters, today, last_class)),
    }
}

/// Codes of the courses registered in `semester`.
pub fn course_codes(kit: &Sastrakit, semester: u8) -> Vec<String> {
    kit.courses(Some(semester))
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.course_code)
        .collect()
}

/// Codes of the courses registered after `semester`, if any.
pub fn newer_course_codes(kit: &Sastrakit, semester: u8) -> Vec<String> {
    kit.courses(None)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.semester_no.is_some_and(|s| s > semester))
        .map(|c| c.course_code)
        .collect()
}

/// Last date with a posted attendance hour.
fn last_attendance_date(kit: &Sastrakit) -> Option<LocalDate> {
    use chrono::Datelike;
    let last = kit
        .attendance_logs()
        .ok()?
        .into_iter()
        .map(|r| r.log_date)
        .max()?;
    Some(LocalDate {
        year: last.year(),
        month: u8::try_from(last.month()).ok()?,
        day: u8::try_from(last.day()).ok()?,
    })
}

// ── remembered finished semester ─────────────────────────────────────────

fn path(kit: &Sastrakit) -> Option<PathBuf> {
    let student = kit.student_id()?;
    Some(crate::ui::theme::prefs::data_dir()?.join(format!("semester-finished-{}", student.0)))
}

fn load(kit: &Sastrakit) -> Option<u8> {
    std::fs::read_to_string(path(kit)?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn save(kit: &Sastrakit, semester: u8) {
    let Some(path) = path(kit) else {
        return;
    };
    let result = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, semester.to_string()));
    if let Err(e) = result {
        log::warn!("semester status: could not save the finished semester: {e}");
    }
}
