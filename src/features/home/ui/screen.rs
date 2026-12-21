//! Home screen: greeting, mess, attendance, today, CGPA and fee-due tiles
//! and quick links. Cache-first: everything is read synchronously from
//! sastrakit's local store; nothing here waits on the network.

use dioxus::prelude::*;
use sastrakit::Sastrakit;

use crate::features::attendance::logic as att_logic;
use crate::features::attendance::model::{Standing, Target};
use crate::features::attendance::service as att_service;
use crate::features::auth::use_auth;
use crate::features::home::logic;
use crate::features::mess::service::MessService;
use crate::features::mess::use_mess_provider;
use crate::features::timetable::logic::{day_order_for, today_schedule, weekday_of};
use crate::features::timetable::model::{DayOrder, SlotKind};
use crate::features::timetable::service::{local_now, TimetableService};
use crate::ui::layout::{Route, Screen, TopBar};
use crate::ui::primitives::{
    Align, Axis, Button, ButtonVariant, Card, CardVariant, Grid, IconName, ProgressBar,
    SectionHeader, Stack, StatTile, Text, TextVariant,
};
use crate::ui::theme::Space;
use crate::ui::{Banner, LinkGrid, LinkTile, Tone};

/// Home tab root. Pull-to-refresh force-syncs every sastrakit resource, then
/// remounts the content so the cache-first reads re-run.
#[component]
pub fn HomeScreen() -> Element {
    let auth = use_auth();
    let mut refreshing = use_signal(|| false);
    let mut revision = use_signal(|| 0_u32);
    let on_refresh = move |()| {
        if *refreshing.peek() {
            return;
        }
        let Some(kit) = auth.kit() else { return };
        refreshing.set(true);
        spawn(async move {
            let options = crate::features::auth::service::general_sync(&kit, true);
            if let Err(e) = crate::core::sync_worker::sync(&kit, options).await {
                log::warn!("home: pull-to-refresh sync failed: {e}");
            }
            refreshing.set(false);
            revision += 1;
        });
    };
    rsx! {
        for rev in [revision()] {
            HomeContent { key: "{rev}", refreshing: refreshing(), on_refresh }
        }
    }
}

#[component]
fn HomeContent(refreshing: bool, on_refresh: EventHandler<()>) -> Element {
    let auth = use_auth();
    let mut accounts_open = use_signal(|| false);
    let kit = auth.kit();
    // Day scholars have no hostel or mess: those are hidden for them.
    let day_scholar = crate::features::student_details::use_details().is_day_scholar();

    let student = kit.as_ref().and_then(|k| k.profile().ok().flatten());
    let name = student
        .as_ref()
        .and_then(|s| s.name.as_deref())
        .and_then(logic::first_name)
        .unwrap_or_else(|| "Student".to_string());
    let reg = student.as_ref().map(|s| s.reg_number.clone());

    let header = rsx! {
        TopBar {
            title: "Hello, {name}",
            subtitle: reg,
            actions: rsx! {
                Button {
                    icon: IconName::Bell,
                    aria_label: "Updates",
                    variant: ButtonVariant::Ghost,
                    onclick: move |_| { navigator().push(Route::Updates {}); },
                }
                crate::features::auth::ui::ProfileButton { on_open: move |()| accounts_open.set(true) }
            },
        }
    };

    let tiles = vec![
        link("calendar", "Academic calendar", IconName::Calendar),
        if day_scholar {
            link("exams", "Exam schedule", IconName::Clipboard)
        } else {
            link("hostel", "Hostel", IconName::Building)
        },
        link("courses", "Courses", IconName::Book),
        link("marks", "Internal marks", IconName::FileText),
    ];

    rsx! {
        Screen { header, refreshing, on_refresh,
            crate::features::auth::ui::AccountSheet {
                open: accounts_open(),
                on_close: move |()| accounts_open.set(false),
            }
            crate::features::app_update::UpdateBanner {}
            if kit.is_none() {
                Banner {
                    tone: Tone::Warning,
                    message: "Your data isn't available yet. Sign in to see your dashboard.",
                }
            }
            if !day_scholar {
                MessCard {}
            }
            AttendanceCard {}
            TodayTile {}
            StatRow {}
            SectionHeader { title: "Quick links", large: true }
            LinkGrid {
                tiles,
                onselect: move |key: &'static str| {
                    let route = match key {
                        "calendar" => Route::Calendar {},
                        "hostel" => Route::Hostel {},
                        "exams" => Route::Exams {},
                        "courses" => Route::Courses {},
                        _ => Route::Marks {},
                    };
                    navigator().push(route);
                },
            }
        }
    }
}

fn link(key: &'static str, label: &str, icon: IconName) -> LinkTile {
    LinkTile {
        key,
        label: label.to_string(),
        icon,
        count: None,
    }
}

/// Props wrapper: the kit handle doesn't change while home is mounted.
#[derive(Clone)]
struct KitProp(Sastrakit);

impl PartialEq for KitProp {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Mess card: current / next meal from the Supabase
/// menu, tap for the week sheet. Needs a session and the menu server config.
#[component]
fn MessCard() -> Element {
    let kit = use_auth().kit();
    match (kit, MessService::new()) {
        (Some(kit), Ok(service)) => {
            rsx! { MessRoot { kit: KitProp(kit), service: ServiceProp(service) } }
        }
        _ => rsx! {
            Card { variant: CardVariant::Tinted,
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Heading, "Mess menu" }
                    Text { variant: TextVariant::Caption, "Sign in to see today's menu here." }
                }
            }
        },
    }
}

#[derive(Clone)]
struct ServiceProp(MessService);

impl PartialEq for ServiceProp {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[component]
fn MessRoot(kit: KitProp, service: ServiceProp) -> Element {
    let state = use_mess_provider(service.0.clone(), kit.0.clone());
    // A tap on the mess widget asks this card to open the week sheet or the
    // picker, whether the app was already on Home or just started.
    use_future(move || async move {
        use crate::features::mess::widget::{take, wait, Request};
        loop {
            match take() {
                Some(Request::Sheet(date)) => state.open_sheet(date),
                Some(Request::Picker) => {
                    let mut picker = state.picker;
                    picker.set(true);
                }
                None => {}
            }
            wait().await;
        }
    });
    rsx! {
        crate::features::mess::MessCard {}
        crate::features::mess::MessWeekSheet {}
    }
}

fn standing_tone(s: Standing) -> Tone {
    match s {
        Standing::Safe => Tone::Success,
        Standing::Caution => Tone::Warning,
        Standing::Below => Tone::Danger,
    }
}

#[component]
fn AttendanceCard() -> Element {
    let kit = use_auth().kit();
    let rows = kit
        .as_ref()
        .and_then(|k| att_service::read_courses(k).ok())
        .unwrap_or_default();
    let stale = kit
        .as_ref()
        .is_some_and(|k| att_service::portal_status(k).failed);
    let summary = att_logic::summarize_courses(&att_logic::unadjusted_courses(&rows));
    let open = move |_| {
        navigator().push(Route::Attendance {});
    };
    let banner = stale.then(|| {
        rsx! {
            Banner {
                tone: Tone::Warning,
                message: "Attendance couldn't refresh. Showing your last saved data.",
            }
        }
    });
    let Some(pct) = summary.percent else {
        return rsx! {
            {banner}
            Card { onclick: open,
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Heading, "Attendance" }
                    Text { variant: TextVariant::Caption, "No attendance recorded yet. Pull down to refresh." }
                }
            }
        };
    };
    let tone = standing_tone(att_logic::standing(
        summary.present,
        summary.total,
        att_service::load_target(),
    ));
    rsx! {
        {banner}
        Card { onclick: open,
            Stack { gap: Space::Sm,
                Stack { axis: Axis::Horizontal, align: Align::Between,
                    Text { variant: TextVariant::Heading, "Attendance" }
                    Text { variant: TextVariant::Heading, tone, "{att_logic::percent_text(summary.percent)}" }
                }
                ProgressBar { value: pct, tone, label: "Overall attendance" }
                Text { variant: TextVariant::Caption,
                    "{summary.present} present · {summary.absent} absent · {summary.total} total"
                }
            }
        }
    }
}

/// Today tile: "5 classes", "Holiday", "Exam day", "Sunday". Underneath:
/// the next class ("Next: Physics · 11:00 AM"), or the holiday/exam name.
/// A swapped day adds "Mon's order". Read once per visit from the saved
/// calendar and timetable; tap opens the Timetable.
#[component]
fn TodayTile() -> Element {
    let kit = use_auth().kit();
    let tile = use_hook(move || {
        let kit = kit?;
        let service = TimetableService::new(kit);
        let today = local_now().date;
        let edits = service.load_edits();
        let calendar = service.calendar_days();
        let order = day_order_for(today, &edits.day_orders, &calendar);
        let classes = service.cached().map(|tt| {
            let periods: Vec<logic::TodayClass> =
                today_schedule(&service.bell(), &tt, &edits, &calendar, today)
                    .slots
                    .iter()
                    .filter_map(|s| match &s.kind {
                        SlotKind::Class(c) => {
                            Some((s.period.start, s.period.end, c.course.name.clone()))
                        }
                        _ => None,
                    })
                    .collect();
            (periods.len(), logic::merge_blocks(&periods))
        });
        let next = classes
            .as_ref()
            .and_then(|(_, list)| logic::next_class_line(list, local_now().time));
        let count = classes.as_ref().map(|(n, _)| *n);
        Some(match (count, &order) {
            // A teaching day before the timetable was ever loaded: don't say
            // "No classes".
            (None, DayOrder::Follows(_) | DayOrder::Unknown) => (
                "Class day".to_string(),
                Some("Open Timetable to see your classes".to_string()),
            ),
            (n, _) => {
                let (value, day_hint) =
                    logic::today_tile(&order, weekday_of(today), n.unwrap_or(0));
                // "Follows Mon's order" -> "Mon's order · Next: ..." on a swapped day.
                let hint = match (day_hint, next) {
                    (Some(d), Some(n)) => {
                        Some(format!("{} · {n}", d.trim_start_matches("Follows ")))
                    }
                    (d, n) => n.or(d),
                };
                (value, hint)
            }
        })
    });
    let Some((value, hint)) = tile else {
        return rsx! {};
    };
    rsx! {
        StatTile {
            value,
            label: "Today",
            hint,
            icon: IconName::Calendar,
            onclick: move |_| { navigator().push(Route::Timetable {}); },
        }
    }
}

#[component]
fn StatRow() -> Element {
    let kit = use_auth().kit();
    let dash = || "—".to_string();
    let cgpa = kit
        .as_ref()
        .and_then(|k| k.semester_results().ok())
        .and_then(|r| logic::latest_cgpa(&r))
        .unwrap_or_else(dash);
    let fee = kit
        .as_ref()
        .and_then(|k| k.fees().ok())
        .and_then(|f| logic::fee_due_inr(&f))
        .map_or_else(dash, logic::format_inr);
    rsx! {
        Grid { columns: 2,
            StatTile {
                value: cgpa,
                label: "CGPA",
                onclick: move |_| { navigator().push(Route::Grades {}); },
            }
            StatTile {
                value: fee,
                label: "Fee due",
                onclick: move |_| { navigator().push(Route::Fees {}); },
            }
        }
    }
}
