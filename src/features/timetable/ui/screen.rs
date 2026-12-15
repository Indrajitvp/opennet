//! Root timetable screen: provides state, picks the body for the current
//! load state and view mode.
//!
//! Top-bar actions: "Class alerts" (the alerts sheet) and "Your lab batch"
//! (the split-batch sheet). Out of scope for now: week grid, slot editor,
//! day-order and note sheets.

use dioxus::prelude::*;

use super::alerts_sheet::ClassAlertsSheet;
use super::batch_sheet::BatchSheet;
use super::day_tabs::DayTabs;
use super::day_view::{DayView, FriendWeek};
use super::header::TimetableHeader;
use super::now_banner::NowBanner;
use super::states::{StaleBanner, TimetableEmpty, TimetableFailed, TimetableLoading};
use crate::background::class_alerts::{self, ClassAlert, ClassAlerts};
use crate::background::prefs;
use crate::features::account::use_account;
use crate::features::auth::use_auth;
use crate::features::timetable::logic::{
    add_days, resolve_day, split_choices, weekday_of, with_pick, SplitChoice,
};
use crate::features::timetable::model::{
    DaySchedule, LocalDate, ResolvedSlot, ViewMode, Weekday, TEACHING_DAYS,
};
use crate::features::timetable::service::{TimetableError, TimetableService};
use crate::features::timetable::state::{
    use_lab_choices, use_now_status, use_timetable_provider, use_timetable_state,
    use_week_schedule, LoadState,
};
use crate::ui::layout::{use_toast, Screen, TopBar};
use crate::ui::theme::{Space, Tone};
use crate::ui::{Button, ButtonVariant, Card, CardVariant, IconName, Stack, Text, TextVariant};

/// Props wrapper: the handle never changes while the screen is mounted
/// (sign-out remounts the app shell), so equality is trivially true.
#[derive(Clone)]
struct KitProp(sastrakit::Sastrakit);

impl PartialEq for KitProp {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Timetable tab. Layout: top bar, Day/Week switch, now banner, day tabs,
/// day card, lab-days prompt.
#[component]
pub fn TimetableScreen() -> Element {
    rsx! { TimetableEntry { start: ViewMode::Day } }
}

/// The Friends route: the same screen, opened on the Friends tab.
#[component]
pub fn FriendsScreen() -> Element {
    rsx! { TimetableEntry { start: ViewMode::Friends } }
}

#[component]
fn TimetableEntry(start: ViewMode) -> Element {
    match use_auth().kit() {
        Some(kit) => rsx! {
            TimetableRoot { kit: KitProp(kit), start }
        },
        None => rsx! {
            Screen { header: rsx! { TopBar { title: "Timetable" } },
                TimetableFailed {
                    error: TimetableError::Storage("app storage is not open".into()),
                    on_retry: |_| {},
                }
            }
        },
    }
}

#[component]
fn TimetableRoot(kit: KitProp, start: ViewMode) -> Element {
    let service = use_hook(|| TimetableService::new(kit.0.clone()));
    let state = use_timetable_provider(service.clone());
    use_hook(move || state.set_view(start));
    use_context_provider({
        let service = service.clone();
        || service
    });
    let refreshing = matches!(
        &*state.load.read(),
        LoadState::Ready {
            refreshing: true,
            ..
        }
    );
    let mut batch_open = use_context_provider(|| BatchOpen(Signal::new(false))).0;
    let mut alerts_open = use_signal(|| false);
    let mut alerts = use_signal(|| class_alerts::load().alerts);
    let account = use_account();
    let toast = use_toast();
    // Saves the alerts with their alarm minutes and hands them to Android.
    let store_alerts = move |list: Vec<ClassAlert>| {
        let week = alert_week(state);
        let mut stored = ClassAlerts {
            alerts: list,
            // Timetable not loaded yet: keep the alarms until it is (the
            // effect below re-derives them then).
            minutes: class_alerts::load().minutes,
        };
        if week.iter().any(|(_, slots)| !slots.is_empty()) {
            stored.refresh_minutes(&week);
        }
        if let Err(e) = class_alerts::save(&stored) {
            toast.show(e, Tone::Danger);
            return;
        }
        if stored.alerts.iter().any(|a| a.on) {
            prefs::request_notifications();
        }
        alerts.set(stored.alerts);
        prefs::push_schedule(prefs::load(), account.signed_in());
    };
    // A changed timetable (new semester, lab batch) moves the class times:
    // re-derive the alarm minutes.
    use_effect(move || {
        let week = alert_week(state);
        if week.iter().all(|(_, slots)| slots.is_empty()) {
            return;
        }
        let mut stored = class_alerts::load();
        if !stored.alerts.is_empty() && stored.refresh_minutes(&week) {
            match class_alerts::save(&stored) {
                Ok(()) => prefs::push_schedule(prefs::load(), account.signed_in()),
                Err(e) => log::warn!("class alerts: {e}"),
            }
        }
    });
    let actions = rsx! {
        Button {
            icon: IconName::Bell,
            aria_label: "Class alerts",
            variant: ButtonVariant::Ghost,
            onclick: move |_| alerts_open.set(true),
        }
        Button {
            icon: IconName::Settings,
            aria_label: "Your lab batch",
            variant: ButtonVariant::Ghost,
            onclick: move |_| batch_open.set(true),
        }
    };
    let groups = split_groups(state);
    let sheet_service = service.clone();
    rsx! {
        Screen {
            header: rsx! { TopBar { title: "Timetable", actions } },
            refreshing,
            on_refresh: move |()| {
                if !refreshing {
                    let service = service.clone();
                    spawn(async move { state.refresh(service).await });
                }
            },
            TimetableBody {}
            if alerts_open() {
                ClassAlertsSheet {
                    alerts: alerts(),
                    courses: class_alerts::course_choices(&alert_week(state)),
                    on_save: store_alerts,
                    on_close: move |()| alerts_open.set(false),
                }
            }
            if batch_open() {
                BatchSheet {
                    groups,
                    on_pick: move |(group, code): (SplitChoice, String)| {
                        let picks = with_pick(&state.edits.peek().lab_days, &group, &code);
                        state.set_lab_days(&sheet_service, picks);
                    },
                    on_close: move |()| batch_open.set(false),
                }
            }
        }
    }
}

/// The weekly timetable as each teaching day runs it, without the academic
/// calendar: what class alerts are set against (empty before it loads).
fn alert_week(
    state: crate::features::timetable::state::TimetableState,
) -> Vec<(Weekday, Vec<ResolvedSlot>)> {
    let load = state.load.read();
    let LoadState::Ready { data, .. } = &*load else {
        return Vec::new();
    };
    let bell = state.bell.read();
    let edits = state.edits.read();
    TEACHING_DAYS
        .iter()
        .map(|&day| {
            (
                day,
                resolve_day(&bell, day, &data.entries, &data.courses, &edits),
            )
        })
        .collect()
}

/// Opens the lab-batch sheet from anywhere on the screen.
#[derive(Clone, Copy)]
struct BatchOpen(Signal<bool>);

/// Split-batch groups of the loaded timetable (empty before it loads).
fn split_groups(state: crate::features::timetable::state::TimetableState) -> Vec<SplitChoice> {
    match &*state.load.read() {
        LoadState::Ready { data, .. } => {
            split_choices(&data.entries, &data.courses, &state.edits.read().lab_days)
        }
        _ => Vec::new(),
    }
}

#[component]
fn TimetableBody() -> Element {
    let state = use_timetable_state();
    let service = use_context::<TimetableService>();
    let retry = move |_| {
        let service = service.clone();
        spawn(async move { state.refresh(service).await });
    };
    let load = state.load.read().clone();
    match load {
        LoadState::Loading => rsx! { TimetableLoading {} },
        LoadState::Empty => rsx! {
            TimetableEmpty { on_retry: retry }
        },
        LoadState::Failed(error) => rsx! {
            TimetableFailed { error, on_retry: retry }
        },
        LoadState::Ready {
            data, last_error, ..
        } => rsx! {
            if let Some(error) = last_error {
                StaleBanner { error, fetched_at: data.fetched_at }
            }
            TimetableHeader {
                view: *state.view.read(),
                on_view: move |mode| state.set_view(mode),
            }
            if *state.view.read() == ViewMode::Friends {
                crate::features::friends::FriendsTab {}
            } else {
                DayContent {}
            }
        },
    }
}

fn current_weekday(today: LocalDate, week_start: LocalDate) -> Option<Weekday> {
    // "Today" only marks a tab when the displayed week contains it.
    (0..6)
        .any(|i| add_days(week_start, i) == today)
        .then(|| weekday_of(today))
}

#[component]
fn DayContent() -> Element {
    let state = use_timetable_state();
    let week = use_week_schedule(state);
    let status = use_now_status(state);
    // Friends' weeks for "free too" on free rows: saved timetables only,
    // rebuilt when the shown week changes (not on every tab switch).
    let friends = use_memo(move || -> Vec<FriendWeek> {
        let bell = state.bell.read();
        let calendar = state.calendar.read();
        let week_start = *state.week_start.read();
        let none = crate::features::timetable::model::UserEdits::default();
        crate::features::friends::store::load()
            .iter()
            .map(|f| {
                let tt = crate::features::friends::logic::to_timetable(f);
                let mut week = crate::features::timetable::logic::build_week(
                    &bell, &tt, &none, &calendar, week_start,
                );
                week.owner = crate::features::timetable::model::Owner::Friend {
                    reg_no: f.reg_no.clone(),
                };
                (f.nickname.clone(), week)
            })
            .collect()
    });
    let now = *state.now.read();
    let selected = *state.selected_day.read();
    let day: Option<DaySchedule> = week
        .read()
        .as_ref()
        .and_then(|w| w.days.iter().find(|d| d.weekday == selected).cloned());
    let today_tab = current_weekday(now.date, *state.week_start.read());
    let mut batch_open = use_context::<BatchOpen>().0;
    let needs_batch = split_groups(state)
        .iter()
        .any(|g| g.picked_first_day.is_none());
    rsx! {
        if let Some(status) = status.read().clone() {
            NowBanner { status, upcoming: None }
        }
        DayTabs {
            selected,
            today: today_tab,
            on_select: move |d| state.select_day(d),
        }
        if needs_batch {
            Card { variant: CardVariant::Tinted, onclick: move |_| batch_open.set(true),
                Stack { gap: Space::Xs,
                    Text { variant: TextVariant::Heading, "Pick your lab batch" }
                    Text { variant: TextVariant::Caption,
                        "Some lab slots list two labs. Tell us which one you have first so the right lab shows each day."
                    }
                }
            }
        }
        if let Some(day) = day {
            DayView { day, now, friends: friends() }
        }
        // The "Pick your lab days" card returns with the lab-days sheet; a
        // button with nowhere to go would just stay on screen.
    }
}
