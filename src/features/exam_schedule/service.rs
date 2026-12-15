//! IO edge: reads exams from sastrakit storage and subscribes to its update
//! events. Per user spec this service never fetches, caches or schedules
//! refreshes itself; sastrakit owns all of that.

use dioxus::dioxus_core::Task;
use dioxus::prelude::spawn;
use sastrakit::{ErrorKind, Event, Resource, Sastrakit, SyncOptions};

use super::logic;
use super::model::{Exam, ExamChange, LocalDate};

/// Error surfaced to the UI (maps to banner / empty-state copy).
#[derive(Clone, Debug, PartialEq)]
pub enum ExamScheduleError {
    NoSession,       // sastrakit has no session -> "Log in" banner
    Network(String), // last sastrakit refresh failed; cached rows still shown
    Parse(String),   // portal markup changed
}

/// One update pushed by sastrakit for the exams slice.
#[derive(Clone, Debug, PartialEq)]
pub struct ExamUpdate {
    pub exams: Vec<Exam>,
    pub changes: Vec<ExamChange>, // empty on first load
    pub fetched_at_unix: Option<i64>,
}

/// Current exams from sastrakit storage (persisted snapshot; instant on start).
pub fn read_exams(sync: &Sastrakit, lab_codes: &[String]) -> Vec<Exam> {
    logic::normalize(&sync.exam_schedule().unwrap_or_default(), lab_codes)
}

/// The portal's exams with the dates the student set filled in
/// (`custom::apply`). For the background reminders.
pub fn read_with_dates(sync: &Sastrakit, today: LocalDate) -> Vec<Exam> {
    let mut exams = read_exams(sync, &[]);
    super::custom::apply(&mut exams, &super::custom::load(sync), today);
    exams
}

/// Unix seconds of the last successful exams sync, if any.
pub fn last_success(sync: &Sastrakit) -> Option<i64> {
    sync.sync_status()
        .ok()?
        .into_iter()
        .find(|s| s.resource == Resource::ExamSchedule)
        .and_then(|s| s.last_success_at)
}

/// True when exams have never been synced (drives the skeleton).
pub fn never_synced(sync: &Sastrakit) -> bool {
    last_success(sync).is_none()
}

fn map_kind(kind: ErrorKind, message: &str) -> ExamScheduleError {
    match kind {
        ErrorKind::SessionExpired | ErrorKind::InvalidCredentials | ErrorKind::Auth => {
            ExamScheduleError::NoSession
        }
        ErrorKind::LayoutChanged | ErrorKind::Parse => {
            ExamScheduleError::Parse(message.to_string())
        }
        _ => ExamScheduleError::Network(message.to_string()),
    }
}

/// Subscribes to sastrakit exam updates; `on_update` runs on the UI thread.
/// Changes come from a diff against the previous snapshot (`logic::diff`), and the
/// first-ever sync (sastrakit's baseline) reports none. Call inside a Dioxus scope.
pub fn subscribe(
    sync: &Sastrakit,
    on_update: impl Fn(Result<ExamUpdate, ExamScheduleError>) + 'static,
) -> Subscription {
    let kit = sync.clone();
    let mut events = kit.subscribe();
    let mut previous = read_exams(&kit, &[]);
    let task = spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match events.recv().await {
                Ok(Event::ResourceUpdated {
                    resource: Resource::ExamSchedule,
                    changes,
                    ..
                }) => {
                    let exams = read_exams(&kit, &[]);
                    let diffed = if changes.baseline || changes.unchanged {
                        Vec::new()
                    } else {
                        let today = crate::features::timetable::service::local_now().date;
                        logic::diff(&previous, &exams, today)
                    };
                    previous = exams.clone();
                    on_update(Ok(ExamUpdate {
                        exams,
                        changes: diffed,
                        fetched_at_unix: last_success(&kit),
                    }));
                }
                Ok(Event::ResourceFailed {
                    resource: Resource::ExamSchedule,
                    kind,
                    message,
                }) => on_update(Err(map_kind(kind, &message))),
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
    Subscription { task: Some(task) }
}

/// Asks sastrakit to bump exams to the front of its refresh queue
/// (pull-to-refresh). MISSING FROM SASTRAKIT: priority hint; interim = a forced
/// sync of only the exams resource.
pub async fn request_refresh(sync: &Sastrakit) -> Result<(), ExamScheduleError> {
    let report = crate::core::sync_worker::sync(sync, SyncOptions::only([Resource::ExamSchedule]))
        .await
        .map_err(|e| match e {
            sastrakit::Error::NotLoggedIn => ExamScheduleError::NoSession,
            other => ExamScheduleError::Network(other.to_string()),
        })?;
    match report
        .failed
        .iter()
        .find(|(r, _)| *r == Resource::ExamSchedule)
    {
        Some((_, kind)) => Err(map_kind(*kind, &format!("{kind:?}"))),
        None => Ok(()),
    }
}

/// Drop handle; unsubscribes on drop.
pub struct Subscription {
    task: Option<Task>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.cancel();
        }
    }
}
