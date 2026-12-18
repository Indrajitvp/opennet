//! CGPA screen: `Screen` + `Tabs` (Overview / Calculator); owns `CgpaState`.

use dioxus::prelude::*;
use sastrakit::Sastrakit;

use super::arrears_notice::ArrearsNotice;
use super::calculator::SgpaCalculator;
use super::grade_distribution::GradeDistributionChart;
use super::hero::CgpaHero;
use super::planner::TargetPlanner;
use super::semester_sheet::SemesterSheet;
use super::semester_timeline::SemesterTimeline;
use super::sgpa_trend::SgpaTrend;
use crate::features::auth::use_auth;
use crate::features::cgpa::model::CgpaSnapshot;
use crate::features::cgpa::service;
use crate::features::cgpa::state::{refresh, use_cgpa_state, CgpaState, CgpaTab};
use crate::ui::layout::{Screen, TopBar};
use crate::ui::primitives::{
    Card, EmptyState, IconName, Skeleton, Stack, TabItem, Tabs, TabsVariant,
};
use crate::ui::theme::{Space, Tone};
use crate::ui::Banner;

const OVERVIEW: &str = "overview";
const CALCULATOR: &str = "calculator";

/// Sastrakit handle as a prop. Handles are replaced only by remounting the router
/// (it is keyed by the active account), so two handles never need comparing.
#[derive(Clone)]
struct Portal(Sastrakit);

impl PartialEq for Portal {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// True when there is nothing to show on the Overview tab.
fn is_empty(snapshot: &CgpaSnapshot) -> bool {
    snapshot.semesters.is_empty() && snapshot.cgpa.is_none()
}

/// Route target for Home's CGPA tile and quick link.
///
/// States: no session (EmptyState), loading (Skeleton while a refresh runs and nothing is
/// stored), empty (EmptyState), failed without cache (EmptyState + Retry), stale cache
/// (content + warning Banner).
#[component]
pub fn CgpaScreen() -> Element {
    let auth = use_auth();
    match auth.kit() {
        Some(kit) => rsx! {
            CgpaContent { portal: Portal(kit) }
        },
        None => rsx! {
            Screen { header: rsx! {
                TopBar { title: "Grades & CGPA", back: true }
            },
                EmptyState {
                    icon: IconName::Award,
                    title: "Sign in to see your grades",
                    message: "Your portal session isn't available.",
                }
            }
        },
    }
}

#[component]
fn CgpaContent(portal: Portal) -> Element {
    let kit = portal.0;
    let state = use_cgpa_state(kit.clone());
    let mut tab = state.tab;
    let mut refreshing = use_signal(|| false);
    let mut failed = use_signal({
        let kit = kit.clone();
        move || service::grades_failed(&kit)
    });

    let mut reload = {
        let kit = kit.clone();
        move || {
            if *refreshing.peek() {
                return;
            }
            refreshing.set(true);
            let kit = kit.clone();
            spawn(async move {
                refresh().await;
                failed.set(service::grades_failed(&kit));
                refreshing.set(false);
            });
        }
    };

    let selected = match tab() {
        CgpaTab::Overview => OVERVIEW,
        CgpaTab::Calculator => CALCULATOR,
    };
    let retry = {
        let mut reload = reload.clone();
        move |()| reload()
    };

    rsx! {
        Screen {
            header: rsx! {
                TopBar { title: "Grades & CGPA", back: true }
            },
            refreshing: refreshing(),
            on_refresh: move |()| reload(),
            Stack { gap: Space::Md,
                Tabs {
                    variant: TabsVariant::Pill,
                    equal_width: true,
                    selected: selected.to_owned(),
                    items: vec![
                        TabItem { key: OVERVIEW.to_owned(), label: "Overview".to_owned() },
                        TabItem { key: CALCULATOR.to_owned(), label: "Calculator".to_owned() },
                    ],
                    onchange: move |key: String| {
                        tab.set(if key == CALCULATOR { CgpaTab::Calculator } else { CgpaTab::Overview });
                    },
                }
                match tab() {
                    CgpaTab::Overview => rsx! {
                        Overview { state, refreshing: refreshing(), failed: failed(), on_retry: retry }
                    },
                    CgpaTab::Calculator => rsx! {
                        SgpaCalculator { state }
                        TargetPlanner { state }
                    },
                }
            }
        }
    }
}

#[component]
fn Overview(
    state: CgpaState,
    refreshing: bool,
    failed: bool,
    on_retry: EventHandler<()>,
) -> Element {
    let snapshot = state.snapshot.read().clone();
    let mut expanded = state.expanded_semester;
    // Before any early return: hooks run in the same order every render.
    let mut hidden = use_signal(crate::features::cgpa::service::load_hidden);

    if is_empty(&snapshot) {
        if refreshing {
            return rsx! {
                Stack { gap: Space::Md,
                    Card { Skeleton { height: 64, lines: 2 } }
                    Card { Skeleton { height: 20, lines: 4 } }
                }
            };
        }
        return if failed {
            rsx! {
                EmptyState {
                    icon: IconName::Award,
                    title: "Couldn't load grades",
                    pull_hint: true,
                    message: "Check your connection and try again.",
                    tone: Tone::Danger,
                    action_label: "Retry",
                    on_action: move |()| on_retry.call(()),
                }
            }
        } else {
            rsx! {
                EmptyState {
                    icon: IconName::Award,
                    title: "No grades yet",
                    pull_hint: true,
                    message: "Results show up here once the portal publishes them. The calculator tab works meanwhile.",
                    action_label: "Refresh",
                    on_action: move |()| on_retry.call(()),
                }
            }
        };
    }

    let open = (*expanded.read())
        .and_then(|n| snapshot.semesters.iter().find(|s| s.semester == n).cloned());
    rsx! {
        Stack { gap: Space::Md,
            if failed {
                Banner {
                    tone: Tone::Warning,
                    message: "Grades couldn't refresh. Showing your last saved results.",
                    action_label: "Retry",
                    on_action: move |()| on_retry.call(()),
                }
            }
            // Tap the number to hide it (privacy); remembered on this device.
            div {
                class: "ui-press",
                role: "button",
                "aria-label": if hidden() { "Show your CGPA" } else { "Hide your CGPA" },
                onclick: move |_| {
                    let next = !hidden();
                    hidden.set(next);
                    crate::features::cgpa::service::save_hidden(next);
                },
                CgpaHero { snapshot: snapshot.clone(), hidden: hidden() }
            }
            ArrearsNotice {
                arrears: snapshot.open_arrears.clone(),
                unknown: snapshot.unknown_grades.clone(),
            }
            SgpaTrend {
                semesters: snapshot.semesters.clone(),
                on_select: move |n: u32| expanded.set(Some(n)),
            }
            SemesterTimeline {
                semesters: snapshot.semesters.clone(),
                on_open: move |n: u32| expanded.set(Some(n)),
            }
            GradeDistributionChart { distribution: snapshot.distribution.clone() }
        }
        SemesterSheet { semester: open, on_close: move |()| expanded.set(None) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_snapshot_is_empty() {
        assert!(is_empty(&CgpaSnapshot::default()));
        let with_cgpa = CgpaSnapshot {
            cgpa: Some(8.0),
            ..CgpaSnapshot::default()
        };
        assert!(!is_empty(&with_cgpa));
    }
}
