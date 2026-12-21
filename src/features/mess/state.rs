//! Reactive mess state, provided by the home screen so the card and the week
//! sheet share one snapshot. Cache-first: first paint never waits on IO.

use dioxus::prelude::*;
use sastrakit::Sastrakit;

use super::logic::{card_state, chosen_mess, next_refresh_at, pin_for};
use super::model::{
    LocalDate, LocalDateTime, MessCardState, MessId, MessInfo, MessMenu, MessPrefs, WeekParity,
};
use super::service::{self, MessError, MessService};
use crate::features::academic_calendar::model::AcademicCalendar;
use crate::features::mess::logic::day_number;
use crate::features::student_details::model::Gender;
use crate::features::student_details::state::DetailsState;
use crate::features::student_details::use_details;

/// Fetch lifecycle for the selected mess.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadState {
    Idle,
    Loading,
    Failed(String),
}

/// Signal handles; `Copy`, cheap to pass to components.
#[derive(Clone, Copy)]
pub struct MessState {
    pub menu: Signal<Option<MessMenu>>,
    pub directory: Signal<Vec<MessInfo>>,
    pub prefs: Signal<MessPrefs>,
    pub load: Signal<LoadState>,
    /// IST "now", re-armed by `use_mess_ticker` (not a fixed interval).
    pub now: Signal<LocalDateTime>,
    /// Week sheet open, and which date's week it shows.
    pub sheet: Signal<Option<LocalDate>>,
    /// Portal (mess name, hostel name), when the student has a hostel.
    pub portal_hostel: Signal<Option<(String, String)>>,
    /// Saved academic calendar (holiday breakfast timings); `None` = regular.
    pub calendar: Signal<Option<AcademicCalendar>>,
    /// Mess picker sheet open.
    pub picker: Signal<bool>,
    /// Student details (gender picks the default mess).
    pub details: DetailsState,
    /// Signed-in account; the hand-picked mess is stored per account.
    pub kit: Signal<Sastrakit>,
}

fn error_text(e: &MessError) -> String {
    match e {
        MessError::Offline => "Couldn't reach the menu server. Check your connection.".into(),
        MessError::NotConfigured => "This build has no menu server configured.".into(),
        MessError::Http(code, _) => format!("The menu server answered {code}."),
        MessError::Parse(_) => "The menu data looked wrong, so it wasn't used.".into(),
        MessError::Storage(e) => format!("Couldn't save the menu ({e})."),
    }
}

/// Creates and provides the state; loads cache, then refreshes in the
/// background when the mess is known. Call once (home screen).
pub fn use_mess_provider(service: MessService, portal: Sastrakit) -> MessState {
    let details = use_details();
    let state = use_context_provider(|| {
        let mut prefs = service::load_prefs();
        let (picked, picked_as) = service::load_override(&portal);
        prefs.mess_override = picked;
        prefs.override_gender = picked_as;
        let gender = details.gender();
        let directory = service.cached_directory();
        let portal_hostel = portal.hostel().ok().flatten().map(|h| {
            (
                h.mess_name.unwrap_or_default(),
                h.hostel_name.unwrap_or_default(),
            )
        });
        let chosen = chosen_mess(
            &prefs,
            gender,
            portal_hostel
                .as_ref()
                .map(|(m, h)| (m.as_str(), h.as_str())),
            &directory,
        );
        let menu = chosen.as_ref().and_then(|m| service.cached(m));
        MessState {
            menu: Signal::new(menu),
            directory: Signal::new(directory),
            prefs: Signal::new(prefs),
            load: Signal::new(LoadState::Idle),
            now: Signal::new(service::now_ist()),
            sheet: Signal::new(None),
            portal_hostel: Signal::new(portal_hostel),
            calendar: Signal::new(
                crate::features::attendance::semester_progress::service::cached(&portal),
            ),
            picker: Signal::new(false),
            details,
            kit: Signal::new(portal.clone()),
        }
    });
    // Runs on mount and whenever the effective mess changes (gender edited in
    // Settings, a hand pick, the directory loading): show that mess's cached
    // menu at once, then check for a newer one.
    let chosen = use_memo(move || state.chosen());
    use_effect(move || {
        let chosen = chosen();
        let mut menu = state.menu;
        let showing = menu.peek().as_ref().map(|m| m.mess.clone());
        if chosen != showing {
            menu.set(
                chosen
                    .as_ref()
                    .and_then(|m| MessService::new().ok().and_then(|s| s.cached(m))),
            );
        }
        state.refresh(false);
    });
    state
}

/// Reads the provided state from context.
pub fn use_mess() -> MessState {
    use_context::<MessState>()
}

/// Memo of the home card (re-derives on now / menu / prefs / calendar).
pub fn use_mess_card(state: MessState) -> Memo<MessCardState> {
    use_memo(move || {
        let chosen = state.chosen();
        let name = chosen.as_ref().map(|id| state.mess_name(id));
        let load = state.load.read().clone();
        let error = match &load {
            LoadState::Failed(e) => Some(e.clone()),
            _ => None,
        };
        card_state(
            *state.now.read(),
            name.as_deref(),
            state.menu.read().as_ref(),
            state.calendar.read().as_ref(),
            &state.prefs.read(),
            load == LoadState::Loading,
            error.as_deref(),
        )
    })
}

/// Seconds from `now` (minute precision) until `target`, at least 1.
fn seconds_until(now: LocalDateTime, target: LocalDateTime) -> u64 {
    let minutes = (day_number(target.date) - day_number(now.date)) * 24 * 60
        + i64::from(target.time.0)
        - i64::from(now.time.0);
    let into_minute = i64::from(chrono::Timelike::second(&chrono::Utc::now()));
    u64::try_from(minutes * 60 - into_minute)
        .unwrap_or(1)
        .max(1)
}

/// One timer set to `logic::next_refresh_at`, re-armed after each fire.
/// (No fixed polling; the next fire is computed from the meal windows.)
pub fn use_mess_ticker(mut state: MessState) {
    use_future(move || async move {
        loop {
            let now = *state.now.peek();
            let next = next_refresh_at(
                now,
                state.menu.peek().as_ref(),
                state.calendar.peek().as_ref(),
            );
            // Cap the sleep so a suspended app catches up within 15 minutes.
            let secs = seconds_until(now, next).min(15 * 60);
            tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
            state.now.set(service::now_ist());
        }
    });
}

impl MessState {
    /// The mess the card is for: a hand pick (while the gender it was made
    /// under still holds), else the gender's mess, else the portal mapping.
    pub fn chosen(&self) -> Option<MessId> {
        let hostel = self.portal_hostel.read();
        chosen_mess(
            &self.prefs.read(),
            self.details.gender(),
            hostel.as_ref().map(|(m, h)| (m.as_str(), h.as_str())),
            &self.directory.read(),
        )
    }

    /// Display name of a mess id (falls back to the id).
    pub fn mess_name(&self, id: &MessId) -> String {
        self.directory
            .read()
            .iter()
            .find(|m| &m.id == id)
            .map_or_else(|| id.0.clone(), |m| m.name.clone())
    }

    /// Revision-checked refresh (pull-to-refresh, app start). Keeps the
    /// cached menu on failure.
    pub fn refresh(&self, force: bool) {
        let Some(mess) = self.chosen() else {
            return;
        };
        let service = match MessService::new() {
            Ok(s) => s,
            Err(e) => {
                let mut load = self.load;
                load.set(LoadState::Failed(error_text(&e)));
                return;
            }
        };
        let (mut menu, mut load) = (self.menu, self.load);
        let known = menu
            .peek()
            .as_ref()
            .filter(|m| m.mess == mess)
            .map(|m| m.revision.clone());
        if known.is_none() {
            load.set(LoadState::Loading);
        }
        spawn(async move {
            match service.refresh(&mess, known.as_deref(), force).await {
                Ok(Some(fresh)) => {
                    menu.set(Some(fresh));
                    load.set(LoadState::Idle);
                    // The new menu is already cached; show it on the widget.
                    crate::background::refresh_widgets(false);
                }
                Ok(None) => load.set(LoadState::Idle),
                Err(e) => {
                    log::warn!("mess: refresh failed: {e:?}");
                    load.set(LoadState::Failed(error_text(&e)));
                }
            }
        });
    }

    fn save(&self) {
        if let Err(e) = service::save_prefs(&self.prefs.peek()) {
            log::warn!("mess: could not save prefs: {e:?}");
        }
        // The home-screen mess widget reads the same pin.
        crate::background::refresh_widgets(false);
    }

    /// The hand-picked mess, if it still applies (picked under the current
    /// gender). `None` = automatic.
    pub fn active_override(&self) -> Option<MessId> {
        let prefs = self.prefs.read();
        let gender: Option<Gender> = self.details.gender();
        prefs
            .mess_override
            .clone()
            .filter(|_| prefs.override_gender == gender)
    }

    /// User picks a mess (`None` = automatic), saved for this account under
    /// the current gender. The provider's effect reloads the menu.
    pub fn choose_mess(&self, mess: Option<MessId>) {
        let gender = self.details.gender();
        if let Err(e) = service::save_override(&self.kit.peek(), mess.as_ref(), gender) {
            log::warn!("mess: could not save the chosen mess: {e:?}");
        }
        crate::background::refresh_widgets(false);
        let mut prefs = self.prefs;
        let mut p = prefs.write();
        p.override_gender = mess.as_ref().and(gender);
        p.mess_override = mess;
    }

    /// "The week containing `week_of` is `parity`" (from the week sheet).
    pub fn pin_week(&self, week_of: LocalDate, parity: WeekParity) {
        let today = self.now.peek().date;
        let mut prefs = self.prefs;
        prefs.write().pin = Some(pin_for(week_of, parity, today));
        self.save();
    }

    /// Drop the user pin and fall back to remote / built-in anchors.
    pub fn clear_pin(&self) {
        let mut prefs = self.prefs;
        prefs.write().pin = None;
        self.save();
    }

    /// Open the week sheet on the week of `date` (the card's slot date).
    pub fn open_sheet(&self, date: LocalDate) {
        let mut sheet = self.sheet;
        sheet.set(Some(date));
    }
}
