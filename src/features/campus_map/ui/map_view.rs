//! The Map tab: an offline `MapLibre` map in a rounded card, the zone you are
//! in (worked out on-device in Rust) and friends' zones from
//! Supabase. Only your zone id is ever shared, never coordinates.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine as _;
use dioxus::prelude::*;
use serde::Deserialize;

use super::building_card::{self, PlaceInfo};
use super::places::{fmt_km, Whereabouts};
use super::sim_sheet::{SimSheet, PLACE_TIP};
use crate::features::account::use_account;
use crate::features::campus_map::grid::{GridTracker, GridUpdate, SharedPlace, Spot};
use crate::features::campus_map::presence::{self, FriendPresence, PresenceError};
use crate::features::campus_map::sim::{self, Replay, ROUTES, SPEEDS, TICK_S};
use crate::features::campus_map::tracker::{Fix, TrackerConfig, Update, ZoneTracker};
use crate::features::campus_map::zones::{Match, ZoneIndex};
use crate::ui::layout::{Route, Screen, TopBar};
use crate::ui::primitives::{
    Badge, Button, ButtonSize, ButtonVariant, Card, IconName, ListRow, Section, Stack, Text,
    TextVariant,
};
use crate::ui::theme::{Space, Tone};

const MAPLIBRE_JS: &str = include_str!("../../../../assets/map/vendor/maplibre-gl.js");
const MAPLIBRE_CSS: &str = include_str!("../../../../assets/map/vendor/maplibre-gl.css");
const THREE_JS: &str = concat!(
    include_str!("../../../../assets/map/vendor/three.iife.js"),
    "\nwindow.THREE = THREE;"
);
const BUILDINGS_JS: &str = include_str!("../../../../assets/map/buildings3d.js");
const MAP_JS: &str = include_str!("../../../../assets/map/map.js");
pub(super) const CAMPUS_GEOJSON: &str = include_str!(concat!(env!("OUT_DIR"), "/campus.geojson"));
/// Latin glyphs for map labels (`MapLibre` needs SDF glyph PBFs; there is no font server offline).
const LABEL_GLYPHS: &[u8] =
    include_bytes!("../../../../assets/map/vendor/fonts/Noto-Sans-Medium-0-255.pbf");

/// In simulated mode a desktop click places you; on a phone a tap must pan the
/// map, so placing yourself is a long-press there instead.
const SIMULATE_TAPS: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// Screen-local styles. Colours come from the theme variables only.
const CSS: &str = "\
.cm-card{position:relative;height:min(58vh,560px);min-height:320px;border-radius:var(--radius-md);overflow:hidden;background:var(--c-surface);isolation:isolate}\
#campus-map{position:absolute;inset:0;touch-action:none}\
.cm-fabs{position:absolute;right:var(--space-md);bottom:var(--space-md);display:flex;flex-direction:column;gap:var(--space-sm);z-index:2}\
.cm-fab{width:48px;height:48px;border-radius:var(--radius-full);background:var(--c-surface);color:var(--c-text);display:flex;align-items:center;justify-content:center;box-shadow:var(--shadow-low)}\
.cm-fab--on{background:var(--c-primary);color:var(--c-on-primary)}\
.cm-fab svg,.cm-pill__close svg{width:22px;height:22px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}\
.cm-pill{position:absolute;left:var(--space-md);right:var(--space-md);top:var(--space-md);z-index:2;display:flex;flex-wrap:wrap;align-items:flex-start;gap:var(--space-xs) var(--space-sm);min-height:52px;padding:var(--space-sm) var(--space-xs) var(--space-sm) var(--space-lg);border-radius:var(--radius-lg);background:var(--c-surface);box-shadow:var(--shadow-low)}\
.cm-pill__text{flex:1;min-width:0;display:flex;flex-direction:column;line-height:1.25}\
.cm-pill__name{font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}\
.cm-pill__sub{font-size:var(--fs-sm);color:var(--c-text-secondary)}\
.cm-pill__about{margin-top:var(--space-xs);font-size:var(--fs-sm);color:var(--c-text);display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}\
.cm-tour{flex-basis:100%;display:flex;flex-wrap:wrap;align-items:center;gap:var(--space-xs);padding-right:var(--space-md)}\
.cm-tour__count{flex:1;min-width:48px;font-size:var(--fs-sm);font-weight:700;color:var(--c-text-secondary)}\
.cm-pill__close{width:44px;height:44px;flex:none;border-radius:var(--radius-full);display:flex;align-items:center;justify-content:center;color:var(--c-text-secondary)}\
.cm-sim-badge{position:absolute;left:var(--space-md);bottom:var(--space-md);z-index:2}\
.cm-status{padding:0 var(--space-xs)}\
.cm-select{width:100%;height:48px;padding:0 var(--space-md);border-radius:var(--radius-md);border:1px solid var(--c-border);background:var(--c-surface);color:var(--c-text)}\
.cm-sim-row{display:flex;gap:var(--space-sm)}";

/// Fake friends so the friends UI can be tried without the backend:
/// (name, zone name).
const DEMO_FRIENDS: &[(&str, &str)] = &[
    ("Arun Kumar", "SOC"),
    ("Divya S", "New Krishna Canteen (KC)"),
    ("Karthik R", "New Krishna Canteen (KC)"),
    ("Meena V", "New Canopy"),
];

/// `MapLibre` is ~1 MB; evaluate it once per `WebView`, not on every tab switch.
static MAPLIBRE_LOADED: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum JsMsg {
    Ready,
    Fix {
        lat: f64,
        lon: f64,
        accuracy: f64,
        #[serde(default)]
        simulated: bool,
    },
    Select {
        id: Option<String>,
        name: Option<String>,
        /// Map-data class (`academic`, `food`, ...), floors and height.
        class: Option<String>,
        levels: Option<f64>,
        height: Option<f64>,
        about: Option<String>,
    },
    /// The guided tour: how many stops there are, which one is showing, or its end.
    Tour {
        state: TourState,
        #[serde(default)]
        index: usize,
        #[serde(default)]
        total: usize,
    },
    Error {
        message: String,
    },
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum TourState {
    /// The map has landmarks to visit (`total` of them).
    Available,
    /// Showing stop `index` (0-based) of `total`.
    Step,
    /// The tour is over.
    End,
}

/// Hand a simulated fix to the `WebView`: it draws the dot, moves the camera
/// (`"fly"`, `"follow"` or `"none"`) and reports it back as a `fix` message with
/// `simulated: true`, so it takes the same path as a real one.
fn emit_sim_fix(fix: Fix, camera: &str) {
    map_call(&format!(
        "simFix({}, {}, {}, \"{camera}\")",
        fix.lat, fix.lon, fix.accuracy_m
    ));
}

/// Calls `window.opennetMap.<call>` if the map script is loaded.
fn map_call(call: &str) {
    document::eval(&format!("window.opennetMap && window.opennetMap.{call}"));
}

/// Replays are seeded per route so a run is reproducible.
fn route_seed(ix: usize) -> u64 {
    0x5A57_0000 + ix as u64
}

/// `m:ss` for replay progress.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // non-negative, minutes-scale
fn fmt_clock(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The Map tab root.
#[component]
pub fn CampusMap() -> Element {
    let account = use_account();
    let index = use_hook(|| {
        Rc::new(ZoneIndex::from_geojson(CAMPUS_GEOJSON).expect("bundled campus.geojson is valid"))
    });

    // Where you are.
    let mut whereabouts = use_signal(|| Whereabouts::Locating);
    let mut status = use_signal(|| "Loading map…".to_string());
    // Set once the map script reports ready (re-sends friend markers).
    let mut map_ready = use_signal(|| false);
    let mut tracker = use_signal(|| ZoneTracker::new(TrackerConfig::default()));
    // Zone last confirmed from real GPS (what friends may see).
    let mut real_zone = use_signal(|| None::<Option<String>>);
    // Testing: friends see the simulated position too (off by default).
    let mut share_sim = use_signal(|| false);
    // What friends see: the 30 m grid square, sent only when it changes.
    let mut grid = use_signal(GridTracker::default);
    // Last usable fix, so turning on "share simulated" can share it at once.
    let mut last_fix = use_signal(|| None::<(f64, f64, f64)>);
    // Tapped place on the map (or the tour's current stop), for the info card.
    let mut selected = use_signal(|| None::<PlaceInfo>);
    // Guided tour: how many landmark stops the map has, and the one showing.
    let mut tour_total = use_signal(|| 0usize);
    let mut tour_pos = use_signal(|| None::<usize>);

    // Friends.
    let mut friends = use_signal(Vec::<FriendPresence>::new);
    let mut friends_error = use_signal(|| None::<PresenceError>);
    let mut friends_loaded = use_signal(|| false);
    let mut demo_on = use_signal(|| false);
    let mut refreshing = use_signal(|| false);

    // Developer simulator.
    let mut sim_on = use_signal(|| false);
    let mut sim_sheet = use_signal(|| false);
    let mut route_ix = use_signal(|| 0usize);
    let mut speed = use_signal(|| SPEEDS[0]);
    let mut playing = use_signal(|| false);
    let mut replay = use_signal(|| None::<Replay>);

    // Share a confirmed real-GPS zone with friends (no-op when signed out).
    let share = move |zone: Option<String>| {
        spawn(async move {
            match presence::set_my_zone(account, zone.as_deref()).await {
                Ok(()) | Err(PresenceError::SignedOut | PresenceError::NotConfigured) => {}
                Err(e) => log::warn!("map: could not share zone: {}", e.message()),
            }
        });
    };

    // Map bridge: load MapLibre + our script, then handle its messages.
    let idx = index.clone();
    use_future(move || {
        let idx = idx.clone();
        async move {
            // Evals run in order in the WebView, so this one need not be awaited
            // (awaiting it is racy: a fast script reports `EvalError::Finished`).
            if !MAPLIBRE_LOADED.swap(true, Ordering::SeqCst) {
                document::eval(MAPLIBRE_JS);
                document::eval(THREE_JS);
                document::eval(BUILDINGS_JS);
            }
            let opts = serde_json::json!({
                "glyphs": base64::engine::general_purpose::STANDARD.encode(LABEL_GLYPHS),
                "simulateTaps": SIMULATE_TAPS,
                "buildings3d": true,
            });
            // Dev builds may draw a live map from a URL (Developer tools).
            let live = crate::features::campus_map::live::url();
            let mut ev = document::eval(&crate::features::campus_map::live::map_script(
                live.as_deref(),
                MAP_JS,
                CAMPUS_GEOJSON,
                &opts.to_string(),
            ));
            loop {
                let raw = match ev.recv::<serde_json::Value>().await {
                    Ok(v) => v,
                    Err(e) => {
                        status.set(format!("Map stopped: {e}"));
                        return;
                    }
                };
                // Unknown message kinds (a newer map script) are ignored.
                let Ok(msg) = serde_json::from_value::<JsMsg>(raw) else {
                    continue;
                };
                match msg {
                    JsMsg::Ready => {
                        map_ready.set(true);
                        if !*sim_on.peek() {
                            status.set("Waiting for GPS…".into());
                        }
                    }
                    JsMsg::Error { message } => status.set(message),
                    JsMsg::Select {
                        id,
                        name,
                        class,
                        levels,
                        height,
                        about,
                    } => {
                        let place = id.zip(name).map(|(id, name)| {
                            let zone = idx.get(&id);
                            PlaceInfo {
                                zone_kind: zone.map_or_else(String::new, |z| z.kind.clone()),
                                area_m2: zone.map(|z| z.area_m2),
                                at: zone.map(|z| sim::representative_point(&idx, z)),
                                name,
                                class,
                                levels,
                                height,
                                about,
                            }
                        });
                        selected.set(place);
                    }
                    JsMsg::Tour {
                        state,
                        index,
                        total,
                    } => match state {
                        TourState::Available => tour_total.set(total),
                        TourState::Step => {
                            tour_total.set(total);
                            tour_pos.set(Some(index));
                        }
                        TourState::End => tour_pos.set(None),
                    },
                    JsMsg::Fix {
                        lat,
                        lon,
                        accuracy,
                        simulated,
                    } => {
                        // A fix still in flight from the source we just left.
                        if simulated != *sim_on.peek() {
                            continue;
                        }
                        let src = if simulated { "Simulated" } else { "GPS" };
                        let snap = crate::features::campus_map::zones::snap_radius(accuracy);
                        let located = idx.locate(lat, lon, snap);
                        let away_km = located
                            .is_none()
                            .then(|| sim::distance_from_campus_m(&idx, lat, lon))
                            .flatten()
                            .map(|m| m / 1000.0);
                        let detail = match (&located, away_km) {
                            (Some(Match::Near(z, d)), _) => format!(" · {d:.0} m from {}", z.name),
                            (None, Some(km)) => format!(" · {} from campus", fmt_km(km)),
                            _ => String::new(),
                        };
                        let fix = Fix {
                            lat,
                            lon,
                            accuracy_m: accuracy,
                        };
                        let update = tracker.write().update(&idx, fix);
                        if update == Update::Rejected {
                            status.set(format!("{src} ±{accuracy:.0} m · too inaccurate, ignored"));
                            continue;
                        }
                        status.set(format!("{src} ±{accuracy:.0} m{detail}"));
                        last_fix.set(Some((lat, lon, accuracy)));
                        // Friends get the grid square, only when it changes.
                        // Simulated positions stay on the phone unless the
                        // tester turned on sharing them.
                        if !simulated || *share_sim.peek() {
                            let on_campus = crate::background::campus::on_campus(lat, lon);
                            if let GridUpdate::Changed(spot) =
                                grid.write().update(lat, lon, accuracy, on_campus)
                            {
                                let code = spot.map(Spot::code);
                                real_zone.set(Some(code.clone()));
                                share(code);
                            }
                        }
                        if let Update::Changed(id) = update {
                            // The campus outline is "on campus", not a place.
                            let name = id
                                .as_deref()
                                .and_then(|id| idx.get(id))
                                .filter(|z| !z.is_campus())
                                .map(|z| z.name.clone());
                            whereabouts.set(match (name, away_km) {
                                (Some(n), _) => Whereabouts::In(n),
                                (None, Some(km)) => Whereabouts::Away(Some(km)),
                                (None, None) => Whereabouts::OnCampus,
                            });
                            let js_id = serde_json::to_string(id.as_deref().unwrap_or_default())
                                .unwrap_or_default();
                            map_call(&format!("highlight({js_id})"));
                        } else if *whereabouts.peek() == Whereabouts::Locating {
                            whereabouts.set(match away_km {
                                Some(km) => Whereabouts::Away(Some(km)),
                                None => Whereabouts::OnCampus,
                            });
                        }
                    }
                }
            }
        }
    });

    // Friends: fetched by the poll below and by the refresh button.
    let fetch_friends = move || async move {
        if !account.signed_in() || *demo_on.peek() {
            return;
        }
        match presence::friends(account).await {
            Ok(list) => {
                friends.set(presence::sorted(list));
                friends_error.set(None);
            }
            Err(e) => friends_error.set(Some(e)),
        }
        friends_loaded.set(true);
    };
    use_future(move || async move {
        loop {
            fetch_friends().await;
            tokio::time::sleep(Duration::from_secs(presence::POLL_SECS)).await;
        }
    });

    // Heartbeat: keep the shared zone fresh (the server forgets it after 30 min).
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(presence::HEARTBEAT_SECS)).await;
            let zone = real_zone.peek().clone();
            if let Some(zone) = zone {
                share(zone);
            }
        }
    });

    // Friend markers on the map follow the list.
    let marker_index = index.clone();
    use_effect(move || {
        if !map_ready() {
            return;
        }
        let now = now_secs();
        let markers: Vec<_> = friends
            .read()
            .iter()
            .filter_map(|f| {
                let code = f.zone_id.as_ref()?;
                let ago = f.updated_at.map(|t| presence::ago(t, now));
                Some(match SharedPlace::from_code(&marker_index, code)? {
                    SharedPlace::Spot { lat, lon, label } => serde_json::json!({
                        "name": f.name, "key": code, "lat": lat, "lon": lon,
                        "label": label, "ago": ago,
                    }),
                    // "On campus" (an older app's campus outline) has no spot
                    // to pin: a marker at the campus centre would mislead.
                    SharedPlace::Zone { id, .. } if marker_index.get(&id)?.is_campus() => {
                        return None
                    }
                    SharedPlace::Zone { id, label } => serde_json::json!({
                        "name": f.name, "key": id, "zone": id, "label": label, "ago": ago,
                    }),
                })
            })
            .collect();
        map_call(&format!(
            "setFriends({})",
            serde_json::Value::Array(markers)
        ));
    });

    // Route replay clock: one fix per tick while playing.
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs_f64(TICK_S)).await;
            if !*playing.peek() {
                continue;
            }
            let dt = TICK_S * f64::from(*speed.peek());
            let fix = replay.write().as_mut().and_then(|r| r.next_fix(dt));
            match fix {
                Some(f) => emit_sim_fix(f, "follow"),
                None => playing.set(false),
            }
        }
    });

    use_drop(|| map_call("stop()"));

    // Switch between real GPS and the simulator, from a clean slate.
    let mut set_source = move |on: bool| {
        if *sim_on.peek() == on {
            return;
        }
        sim_on.set(on);
        if !on {
            // Real GPS takes over; its first fix replaces the shared place.
            share_sim.set(false);
        }
        playing.set(false);
        replay.set(None);
        tracker.set(ZoneTracker::new(TrackerConfig::default()));
        grid.set(GridTracker::default());
        whereabouts.set(Whereabouts::Locating);
        // A fix from the other source must not feed the card's distance.
        last_fix.set(None);
        let src = if on { "sim" } else { "gps" };
        map_call(&format!("setSource(\"{src}\")"));
        map_call("tourStop()");
        map_call("highlight(\"\")");
        selected.set(None);
        status.set(if on {
            format!("Simulated location · {PLACE_TIP}")
        } else {
            "Waiting for GPS…".into()
        });
    };

    let teleport = {
        let idx = index.clone();
        move |id: String| {
            let Some(z) = idx.get(&id) else { return };
            set_source(true);
            playing.set(false);
            replay.set(None);
            // A teleport is a jump, not a walk: accept it without debounce.
            tracker.set(ZoneTracker::new(TrackerConfig::default()));
            emit_sim_fix(sim::teleport_fix(&idx, z), "fly");
        }
    };

    let toggle_play = move |()| {
        if playing() {
            playing.set(false);
            return;
        }
        set_source(true);
        if replay.peek().as_ref().is_none_or(Replay::is_finished) {
            let ix = route_ix();
            let mut r = Replay::new(&ROUTES[ix], route_seed(ix));
            tracker.set(ZoneTracker::new(TrackerConfig::default()));
            if let Some(f) = r.next_fix(TICK_S * f64::from(speed())) {
                emit_sim_fix(f, "fly");
            }
            replay.set(Some(r));
        }
        playing.set(true);
    };

    let toggle_demo = {
        let idx = index.clone();
        move |()| {
            let on = !demo_on();
            demo_on.set(on);
            if !on {
                friends.set(Vec::new());
                return;
            }
            let now = now_secs();
            let demo = DEMO_FRIENDS
                .iter()
                .zip(0_i64..)
                .filter_map(|((name, zone_name), i)| {
                    let z = idx.zones().iter().find(|z| z.name == *zone_name)?;
                    Some(FriendPresence {
                        id: format!("demo-{i}"),
                        name: (*name).into(),
                        avatar_url: None,
                        zone_id: Some(z.id.clone()),
                        updated_at: Some(now - 60 * (i * 4 + 1)),
                        ghost: false,
                    })
                })
                .collect();
            friends.set(demo);
        }
    };

    // Refresh: send your place again and fetch friends' now.
    let refresh = move |_| {
        if *refreshing.peek() {
            return;
        }
        refreshing.set(true);
        let zone = real_zone.peek().clone();
        if let Some(zone) = zone {
            share(zone);
        }
        spawn(async move {
            fetch_friends().await;
            refreshing.set(false);
        });
    };

    let fly_to = move |id: String| {
        let js_id = serde_json::to_string(&id).unwrap_or_default();
        map_call(&format!("flyToZone({js_id})"));
    };

    // ── View ──────────────────────────────────────────────────────────────
    let here = whereabouts();
    let sharing_line = if sim_on() && share_sim() && account.signed_in() {
        "Simulated position · shared with friends"
    } else if sim_on() {
        "Simulated position · not shared"
    } else if account.signed_in() {
        "Shared to about 10 m, never your exact location"
    } else {
        "Sign in with Google to share with friends"
    };
    let me_initial = account
        .user()
        .and_then(|u| u.name.chars().next())
        .map_or_else(|| "Y".to_string(), |c| c.to_uppercase().to_string());
    let selected_zone = selected();
    // The card: wording from the pure helpers, distance from the last fix.
    let card = selected_zone.as_ref().map(|p| {
        let fix = last_fix().map(|(lat, lon, _)| (lat, lon));
        let on_campus =
            fix.is_some_and(|(lat, lon)| crate::background::campus::on_campus(lat, lon));
        building_card::card_lines(p, building_card::distance_to_place(fix, p.at, on_campus))
    });
    let in_selected = selected_zone
        .as_ref()
        .is_some_and(|p| matches!(&here, Whereabouts::In(n) if *n == p.name));
    // (stop index, stop count) while the guided tour runs.
    let tour_step = tour_pos().map(|i| (i, tour_total()));
    let now = now_secs();
    let progress = match replay.read().as_ref() {
        Some(r) if r.is_finished() => format!("Finished · {}", fmt_clock(r.total_s())),
        Some(r) => format!(
            "{} / {} · {}×{}",
            fmt_clock(r.elapsed_s()),
            fmt_clock(r.total_s()),
            speed(),
            if playing() { "" } else { " · paused" }
        ),
        None => {
            let r = Replay::new(&ROUTES[route_ix()], 0);
            format!(
                "{:.1} km · ~{} at walking pace",
                r.length_m() / 1000.0,
                fmt_clock(r.total_s())
            )
        }
    };
    let targets: Vec<(String, String)> = sim::teleport_zones(&index)
        .into_iter()
        .map(|z| (z.id.clone(), z.name.clone()))
        .collect();

    let friend_list = friends.read().clone();
    let friend_rows = friend_list.into_iter().map(|f| {
        let place = f
            .zone_id
            .as_deref()
            .and_then(|code| SharedPlace::from_code(&index, code));
        let subtitle = match (place.as_ref().map(SharedPlace::label), f.updated_at) {
            (Some(p), Some(t)) => format!("{p} · {}", presence::ago(t, now)),
            (Some(p), None) => p.to_owned(),
            (None, _) => presence::no_place_label(&f).to_owned(),
        };
        let zone = place;
        rsx! {
            ListRow {
                key: "{f.id}",
                title: f.name.clone(),
                subtitle,
                initial: presence::initial(&f.name),
                chevron: zone.is_some(),
                onclick: move |_| match zone.clone() {
                    Some(SharedPlace::Spot { lat, lon, .. }) => {
                        map_call(&format!("flyToPoint({lat}, {lon})"));
                    }
                    Some(SharedPlace::Zone { id, .. }) => fly_to(id),
                    None => {}
                },
            }
        }
    });

    let header = rsx! {
        TopBar {
            title: "Campus map",
            subtitle: here.short(),
            actions: rsx! {
                Button {
                    icon: IconName::Users,
                    aria_label: "Friends",
                    variant: ButtonVariant::Ghost,
                    onclick: move |_| { navigator().push(Route::MapFriends {}); },
                }
                Button {
                    icon: IconName::Refresh,
                    aria_label: "Refresh friends",
                    variant: ButtonVariant::Ghost,
                    loading: refreshing(),
                    onclick: refresh,
                }
            },
        }
    };

    rsx! {
        style { {MAPLIBRE_CSS} }
        style { {CSS} }
        Screen { header,
            Stack { gap: Space::Md,
                div { class: "cm-card",
                    div { id: "campus-map" }
                    if let Some(lines) = card {
                        div { class: "cm-pill",
                            div { class: "cm-pill__text",
                                span { class: "cm-pill__name", "{lines.title}" }
                                span { class: "cm-pill__sub", "{lines.facts}" }
                                span { class: "cm-pill__sub",
                                    if in_selected {
                                        "You are here"
                                    } else {
                                        "{lines.distance}"
                                    }
                                }
                                if let Some(about) = &lines.about {
                                    span { class: "cm-pill__about", "{about}" }
                                }
                            }
                            button {
                                class: "cm-pill__close ui-press",
                                aria_label: if tour_step.is_some() { "Stop the tour" } else { "Clear selection" },
                                onclick: move |_| {
                                    selected.set(None);
                                    map_call("tourStop()");
                                    map_call("highlight(\"\")");
                                },
                                svg { view_box: "0 0 24 24", path { d: IconName::Close.path() } }
                            }
                            if let Some((i, n)) = tour_step {
                                div { class: "cm-tour",
                                    span { class: "cm-tour__count", "Stop {i + 1} of {n}" }
                                    Button {
                                        label: "Previous",
                                        variant: ButtonVariant::Secondary,
                                        size: ButtonSize::Sm,
                                        disabled: i == 0,
                                        onclick: move |_| map_call("tourPrev()"),
                                    }
                                    Button {
                                        label: if i + 1 >= n { "Finish" } else { "Next" },
                                        size: ButtonSize::Sm,
                                        onclick: move |_| {
                                            map_call(if i + 1 >= n { "tourStop()" } else { "tourNext()" });
                                        },
                                    }
                                    Button {
                                        label: "Stop",
                                        variant: ButtonVariant::Ghost,
                                        size: ButtonSize::Sm,
                                        onclick: move |_| map_call("tourStop()"),
                                    }
                                }
                            }
                        }
                    }
                    if sim_on() {
                        div { class: "cm-sim-badge",
                            Badge {
                                label: if share_sim() { "Sharing simulated" } else { "Simulated" },
                                tone: Tone::Warning,
                                solid: true,
                            }
                        }
                    }
                    div { class: "cm-fabs",
                        if tour_total() > 0 && !sim_on() {
                            button {
                                class: if tour_step.is_some() { "cm-fab cm-fab--on ui-press" } else { "cm-fab ui-press" },
                                aria_label: if tour_step.is_some() { "Stop the tour" } else { "Tour the campus" },
                                onclick: move |_| {
                                    map_call(if tour_pos.peek().is_some() { "tourStop()" } else { "tourStart()" });
                                },
                                svg { view_box: "0 0 24 24", path { d: IconName::Flag.path() } }
                            }
                        }
                        button {
                            class: "cm-fab ui-press",
                            aria_label: "Whole campus",
                            onclick: move |_| map_call("resetView()"),
                            svg { view_box: "0 0 24 24", path { d: IconName::Map.path() } }
                        }
                        button {
                            class: "cm-fab cm-fab--on ui-press",
                            aria_label: "My location",
                            onclick: move |_| map_call("recenter()"),
                            svg { view_box: "0 0 24 24", path { d: IconName::Compass.path() } }
                        }
                    }
                }
                div { class: "cm-status",
                    Text { variant: TextVariant::Caption, muted: true, "{status}" }
                }
                Card { padded: false,
                    ListRow {
                        title: here.headline(),
                        subtitle: sharing_line,
                        initial: me_initial,
                        chevron: false,
                        onclick: move |_| map_call("recenter()"),
                    }
                    {friend_rows}
                }
                FriendsFooter {
                    signed_in: account.signed_in() || demo_on(),
                    loaded: friends_loaded() || demo_on(),
                    empty: friends.read().is_empty(),
                    error: friends_error.read().as_ref().map(|e| match e {
                        // A missed poll is not news when there is a list to show.
                        PresenceError::Network(_) if !friends.read().is_empty() => {
                            "Couldn't update just now. Showing the last places friends shared."
                                .to_owned()
                        }
                        e => e.message(),
                    }),
                }
                if super::sim_sheet::simulator_enabled() {
                    Section { title: "Developer",
                        Card { padded: false,
                            ListRow {
                                title: "Location simulator",
                                subtitle: "Teleport, walk routes, demo friends",
                                leading: IconName::Settings,
                                onclick: move |_| sim_sheet.set(true),
                            }
                        }
                    }
                }
            }
            SimSheet {
                open: sim_sheet(),
                on_close: move |()| sim_sheet.set(false),
                sim_on: sim_on(),
                on_source: set_source,
                targets,
                on_teleport: teleport,
                route_ix: route_ix(),
                on_route: move |ix| {
                    playing.set(false);
                    replay.set(None);
                    route_ix.set(ix);
                },
                speed: speed(),
                on_speed: move |s| speed.set(s),
                playing: playing(),
                on_toggle_play: toggle_play,
                on_stop: move |()| {
                    playing.set(false);
                    replay.set(None);
                },
                progress,
                demo_on: demo_on(),
                on_demo: toggle_demo,
                share_sim: share_sim(),
                on_share_sim: move |on: bool| {
                    share_sim.set(on);
                    if on {
                        // Share where the simulator has you now.
                        let fix = *last_fix.peek();
                        if let Some((lat, lon, acc)) = fix {
                            let mut fresh = GridTracker::default();
                            let on_campus = crate::background::campus::on_campus(lat, lon);
                            if let GridUpdate::Changed(spot) = fresh.update(lat, lon, acc, on_campus) {
                                let code = spot.map(Spot::code);
                                real_zone.set(Some(code.clone()));
                                share(code);
                            }
                            grid.set(fresh);
                        }
                    } else if *sim_on.peek() {
                        // Friends stop seeing the fake place at once.
                        real_zone.set(None);
                        share(None);
                    }
                },
            }
        }
    }
}

/// Under the friends card: what to do when there is nothing to show.
#[component]
fn FriendsFooter(signed_in: bool, loaded: bool, empty: bool, error: Option<String>) -> Element {
    if !signed_in {
        return rsx! {
            Card {
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Heading, "See friends on the map" }
                    Text { variant: TextVariant::Caption,
                        "Sign in with Google in Settings, then add friends with an invite code."
                    }
                    Button {
                        label: "Open settings",
                        variant: ButtonVariant::Secondary,
                        full_width: true,
                        onclick: move |_| { navigator().push(Route::Settings {}); },
                    }
                }
            }
        };
    }
    if let Some(message) = error {
        return rsx! {
            Text { variant: TextVariant::Caption, tone: Tone::Warning, "{message}" }
        };
    }
    if loaded && empty {
        return rsx! {
            Card {
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Heading, "No friends yet" }
                    Text { variant: TextVariant::Caption,
                        "Share your invite code. Friends only ever see which building you're in."
                    }
                    Button {
                        label: "Add friends",
                        variant: ButtonVariant::Secondary,
                        full_width: true,
                        onclick: move |_| { navigator().push(Route::MapFriends {}); },
                    }
                }
            }
        };
    }
    rsx! {}
}
