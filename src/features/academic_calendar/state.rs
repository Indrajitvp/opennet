//! Reactive state. `CalendarState` is provided once, app-wide (AppShell), so
//! timetable / attendance / home read the same snapshot without opening the
//! calendar screen. Screen-only UI state lives in `CalendarView`.

use dioxus::prelude::*;

use super::logic::{add_months, month_of, nearest_month_with_data};
use super::model::{
    AcademicCalendar, CalendarFilter, CalendarTrack, DateNotes, LocalDate, MonthCursor, TrackId,
};
use super::service::{cache, notes, prefs, CalendarError, CalendarService};
use crate::features::attendance::semester_progress::service::track_of;
use crate::features::auth::use_auth;
use crate::ui::layout::offline_banner::report_network;
use crate::ui::layout::{use_toast, ToastHandle};
use crate::ui::theme::Tone;

/// A saved calendar older than this gets a revision check on open.
const STALE_AFTER_SECS: i64 = 12 * 60 * 60;

/// Loading lifecycle of the selected track's calendar.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadState {
    /// No track chosen yet; the screen shows the picker.
    NeedsTrack,
    /// First load, nothing cached.
    Loading,
    /// Data to show; `refreshing` = background refresh in flight.
    Ready {
        refreshing: bool,
        last_error: Option<CalendarError>,
    },
    /// Failed with nothing cached.
    Failed(CalendarError),
}

/// App-wide calendar data. `calendar` is what consumers read.
#[derive(Clone, Copy, PartialEq)]
pub struct CalendarState {
    pub load: Signal<LoadState>,
    pub calendar: Signal<Option<AcademicCalendar>>,
    pub tracks: Signal<Vec<CalendarTrack>>,
    pub notes: Signal<DateNotes>,
    /// The chosen programme (saved pick, else the one the profile implies).
    pub selected: Signal<Option<TrackId>>,
    /// `None` when this build has no Supabase config.
    pub service: Signal<Option<CalendarService>>,
    /// Pull-to-refresh failures are reported here (the calendar comes from
    /// Supabase, so the shared sastrakit watcher in `Screen` doesn't see them).
    toast: ToastHandle,
}

/// Toast text for a failed pull-to-refresh; `None` for a build without
/// Supabase config (nothing the user can do about it).
pub fn refresh_failure_message(error: &CalendarError) -> Option<String> {
    let reason = match error {
        CalendarError::Offline => "no internet connection",
        CalendarError::Http(..) => "the calendar server isn't responding",
        CalendarError::Parse(_) => "the calendar data couldn't be read",
        CalendarError::Storage(_) => "couldn't save to this device",
        CalendarError::NotConfigured => return None,
    };
    Some(format!("Couldn't refresh: {reason}. Showing saved data."))
}

/// Body mode of the calendar screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BodyMode {
    #[default]
    Month,
    Agenda,
}

/// Which sheet is open on the calendar screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenSheet {
    TrackPicker,
    Search,
    Note { date: LocalDate },
    Legend,
}

/// Screen-local view state (provided by the screen).
#[derive(Clone, Copy, PartialEq)]
pub struct CalendarView {
    pub cursor: Signal<MonthCursor>,
    pub selected: Signal<LocalDate>,
    pub filter: Signal<CalendarFilter>,
    pub mode: Signal<BodyMode>,
    pub sheet: Signal<Option<OpenSheet>>,
}

/// Creates the app-wide state: loads prefs, cache and notes synchronously,
/// then refreshes in the background (revision check).
///
/// The shell has no `RefreshRegistry` yet, so no refresher is registered with
/// `use_refresh`; the screen's pull-to-refresh calls `refresh(true)`.
pub fn use_calendar_provider(service: CalendarService) -> CalendarState {
    use_calendar_provider_with(Ok(service))
}

/// Like `use_calendar_provider`, but takes the result of
/// `CalendarService::new()` so a build without Supabase config shows the
/// "not available" state instead of failing.
pub fn use_calendar_provider_with(
    service: Result<CalendarService, CalendarError>,
) -> CalendarState {
    let auth = use_auth();
    let toast = use_toast();
    let state = use_context_provider(|| {
        let (service, error) = match service {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(e)),
        };
        // Saved pick first; otherwise whatever the portal profile implies
        // (never guessed: unknown programmes ask the user).
        let selected = prefs::load_selected().or_else(|| auth.kit().as_ref().and_then(track_of));
        let calendar = selected
            .as_ref()
            .zip(service.as_ref())
            .and_then(|(id, s)| s.cached(id));
        let load = match (&error, &selected, &calendar) {
            (Some(e), _, None) => LoadState::Failed(e.clone()),
            (_, None, _) => LoadState::NeedsTrack,
            (_, Some(_), None) => LoadState::Loading,
            (e, Some(_), Some(_)) => LoadState::Ready {
                refreshing: false,
                last_error: e.clone(),
            },
        };
        CalendarState {
            load: Signal::new(load),
            calendar: Signal::new(calendar),
            tracks: Signal::new(Vec::new()),
            notes: Signal::new(notes::load_notes()),
            selected: Signal::new(selected),
            service: Signal::new(service),
            toast,
        }
    });
    use_hook(move || {
        let due = match state.calendar.peek().as_ref() {
            Some(cal) => chrono::Utc::now().timestamp() - cal.fetched_at > STALE_AFTER_SECS,
            None => state.selected.peek().is_some(),
        };
        if due {
            state.refresh(false);
        }
    });
    state
}

/// Reads the app-wide state (any feature).
pub fn use_calendar() -> CalendarState {
    use_context::<CalendarState>()
}

/// Creates the screen's view state; initial month from
/// `logic::nearest_month_with_data`, selected = today.
pub fn use_calendar_view(state: CalendarState, today: LocalDate) -> CalendarView {
    let cursor = use_signal(|| match state.calendar.peek().as_ref() {
        Some(cal) => nearest_month_with_data(cal, today),
        None => month_of(today),
    });
    let selected = use_signal(|| today);
    let filter = use_signal(CalendarFilter::default);
    let mode = use_signal(BodyMode::default);
    let sheet = use_signal(|| None);
    CalendarView {
        cursor,
        selected,
        filter,
        mode,
        sheet,
    }
}

impl CalendarState {
    /// Background refresh; `force` skips the revision check (pull-to-refresh).
    pub fn refresh(&self, force: bool) {
        let state = *self;
        spawn(async move { state.run_refresh(force).await });
    }

    async fn run_refresh(self, force: bool) {
        let mut load = self.load;
        let mut calendar = self.calendar;
        let Some(service) = self.service.peek().clone() else {
            return;
        };
        let Some(id) = self.selected.peek().clone() else {
            return;
        };
        let current = self.calendar.peek().clone();
        load.set(if current.is_some() {
            LoadState::Ready {
                refreshing: true,
                last_error: None,
            }
        } else {
            LoadState::Loading
        });
        let track = match current.as_ref().map(|c| c.track.clone()) {
            Some(track) => Ok(track),
            None => self.find_track(&service, &id).await,
        };
        let result = match track {
            Ok(track) => {
                service
                    .refresh(&track, current.as_ref().map(|c| &c.revision), force)
                    .await
            }
            Err(e) => Err(e),
        };
        // The user may have switched programme while this was running.
        if self.selected.peek().as_ref() != Some(&id) {
            return;
        }
        match result {
            Ok(fresh) => {
                report_network(true);
                if let Some(cal) = fresh {
                    calendar.set(Some(cal));
                    crate::background::refresh_widgets(false);
                }
                load.set(LoadState::Ready {
                    refreshing: false,
                    last_error: None,
                });
            }
            Err(e) => {
                report_network(!matches!(e, CalendarError::Offline));
                log::warn!("calendar: refresh failed: {e:?}");
                // A pull with a calendar on screen: say why it didn't update.
                if force && self.calendar.peek().is_some() {
                    if let Some(message) = refresh_failure_message(&e) {
                        self.toast.show(message, Tone::Warning);
                    }
                }
                load.set(if self.calendar.peek().is_some() {
                    LoadState::Ready {
                        refreshing: false,
                        last_error: Some(e),
                    }
                } else {
                    LoadState::Failed(e)
                });
            }
        }
    }

    async fn find_track(
        &self,
        service: &CalendarService,
        id: &TrackId,
    ) -> Result<CalendarTrack, CalendarError> {
        let known = self.tracks.peek().iter().find(|t| &t.id == id).cloned();
        if let Some(track) = known {
            return Ok(track);
        }
        let all = service.tracks().await?;
        let mut tracks = self.tracks;
        tracks.set(all.clone());
        all.into_iter()
            .find(|t| &t.id == id)
            .ok_or_else(|| CalendarError::Http(404, "programme not found".into()))
    }

    /// Loads the picker's track list (cached list when offline).
    pub fn load_tracks(&self) {
        let state = *self;
        spawn(async move {
            let Some(service) = state.service.peek().clone() else {
                return;
            };
            match service.tracks().await {
                Ok(all) => {
                    let mut tracks = state.tracks;
                    tracks.set(all);
                }
                Err(e) => log::warn!("calendar: track list unavailable: {e:?}"),
            }
        });
    }

    /// Switches track: saves the pref, shows its cache (or Loading), refreshes.
    pub fn select_track(&self, track: TrackId) {
        let mut selected = self.selected;
        let mut calendar = self.calendar;
        let mut load = self.load;
        if let Err(e) = prefs::save_selected(&track) {
            log::warn!("calendar: could not save the programme: {e:?}");
        }
        if let Err(e) = cache::prune(&track) {
            log::warn!("calendar: could not prune old calendars: {e:?}");
        }
        let cached = self.service.peek().as_ref().and_then(|s| s.cached(&track));
        load.set(if cached.is_some() {
            LoadState::Ready {
                refreshing: false,
                last_error: None,
            }
        } else {
            LoadState::Loading
        });
        calendar.set(cached);
        selected.set(Some(track));
        self.refresh(false);
    }

    /// Saves (or, when blank after trim, deletes) the note for `date`.
    pub fn set_note(&self, date: LocalDate, text: String) {
        let mut signal = self.notes;
        let mut all = self.notes.peek().clone();
        let text = text.trim();
        if text.is_empty() {
            all.remove(&date);
        } else {
            all.insert(date, text.to_string());
        }
        if let Err(e) = notes::save_notes(&all) {
            log::warn!("calendar: could not save notes: {e:?}");
        }
        signal.set(all);
    }
}

impl CalendarView {
    /// Moves the displayed month by `delta` (buttons and horizontal swipe).
    pub fn shift_month(&self, delta: i32) {
        let mut cursor = self.cursor;
        let next = add_months(*self.cursor.peek(), delta);
        cursor.set(next);
    }

    /// Jumps cursor and selection to today.
    pub fn go_to_today(&self, today: LocalDate) {
        let mut cursor = self.cursor;
        let mut selected = self.selected;
        cursor.set(month_of(today));
        selected.set(today);
    }

    /// Selects a date; moves the cursor if it is in another month.
    pub fn select(&self, date: LocalDate) {
        let mut cursor = self.cursor;
        let mut selected = self.selected;
        selected.set(date);
        if *self.cursor.peek() != month_of(date) {
            cursor.set(month_of(date));
        }
    }
}
