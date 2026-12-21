//! Attendance tab root.

use dioxus::prelude::*;

use super::absence_reason_sheet::AbsenceReasonSheet;
use super::absent_dates_sheet::{hour_line, AbsentDatesSheet};
use super::banners::AttendanceBanners;
use super::bunk_card::BunkCard;
use super::course_budgets::CourseBudgets;
use super::course_detail::CourseDetailSheet;
use super::course_list::CourseList;
use super::daily_hours_sheet::DailyHoursSheet;
use super::day_card::day_label;
use super::day_list::DayList;
use super::lab_day_picker::LabDayPicker;
use super::recalibrate_sheet::RecalibrateSheet;
use super::summary_card::SummaryCard;
use super::view_mode_toggle::ViewModeToggle;
use crate::features::attendance::bunk_planner::logic as bunk_logic;
use crate::features::attendance::bunk_planner::model::{
    CourseInputs, CoursePlanGap, DailyHours, PlannerInputs, WorkingDayCorrection,
};
use crate::features::attendance::bunk_planner::service as bunk_service;
use crate::features::attendance::logic;
use crate::features::attendance::model::{
    AttendanceRecord, DayRecord, EditMode, HourCell, HourOverride, LocalDate, Target, ViewMode,
};
use crate::features::attendance::overrides::logic as marks;
use crate::features::attendance::overrides::model::{
    AbsenceReason, HourKey, OverrideStore, ToggleOutcome,
};
use crate::features::attendance::overrides::service as marks_service;
use crate::features::attendance::semester_progress::model::SemesterProgress;
use crate::features::attendance::semester_progress::service as semester_service;
use crate::features::attendance::service::{self, AttendanceError};
use crate::features::auth::use_auth;
use crate::features::semester_status::{self as semester_status, Subject};
use crate::ui::layout::{use_toast, Screen, TopBar};
use crate::ui::primitives::{Button, ButtonVariant, Card, EmptyState, IconName, Skeleton, Stack};
use crate::ui::theme::{Space, Tone};

/// "03 Dec, 14:05" in local time.
fn when(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0).map_or_else(
        || "an earlier sync".to_string(),
        |t| {
            t.with_timezone(&chrono::Local)
                .format("%d %b, %H:%M")
                .to_string()
        },
    )
}

/// The changeover notice when `rows` belong to a finished semester: by their
/// semester number, or (untagged rows) by their course codes.
fn finished_note(kit: &sastrakit::Sastrakit, rows: &[AttendanceRecord]) -> Option<String> {
    use semester_status::logic::{notice, timetable_is_old};
    use semester_status::service::{course_codes, newer_course_codes, status, today};
    if rows.is_empty() {
        return None;
    }
    let today = today();
    let st = status(kit, today);
    let finished = st.finished?;
    let tagged = rows.iter().filter_map(|r| r.semester_no).max();
    let old = match tagged {
        Some(_) => st.is_finished(tagged),
        None => {
            let codes: Vec<String> = rows.iter().map(|r| r.course_code.clone()).collect();
            timetable_is_old(
                &codes,
                &course_codes(kit, finished),
                &newer_course_codes(kit, finished),
            )
        }
    };
    old.then(|| notice(Subject::Attendance, finished, st.next, today))
}

/// Layout: stale Banner -> SummaryCard -> "Bunk planner" toggle (BunkCard
/// hidden until revealed) -> ViewModeToggle ->
/// CourseList | Hour-wise EmptyState.
/// States: Loading (Skeleton), Ready, stale (content + warning Banner),
/// Failed with no cache (EmptyState + Retry), no rows (EmptyState).
#[component]
pub fn AttendanceScreen() -> Element {
    let auth = use_auth();
    let mut courses = use_signal(Vec::<AttendanceRecord>::new);
    let mut days = use_signal(Vec::<DayRecord>::new);
    let mut syncing = use_signal(|| true);
    let mut error = use_signal(|| None::<AttendanceError>);
    let mut stale_since = use_signal(|| None::<String>);
    // "Semester N is over" notice while the rows are from a finished semester.
    let mut semester_note = use_signal(|| None::<String>);
    let mut mode = use_signal(service::load_view_mode);
    let mut semester = use_signal(|| None::<SemesterProgress>);
    // Bunk planner: calendar + timetable inputs, user hours and corrections.
    let mut planner = use_signal(|| None::<PlannerInputs>);
    let mut course_inputs = use_signal(|| None::<CourseInputs>);
    let mut custom_hours = use_signal(bunk_service::load_daily_hours);
    let mut correction = use_signal(WorkingDayCorrection::default);
    let mut sheet = use_signal(|| None::<PlannerSheet>);
    let mut show_bunk = use_signal(|| false);
    let mut target_sig = use_signal(service::load_target);
    // OD / manual-absent marks (saved per account in sastrakit).
    let toast = use_toast();
    let mut overrides = use_signal(OverrideStore::default);
    // Course sheet: course code of the tapped row.
    let mut detail_for = use_signal(|| None::<String>);
    // Absent-dates sheet: course code it is open for.
    let mut absent_for = use_signal(|| None::<String>);
    // The absent hour whose reason is being edited.
    let mut reason_for = use_signal(|| None::<(LocalDate, HourCell)>);
    // Lab-day picker: course code of the tapped bunk-planner row.
    let mut lab_for = use_signal(|| None::<String>);
    let mut set_planner = move |kit: &sastrakit::Sastrakit, inputs: Option<PlannerInputs>| {
        if let Some(i) = &inputs {
            correction.set(bunk_service::load_corrections(&i.bounds));
        }
        course_inputs.set(inputs.and_then(|_| bunk_service::course_inputs(kit)));
        planner.set(inputs);
    };

    // Semester bar: computed once per visit, not on every render. The saved
    // calendar shows at once; the update check runs in the background.
    use_hook(move || {
        let Some(kit) = auth.kit() else {
            return;
        };
        let today = semester_service::today();
        let saved = semester_service::cached(&kit);
        if let Some(cal) = &saved {
            semester.set(semester_service::progress_from(cal, &kit, today));
            set_planner(&kit, bunk_service::inputs_from(cal, &kit, today));
        }
        spawn(async move {
            let latest = match semester_service::refresh(&kit, saved.as_ref()).await {
                Ok(Some(cal)) => {
                    crate::background::refresh_widgets(false);
                    Some(cal)
                }
                Ok(None) => saved,
                Err(e) => {
                    log::warn!("semester progress: calendar refresh failed: {e:?}");
                    saved
                }
            };
            let Some(cal) = latest else {
                return;
            };
            // First visit before the timetable tab was ever opened: fetch it once.
            if semester_service::progress_from(&cal, &kit, today).is_none() {
                semester_service::ensure_timetable(&kit).await;
            }
            semester.set(semester_service::progress_from(&cal, &kit, today));
            set_planner(&kit, bunk_service::inputs_from(&cal, &kit, today));
        });
    });

    // After the portal grid changes: drop marks the portal has caught up
    // with (or from an old semester), and save only if something changed.
    let mut reconcile_marks = move |kit: &sastrakit::Sastrakit, grid: &[DayRecord]| {
        let mut next = overrides.peek().clone();
        marks::reconcile(&mut next, grid);
        if next != *overrides.peek() {
            if let Err(e) = marks_service::save(kit, &next) {
                log::warn!("attendance: could not save reconciled marks: {e}");
            }
            overrides.set(next);
        }
    };

    let mut load = move |force: bool| {
        let Some(kit) = auth.kit() else {
            error.set(Some(AttendanceError::NoSession));
            syncing.set(false);
            return;
        };
        if !force {
            overrides.set(marks_service::load(&kit));
        }
        if let Ok(rows) = service::read_courses(&kit) {
            courses.set(rows);
        }
        if let Ok(d) = service::read_days(&kit) {
            days.set(d);
        }
        semester_note.set(finished_note(&kit, &courses.peek()));
        syncing.set(true);
        spawn(async move {
            let result = service::sync(&kit, force).await;
            match service::read_courses(&kit) {
                Ok(rows) => courses.set(rows),
                Err(e) => error.set(Some(e)),
            }
            // Hour-wise: keep the cached days if this read fails.
            if let Ok(d) = service::read_days(&kit) {
                reconcile_marks(&kit, &d);
                days.set(d);
            }
            let status = service::portal_status(&kit);
            let failed = result.is_err() || status.failed;
            if let Err(e) = result {
                error.set(Some(e));
            } else if !failed {
                error.set(None);
            }
            stale_since.set(failed.then(|| {
                status
                    .last_success_at
                    .map_or_else(|| "an earlier sync".to_string(), when)
            }));
            semester_note.set(finished_note(&kit, &courses.peek()));
            syncing.set(false);
        });
    };
    use_hook(move || load(false));

    let target = target_sig();
    // Grid with the student's OD marks applied; recomputed only when its
    // inputs change.
    let shown_days = use_memo(move || {
        let mut grid = days();
        marks::apply_to_grid(&overrides(), &mut grid);
        grid
    });
    let (od_marks, absent_marks) =
        shown_days
            .read()
            .iter()
            .flat_map(|d| d.hours.iter())
            .fold((0, 0), |(o, a), c| match c.override_kind {
                HourOverride::Od => (o + 1, a),
                HourOverride::ManualAbsent => (o, a + 1),
                _ => (o, a),
            });
    let views = logic::adjust_courses(&courses.read(), &shown_days.read());

    // "Mark OD" in the absent-dates list toggles one hour: apply at once,
    // save, undo on failure.
    let on_od = move |(date, cell): (LocalDate, HourCell)| {
        let Some(kit) = auth.kit() else {
            return;
        };
        let before = overrides.peek().clone();
        let mut next = before.clone();
        let now = chrono::Utc::now().timestamp();
        let today = semester_service::today();
        match marks::tap(&mut next, EditMode::MarkOd, date, &cell, now, today) {
            Some(ToggleOutcome::Rejected(reason)) => {
                toast.show(marks::reject_text(reason), Tone::Warning);
            }
            Some(_) => {
                overrides.set(next.clone());
                if let Err(e) = marks_service::save(&kit, &next) {
                    log::warn!("attendance: could not save mark: {e}");
                    overrides.set(before);
                    toast.show("Couldn't save your mark. Try again.", Tone::Danger);
                }
            }
            None => {}
        }
    };
    // A reason for one absent hour: apply at once, save, undo on failure.
    let on_reason_save = move |reason: Option<AbsenceReason>| {
        let Some((date, cell)) = reason_for() else {
            return;
        };
        reason_for.set(None);
        let Some(kit) = auth.kit() else {
            return;
        };
        let before = overrides.peek().clone();
        let mut next = before.clone();
        marks::set_reason(
            &mut next,
            HourKey {
                date,
                period: cell.period,
            },
            reason,
        );
        overrides.set(next.clone());
        if let Err(e) = marks_service::save(&kit, &next) {
            log::warn!("attendance: could not save reason: {e}");
            overrides.set(before);
            toast.show("Couldn't save the reason. Try again.", Tone::Danger);
        }
    };
    let summary = logic::summarize_courses(&views);
    let has_rows = !views.is_empty();
    let inputs = planner();
    let hours_now = inputs.map(|i| custom_hours().unwrap_or(i.timetable_hours));
    // Per-course budgets over the whole semester (corrections included),
    // using the hours shown on screen (OD preview applied) as "missed".
    let course_plans = match (inputs, course_inputs.read().as_ref()) {
        (Some(i), Some(ci)) if show_bunk() => {
            let records: Vec<AttendanceRecord> = views
                .iter()
                .map(|v| AttendanceRecord {
                    absent_hours: v.absent,
                    ..v.record.clone()
                })
                .collect();
            bunk_logic::course_plans(
                &records,
                &ci.entries,
                &ci.labs_needing_day,
                &bunk_logic::effective_days(&i.working, &correction()),
                target,
            )
        }
        _ => Vec::new(),
    };
    // Class hours of `code` still ahead this semester (the course sheet).
    let left_for = |code: &str| -> Option<u32> {
        let (i, ci) = (inputs?, course_inputs.read().clone()?);
        let record = views.iter().find(|v| v.record.course_code == code)?;
        let left = bunk_logic::days_left(&i, &correction());
        let plan = bunk_logic::course_plans(
            std::slice::from_ref(&record.record),
            &ci.entries,
            &ci.labs_needing_day,
            &left,
            target,
        )
        .pop()?;
        plan.gap.is_none().then_some(plan.semester_periods)
    };
    let plan = inputs.zip(hours_now).and_then(|(i, h)| {
        bunk_logic::plan_for(
            &i,
            &h,
            &correction(),
            summary.present,
            summary.absent,
            target,
        )
    });

    let body = if !has_rows && syncing() {
        rsx! {
            Stack { gap: Space::Md,
                Card { Skeleton { height: 96, lines: 2 } }
                Card { Skeleton { height: 20, lines: 4 } }
                Card { Skeleton { height: 20, lines: 6 } }
            }
        }
    } else if !has_rows {
        let (title, message) = match error() {
            Some(AttendanceError::NoSession) => (
                "Sign in to see attendance",
                "Your portal session isn't available.".to_string(),
            ),
            Some(e) => (
                "Couldn't load attendance",
                format!("Check your connection and try again. ({e:?})"),
            ),
            None => (
                "No attendance yet",
                "Nothing has been posted for this semester.".to_string(),
            ),
        };
        let tone = if error().is_some() {
            Tone::Danger
        } else {
            Tone::Neutral
        };
        rsx! {
            EmptyState {
                icon: IconName::Chart,
                title,
                pull_hint: true,
                message,
                tone,
                action_label: "Retry",
                on_action: move |()| load(true),
            }
        }
    } else {
        rsx! {
            Stack { gap: Space::Md,
                AttendanceBanners {
                    stale_since: stale_since(),
                    on_retry: move |()| load(true),
                    od_marks,
                    absent_marks,
                    semester_note: semester_note(),
                }
                SummaryCard {
                    summary,
                    target,
                    semester: semester(),
                    on_target: move |t: Target| {
                        service::save_target(t);
                        target_sig.set(t);
                    },
                }
                Button {
                    label: if show_bunk() { "Hide bunk planner" } else { "Show bunk planner" },
                    icon: if show_bunk() { IconName::Close } else { IconName::Calendar },
                    variant: ButtonVariant::Secondary,
                    full_width: true,
                    onclick: move |_| show_bunk.toggle(),
                }
                if show_bunk() {
                    BunkCard {
                        summary,
                        target,
                        plan,
                        ready: inputs.is_some(),
                        on_adjust: move |()| sheet.set(Some(PlannerSheet::Hours)),
                        on_recalibrate: move |()| sheet.set(Some(PlannerSheet::Recalibrate)),
                    }
                    CourseBudgets {
                        plans: course_plans.clone(),
                        courses: views.clone(),
                        on_pick_lab: move |code: String| lab_for.set(Some(code)),
                    }
                }
                ViewModeToggle {
                    mode: mode(),
                    onchange: move |m| {
                        mode.set(m);
                        service::save_view_mode(m);
                    },
                }
                if mode() == ViewMode::Coursewise {
                    CourseList {
                        courses: views.clone(),
                        target,
                        on_select: move |code: String| detail_for.set(Some(code)),
                    }
                } else {
                    DayList { days: shown_days() }
                }
            }
        }
    };

    rsx! {
        Screen {
            header: rsx! { TopBar { title: "Attendance" } },
            refreshing: syncing() && has_rows,
            on_refresh: move |()| {
                if !*syncing.peek() {
                    load(true);
                }
            },
            {body}
            if let Some(course) = detail_for()
                .and_then(|code| views.iter().find(|v| v.record.course_code == code).cloned())
            {
                CourseDetailSheet {
                    course_name: course.record.course_title.clone().unwrap_or_else(|| course.record.course_code.clone()),
                    present: course.present,
                    absent: course.absent,
                    od: course.od,
                    left: left_for(&course.record.course_code),
                    on_close: move |()| detail_for.set(None),
                    on_absent_dates: move |()| {
                        absent_for.set(detail_for());
                        detail_for.set(None);
                    },
                }
            }
            if let Some(course) = absent_for()
                .and_then(|code| views.iter().find(|v| v.record.course_code == code).cloned())
            {
                AbsentDatesSheet {
                    course_code: course.record.course_code.clone(),
                    course_name: course.record.course_title.clone().unwrap_or_else(|| course.record.course_code.clone()),
                    days: shown_days(),
                    reasons: overrides.read().reasons.clone(),
                    on_od,
                    on_reason: move |hour| reason_for.set(Some(hour)),
                    on_close: move |()| absent_for.set(None),
                }
            }
            if let Some((date, cell)) = reason_for() {
                AbsenceReasonSheet {
                    title: format!("{} · {}", day_label(date), hour_line(&cell)),
                    tags: overrides.read().reason_tags.clone(),
                    current: marks::reason_for(&overrides.read(), HourKey { date, period: cell.period }).cloned(),
                    on_save: on_reason_save,
                    on_close: move |()| reason_for.set(None),
                }
            }
            if let Some((code, name, raw_code, options)) = lab_for().and_then(|code| {
                // The pick is saved under the timetable's own code for the lab.
                let key = logic::normalize_course_code(&code);
                let plan = course_plans.iter().find(|p| p.course_code == code)?;
                let Some(CoursePlanGap::NeedsLabDay { options }) = &plan.gap else {
                    return None;
                };
                let raw = course_inputs
                    .read()
                    .as_ref()?
                    .labs_needing_day
                    .iter()
                    .find(|(lab, _)| logic::normalize_course_code(lab) == key)
                    .map(|(lab, _)| lab.clone())?;
                let name = views
                    .iter()
                    .find(|v| v.record.course_code == code)
                    .and_then(|v| v.record.course_title.clone())
                    .unwrap_or_else(|| code.clone());
                Some((code, name, raw, options.clone()))
            }) {
                LabDayPicker {
                    key: "{code}",
                    course_code: code,
                    course_name: name,
                    options,
                    selected: None,
                    on_save: move |day| {
                        let Some(kit) = auth.kit() else {
                            return;
                        };
                        match bunk_service::save_lab_day(&kit, &raw_code, day) {
                            Ok(()) => course_inputs.set(bunk_service::course_inputs(&kit)),
                            Err(e) => {
                                log::warn!("attendance: could not save lab day: {e}");
                                toast.show("Couldn't save your lab day. Try again.", Tone::Danger);
                            }
                        }
                    },
                    on_close: move |()| lab_for.set(None),
                }
            }
            if let (Some(i), Some(h)) = (inputs, hours_now) {
                match sheet() {
                    Some(PlannerSheet::Hours) => rsx! {
                        DailyHoursSheet {
                            hours: h,
                            timetable: i.timetable_hours,
                            on_save: move |saved: Option<DailyHours>| {
                                bunk_service::save_daily_hours(saved.as_ref());
                                custom_hours.set(saved);
                            },
                            on_close: move |()| sheet.set(None),
                        }
                    },
                    Some(PlannerSheet::Recalibrate) => rsx! {
                        RecalibrateSheet {
                            working: i.working,
                            correction: correction(),
                            summary: plan.map_or_else(
                                || "No teaching hours with these numbers.".to_string(),
                                |p| format!("Semester: {} hours · {} can be missed", p.semester_hours, p.max_bunkable),
                            ),
                            on_change: move |c: WorkingDayCorrection| {
                                bunk_service::save_corrections(&i.bounds, &c);
                                correction.set(c);
                            },
                            on_close: move |()| sheet.set(None),
                        }
                    },
                    None => rsx! {},
                }
            }
        }
    }
}

/// Which bunk-planner sheet is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlannerSheet {
    Hours,
    Recalibrate,
}
