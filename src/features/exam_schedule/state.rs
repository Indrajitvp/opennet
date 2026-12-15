//! Reactive state, provided once via context. Derived values are memos over
//! pure `logic` calls; "today" comes from a day-ticking signal.

use std::time::Duration;

use dioxus::prelude::*;
use sastrakit::Sastrakit;

use super::custom::{self, CustomDates};
use super::logic;
use super::model::{
    Exam, ExamGroup, ExamHint, ExamRow, ExamStatus, GroupBy, LocalDate, SortDir, SortKey,
};
use super::service::{self, ExamScheduleError};
use crate::features::auth::use_auth;
use crate::features::timetable::service::local_now;
use crate::ui::layout::toast_host::use_toast;
use crate::ui::theme::Tone;

/// Load lifecycle.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum LoadState {
    #[default]
    Loading, // nothing in sastrakit yet -> skeleton table
    Ready,
    Failed(ExamScheduleError), // nothing to show -> error empty state
}

/// Source signals.
#[derive(Clone, Copy)]
pub struct ExamScheduleState {
    pub exams: Signal<Vec<Exam>>, // the portal's, without the dates the student set
    pub custom: Signal<CustomDates>, // dates the student set (`custom`)
    pub editing: Signal<Option<Exam>>, // exam whose date sheet is open
    pub load: Signal<LoadState>,
    pub stale_error: Signal<Option<ExamScheduleError>>, // refresh failed, rows shown
    pub today: Signal<LocalDate>,                       // updated at local midnight
    pub show_past: Signal<bool>,                        // "Past" tab selected (default: Upcoming)
    pub refreshing: Signal<bool>,                       // pull-to-refresh in flight ("Updating...")
    pub kit: Signal<Option<Sastrakit>>,                 // handle `refresh` talks to
}

/// Derived values.
#[derive(Clone, Copy)]
pub struct ExamScheduleDerived {
    pub rows: Memo<Vec<ExamRow>>,     // logic::build_rows
    pub groups: Memo<Vec<ExamGroup>>, // date groups of the selected tab
    pub hint: Memo<ExamHint>,         // logic::exam_hint
    pub past_count: Memo<usize>,
}

/// Seconds until the next local midnight.
fn secs_until_midnight() -> u64 {
    use chrono::Timelike;
    let since = u64::from(chrono::Local::now().time().num_seconds_from_midnight());
    86_400u64.saturating_sub(since)
}

/// Date groups for one tab: upcoming soonest first (undated last), or past
/// most recent first.
pub fn visible_groups(rows: &[ExamRow], past: bool) -> Vec<ExamGroup> {
    let mut rows: Vec<ExamRow> = rows
        .iter()
        .filter(|r| (r.status == ExamStatus::Past) == past)
        .cloned()
        .collect();
    let dir = if past { SortDir::Desc } else { SortDir::Asc };
    logic::sort_rows(&mut rows, SortKey::Date, dir);
    logic::group_rows(rows, GroupBy::Date)
}

/// Source signals, the update subscription and the midnight ticker.
fn use_exam_state() -> ExamScheduleState {
    let auth = use_auth();
    let toast = use_toast();
    let kit = auth.kit();

    let exams = use_signal({
        let kit = kit.clone();
        move || {
            kit.as_ref()
                .map(|k| service::read_exams(k, &[]))
                .unwrap_or_default()
        }
    });
    let load = use_signal({
        let kit = kit.clone();
        move || match &kit {
            None => LoadState::Failed(ExamScheduleError::NoSession),
            Some(k) if exams.peek().is_empty() && service::never_synced(k) => LoadState::Loading,
            Some(_) => LoadState::Ready,
        }
    });
    let custom = use_signal({
        let kit = kit.clone();
        move || kit.as_ref().map(custom::load).unwrap_or_default()
    });
    let editing = use_signal(|| None::<Exam>);
    let stale_error = use_signal(|| None::<ExamScheduleError>);
    let mut today = use_signal(|| local_now().date);
    let show_past = use_signal(|| false);
    let refreshing = use_signal(|| false);
    let kit_signal = use_signal(|| kit.clone());

    // Local midnight ticker: highlights move without a refresh.
    use_hook(move || {
        spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(secs_until_midnight() + 1)).await;
                today.set(local_now().date);
            }
        })
    });

    // Dropped with the scope; no-op without a session.
    use_hook(move || {
        std::rc::Rc::new(kit.map(|k| {
            service::subscribe(&k, move |update| {
                let (mut exams, mut load, mut stale_error) = (exams, load, stale_error);
                match update {
                    Ok(u) => {
                        if let Some(msg) = logic::change_toast(&u.changes, &u.exams) {
                            toast.show(msg, Tone::Info);
                        }
                        exams.set(u.exams);
                        load.set(LoadState::Ready);
                        stale_error.set(None);
                    }
                    Err(e) => {
                        if exams.peek().is_empty() {
                            load.set(LoadState::Failed(e));
                        } else {
                            stale_error.set(Some(e));
                        }
                    }
                }
            })
        }))
    });

    ExamScheduleState {
        exams,
        custom,
        editing,
        load,
        stale_error,
        today,
        show_past,
        refreshing,
        kit: kit_signal,
    }
}

fn derive(state: ExamScheduleState) -> ExamScheduleDerived {
    let rows = use_memo(move || {
        let today = (state.today)();
        let mut exams = state.exams.read().clone();
        custom::apply(&mut exams, &state.custom.read(), today);
        logic::build_rows(&exams, today)
    });
    let groups = use_memo(move || visible_groups(&rows.read(), (state.show_past)()));
    let hint = use_memo(move || logic::exam_hint(&rows.read()));
    let past_count = use_memo(move || {
        rows.read()
            .iter()
            .filter(|r| r.status == ExamStatus::Past)
            .count()
    });
    ExamScheduleDerived {
        rows,
        groups,
        hint,
        past_count,
    }
}

/// Creates signals, reads sastrakit, subscribes to updates (toasting
/// `logic::change_toast`). The "exams" refresh-registry key is not registered
/// yet: the shell's registry is still a skeleton.
pub fn use_exam_schedule_provider() -> (ExamScheduleState, ExamScheduleDerived) {
    let state = use_exam_state();
    let derived = derive(state);
    use_context_provider(|| state);
    use_context_provider(|| derived);
    (state, derived)
}

/// Reads the provided state from context.
pub fn use_exam_schedule() -> (ExamScheduleState, ExamScheduleDerived) {
    (
        use_context::<ExamScheduleState>(),
        use_context::<ExamScheduleDerived>(),
    )
}

/// Home "Today" tile: exam today / next exam. Read-only memo. Uses the provided
/// state when the schedule is mounted app-wide, else keeps its own light copy.
pub fn use_exam_hint() -> Memo<ExamHint> {
    if let Some(derived) = try_use_context::<ExamScheduleDerived>() {
        return derived.hint;
    }
    let state = use_exam_state();
    derive(state).hint
}

/// Saves (or clears, with `None`) the date the student set for `exam`.
pub fn set_date(
    state: ExamScheduleState,
    exam: &Exam,
    value: Option<custom::SetDate>,
) -> Result<(), String> {
    let kit = state
        .kit
        .peek()
        .clone()
        .ok_or("Sign in to save exam dates.")?;
    let today = *state.today.peek();
    let next = custom::with(&state.custom.peek(), custom::key(&exam.key), value, today);
    custom::save(&kit, &next)?;
    let mut signal = state.custom;
    signal.set(next);
    Ok(())
}

/// Pull-to-refresh: asks sastrakit for priority refresh; sets `stale_error` on failure.
pub async fn refresh(state: ExamScheduleState) {
    let (mut exams, mut load, mut stale_error, mut refreshing) =
        (state.exams, state.load, state.stale_error, state.refreshing);
    let Some(kit) = state.kit.peek().clone() else {
        stale_error.set(Some(ExamScheduleError::NoSession));
        return;
    };
    if *refreshing.peek() {
        return;
    }
    refreshing.set(true);
    match service::request_refresh(&kit).await {
        Ok(()) => {
            exams.set(service::read_exams(&kit, &[]));
            load.set(LoadState::Ready);
            stale_error.set(None);
        }
        Err(e) => {
            if exams.peek().is_empty() {
                load.set(LoadState::Failed(e));
            } else {
                stale_error.set(Some(e));
            }
        }
    }
    refreshing.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::exam_schedule::model::{ExamKey, ExamKind, ExamTime, Session};

    fn row(code: &str, status: ExamStatus, day: u8) -> ExamRow {
        let date = LocalDate {
            year: 2026,
            month: 12,
            day,
        };
        ExamRow {
            exam: Exam {
                key: ExamKey {
                    course_code: code.into(),
                    kind: ExamKind::EndSem,
                },
                course_name: code.into(),
                date: Some(date),
                weekday: Some(logic::weekday_of(date)),
                time: ExamTime {
                    start: None,
                    end: None,
                    session: Session::Unknown,
                    raw: String::new(),
                },
                venue: None,
                seat: None,
                portal_status: String::new(),
                set_by_you: false,
            },
            status,
            days_left: Some(i32::from(day) - 3),
        }
    }

    #[test]
    fn tabs_split_upcoming_and_past() {
        let rows = vec![
            row("OLD", ExamStatus::Past, 1),
            row("OLDER", ExamStatus::Past, 2),
            row("NEXT", ExamStatus::Next, 8),
            row("NOW", ExamStatus::Today, 3),
        ];
        let codes = |groups: Vec<ExamGroup>| -> Vec<String> {
            groups
                .into_iter()
                .flat_map(|g| g.rows)
                .map(|r| r.exam.key.course_code)
                .collect()
        };
        assert_eq!(codes(visible_groups(&rows, false)), ["NOW", "NEXT"]);
        assert_eq!(codes(visible_groups(&rows, true)), ["OLDER", "OLD"]);
    }
}
