//! Developer sheet: simulated location (teleport, route replay) and demo
//! friends, for trying the map away from campus. Simulated fixes stay on the
//! device unless "Share with friends" is on (for testing friends' view).

use dioxus::prelude::*;

use crate::features::campus_map::sim::{ROUTES, SPEEDS};
use crate::ui::primitives::{
    Button, ButtonVariant, Sheet, Stack, Switch, TabItem, Tabs, TabsVariant, Text, TextVariant,
};
use crate::ui::theme::Space;

/// Marker file: Settings → Developer tools turned the simulator on (release
/// builds hide it otherwise; debug builds always show it).
const ENABLED_FILE: &str = "dev-simulator";

/// Whether the map shows "Location simulator".
pub fn simulator_enabled() -> bool {
    // Never in the official app, even if it was switched on in a dev build.
    crate::core::channel::DEVELOPER_TOOLS
        && (cfg!(debug_assertions)
            || crate::ui::theme::prefs::data_dir().is_some_and(|d| d.join(ENABLED_FILE).exists()))
}

/// Turns the map's simulator entry on or off (Settings → Developer tools).
pub fn set_simulator_enabled(on: bool) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        return;
    };
    let path = dir.join(ENABLED_FILE);
    let result = if on {
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, b"1"))
    } else if path.exists() {
        std::fs::remove_file(&path)
    } else {
        Ok(())
    };
    if let Err(e) = result {
        log::warn!("map: could not save the simulator switch: {e}");
    }
}

/// Desktop: a click places you. Phone: a tap pans, so it is a long-press.
pub const PLACE_TIP: &str = if cfg!(any(target_os = "android", target_os = "ios")) {
    "Long-press the map to put yourself there."
} else {
    "Click the map to put yourself there."
};

#[component]
pub fn SimSheet(
    open: bool,
    on_close: EventHandler<()>,
    sim_on: bool,
    on_source: EventHandler<bool>,
    /// `(zone id, name)` teleport targets.
    targets: Vec<(String, String)>,
    on_teleport: EventHandler<String>,
    route_ix: usize,
    on_route: EventHandler<usize>,
    speed: u32,
    on_speed: EventHandler<u32>,
    playing: bool,
    on_toggle_play: EventHandler<()>,
    on_stop: EventHandler<()>,
    /// Replay progress / route length line.
    progress: String,
    demo_on: bool,
    on_demo: EventHandler<()>,
    /// Friends see the simulated position too.
    share_sim: bool,
    on_share_sim: EventHandler<bool>,
) -> Element {
    let source_items = vec![
        TabItem {
            key: "gps".into(),
            label: "Real GPS".into(),
        },
        TabItem {
            key: "sim".into(),
            label: "Simulated".into(),
        },
    ];
    let speed_items = SPEEDS
        .iter()
        .map(|s| TabItem {
            key: s.to_string(),
            label: format!("{s}×"),
        })
        .collect::<Vec<_>>();

    rsx! {
        Sheet { open, on_close, title: "Location simulator",
            Stack { gap: Space::Lg,
                Stack { gap: Space::Sm,
                    Tabs {
                        items: source_items,
                        selected: if sim_on { "sim" } else { "gps" },
                        variant: TabsVariant::Pill,
                        equal_width: true,
                        onchange: move |k: String| on_source.call(k == "sim"),
                    }
                    Text { variant: TextVariant::Caption,
                        "{PLACE_TIP} Simulated positions stay on this phone unless you share them below."
                    }
                    Switch {
                        checked: share_sim,
                        label: "Share simulated position with friends",
                        disabled: !sim_on,
                        onchange: move |on| on_share_sim.call(on),
                    }
                    if share_sim && sim_on {
                        Text { variant: TextVariant::Caption,
                            "Friends see the place you set here, as if you were there. Turn it off when you're done testing."
                        }
                    }
                }
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Label, "Teleport to" }
                    select {
                        class: "cm-select",
                        value: "",
                        onchange: move |e: Event<FormData>| {
                            let v = e.value();
                            if !v.is_empty() {
                                on_teleport.call(v);
                            }
                        },
                        option { value: "", "Choose a place…" }
                        for (id , name) in targets {
                            option { key: "{id}", value: "{id}", "{name}" }
                        }
                    }
                }
                Stack { gap: Space::Sm,
                    Text { variant: TextVariant::Label, "Walk a route" }
                    select {
                        class: "cm-select",
                        value: "{route_ix}",
                        onchange: move |e: Event<FormData>| {
                            if let Ok(ix) = e.value().parse::<usize>() {
                                if ix < ROUTES.len() {
                                    on_route.call(ix);
                                }
                            }
                        },
                        for (i , r) in ROUTES.iter().enumerate() {
                            option { key: "{i}", value: "{i}", "{r.name}" }
                        }
                    }
                    Tabs {
                        items: speed_items,
                        selected: speed.to_string(),
                        variant: TabsVariant::Pill,
                        equal_width: true,
                        onchange: move |k: String| {
                            if let Ok(s) = k.parse::<u32>() {
                                on_speed.call(s);
                            }
                        },
                    }
                    div { class: "cm-sim-row",
                        Button {
                            label: if playing { "Pause" } else { "Play route" },
                            full_width: true,
                            onclick: move |_| on_toggle_play.call(()),
                        }
                        Button {
                            label: "Stop",
                            variant: ButtonVariant::Secondary,
                            onclick: move |_| on_stop.call(()),
                        }
                    }
                    Text { variant: TextVariant::Caption, "{progress}" }
                }
                Button {
                    label: if demo_on { "Hide demo friends" } else { "Show demo friends" },
                    variant: ButtonVariant::Secondary,
                    full_width: true,
                    onclick: move |_| on_demo.call(()),
                }
            }
        }
    }
}
