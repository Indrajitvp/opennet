//! Root timetable screen: provides state, picks the body for the current
//! load state and view mode.
//!
//! Top-bar actions: "Day order" (correct the selected date), "Class alerts"
//! (the alerts sheet) and "Your lab batch" (the split-batch sheet). Tapping
//! a class opens its note; a free hour, the slot editor. (No week grid: the
//! Timetable tab is Day | Friends by design.)

use dioxus::prelude::*;

use super::alerts_sheet::ClassAlertsSheet;
use super::batch_sheet::BatchSheet;
use super::course_note_sheet::CourseNoteSheet;
use super::day_note::{weekday_name, DayOrderNote};
use super::day_order_sheet::DayOrderSheet;
use super::day_tabs::DayTabs;
use super::day_view::{DayView, FriendWeek};
use super::header::TimetableHeader;
use super::now_banner::NowBanner;
use super::slot_editor_sheet::SlotEditorSheet;
use super::states::{StaleBanner, TimetableEmpty, TimetableFailed, TimetableLoading};
use crate::background::class_alerts::{self, ClassAlert, ClassAlerts};
use crate::background::prefs;
use crate::features::account::use_account;
use crate::features::auth::use_auth;
use crate::features::semester_status::{self as semester_status, SemesterNotice, Subject};
use crate::features::timetable::logic::{
    add_days, day_order_for, format_range, resolve_day, split_choices, weekday_of, with_pick,
    SplitChoice,
};
use crate::features::timetable::model::{
    DayOrder, DaySchedule, LocalDate, PeriodNo, ResolvedSlot, SlotKind, SlotOverrideKind, ViewMode,
    Weekday, TEACHING_DAYS,
};
use crate::features::timetable::service::{TimetableError, TimetableService};
use crate::features::timetable::state::{
    use_now_status, use_timetable_provider, use_timetable_state, use_week_schedule, LoadState,
    OpenSheet, TimetableState,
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

/// Timetable tab. Layout: top bar (day order, class alerts, lab batch),
/// Day/Friends switch, now banner, day tabs, day-order note, day card.
/// Tapping a class opens its note (and "Change this class"); tapping a free
/// hour opens the slot editor.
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
            icon: IconName::Calendar,
            aria_label: "Day order",
            variant: ButtonVariant::Ghost,
            onclick: move |_| {
                let date = selected_date(state);
                state.open_sheet(Some(OpenSheet::DayOrder { date }));
            },
        }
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
            EditSheets {}
        }
    }
}

/// The date of the selected tab in the displayed week.
fn selected_date(state: TimetableState) -> LocalDate {
    let start = *state.week_start.peek();
    let index = TEACHING_DAYS
        .iter()
        .position(|d| *d == *state.selected_day.peek())
        .unwrap_or(0);
    add_days(start, index as i32)
}

/// "Every Wednesday · 10:00–10:50" for periods `from..=to` of `day`'s order.
fn slot_label(state: TimetableState, day: Weekday, from: PeriodNo, to: PeriodNo) -> String {
    let bell = state.bell.read();
    let start = bell.periods.iter().find(|p| p.no == from).map(|p| p.start);
    let end = bell.periods.iter().find(|p| p.no == to).map(|p| p.end);
    match (start, end) {
        (Some(s), Some(e)) => format!("Every {} · {}", weekday_name(day), format_range(s, e)),
        _ => format!("Every {}, hour {}", weekday_name(day), from.0),
    }
}

/// The day-order, class-note and slot sheets (`TimetableState::sheet`).
#[component]
fn EditSheets() -> Element {
    let state = use_timetable_state();
    let service = use_context::<TimetableService>();
    let toast = use_toast();
    let close = move |()| state.open_sheet(None);
    let Some(sheet) = state.sheet.read().clone() else {
        return rsx! {};
    };
    match sheet {
        OpenSheet::DayOrder { date } => {
            let edits = state.edits.read();
            let edited = edits.day_orders.iter().any(|d| d.date == date);
            let current = day_order_for(date, &edits.day_orders, &state.calendar.read());
            drop(edits);
            rsx! {
                DayOrderSheet {
                    date,
                    current,
                    edited,
                    on_save: move |order: Option<DayOrder>| {
                        state.set_day_order(&service, date, order);
                        state.open_sheet(None);
                        toast.show("Day order saved", Tone::Success);
                    },
                    on_close: close,
                }
            }
        }
        OpenSheet::CourseNote { course_code, slot } => {
            let (day, from, to) = slot;
            let load = state.load.read();
            let LoadState::Ready { data, .. } = &*load else {
                return rsx! {};
            };
            let name = data
                .courses
                .iter()
                .find(|c| c.code == course_code)
                .map_or_else(|| course_code.clone(), |c| c.name.clone());
            drop(load);
            let initial = state
                .edits
                .read()
                .course_notes
                .get(&course_code)
                .cloned()
                .unwrap_or_default();
            let code = course_code.clone();
            rsx! {
                CourseNoteSheet {
                    course_code,
                    course_name: name,
                    slot_label: slot_label(state, day, from, to),
                    initial,
                    on_save: move |note: String| {
                        state.set_course_note(&service, code.clone(), note);
                        state.open_sheet(None);
                        toast.show("Note saved", Tone::Success);
                    },
                    on_change_slot: move |()| {
                        state.open_sheet(Some(OpenSheet::SlotEditor { day, from, to }));
                    },
                    on_close: close,
                }
            }
        }
        OpenSheet::SlotEditor { day, from, to } => {
            let load = state.load.read();
            let LoadState::Ready { data, .. } = &*load else {
                return rsx! {};
            };
            let courses = data.courses.clone();
            let slots = resolve_day(
                &state.bell.read(),
                day,
                &data.entries,
                &data.courses,
                &state.edits.read(),
            );
            drop(load);
            let showing = slots
                .iter()
                .find(|s| s.period.no == from)
                .and_then(|s| match &s.kind {
                    SlotKind::Class(c) => Some(c.course.code.clone()),
                    _ => None,
                });
            let current = state
                .edits
                .read()
                .slot_overrides
                .iter()
                .find(|o| o.day == day && o.period == from)
                .map(|o| o.kind.clone());
            rsx! {
                SlotEditorSheet {
                    slot_label: slot_label(state, day, from, to),
                    courses,
                    showing,
                    current,
                    on_save: move |kind: Option<SlotOverrideKind>| {
                        for p in from.0..=to.0 {
                            state.set_slot_override(&service, day, PeriodNo(p), kind.clone());
                        }
                        state.open_sheet(None);
                        toast.show("Timetable updated", Tone::Success);
                    },
                    on_close: close,
                }
            }
        }
    }
}

/// The weekly timetable as each teaching day runs it, without the academic
/// calendar: what class alerts are set against (empty before it loads).
fn alert_week(state: TimetableState) -> Vec<(Weekday, Vec<ResolvedSlot>)> {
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
fn split_groups(state: TimetableState) -> Vec<SplitChoice> {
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
    let check_service = service.clone();
    let retry = move |_| {
        let service = service.clone();
        spawn(async move { state.refresh(service).await });
    };
    // Changeover notice, recomputed only when the loaded timetable changes.
    let auth = use_auth();
    let notice = use_memo(move || {
        let codes: Vec<String> = match &*state.load.read() {
            LoadState::Ready { data, .. } => data.courses.iter().map(|c| c.code.clone()).collect(),
            _ => return None,
        };
        finished_note(&auth.kit()?, &codes)
    });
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
            if let Some(message) = notice() {
                SemesterNotice {
                    message,
                    on_check: move |()| {
                        let service = check_service.clone();
                        spawn(async move { state.refresh(service).await });
                    },
                }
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

/// "Timetable not updated for semester N" while the saved timetable's
/// courses are mostly the finished semester's.
fn finished_note(kit: &sastrakit::Sastrakit, timetable_codes: &[String]) -> Option<String> {
    use semester_status::logic::{notice, timetable_is_old};
    use semester_status::service::{course_codes, newer_course_codes, status, today};
    let today = today();
    let st = status(kit, today);
    let finished = st.finished?;
    timetable_is_old(
        timetable_codes,
        &course_codes(kit, finished),
        &newer_course_codes(kit, finished),
    )
    .then(|| notice(Subject::Timetable, finished, st.next, today))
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
    let edited_order = day.as_ref().is_some_and(|d| {
        state
            .edits
            .read()
            .day_orders
            .iter()
            .any(|o| o.date == d.date)
    });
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
            DayOrderNote {
                weekday: day.weekday,
                date: day.date,
                order: day.order.clone(),
                edited: edited_order,
                on_edit: move |date| state.open_sheet(Some(OpenSheet::DayOrder { date })),
            }
            {
                // Slots belong to the weekday whose order this date runs.
                let order_day = match day.order {
                    DayOrder::Follows(wd) => wd,
                    _ => day.weekday,
                };
                let date = day.date;
                let slots = day.slots.clone();
                rsx! {
                    DayView {
                        day,
                        now,
                        friends: friends(),
                        on_edit: move |(from, to): (PeriodNo, PeriodNo)| {
                            let class = slots.iter().find(|s| s.period.no == from).and_then(|s| match &s.kind {
                                SlotKind::Class(c) => Some(c.course.code.clone()),
                                _ => None,
                            });
                            let sheet = match class {
                                Some(course_code) => OpenSheet::CourseNote {
                                    course_code,
                                    slot: (order_day, from, to),
                                },
                                None => OpenSheet::SlotEditor { day: order_day, from, to },
                            };
                            state.open_sheet(Some(sheet));
                        },
                        on_day_order: move |()| state.open_sheet(Some(OpenSheet::DayOrder { date })),
                    }
                }
            }
        }
        // The "Pick your lab days" card returns with the lab-days sheet; a
        // button with nowhere to go would just stay on screen.
    }
}
