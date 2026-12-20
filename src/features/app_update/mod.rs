//! In-app update check: once a day (on by default, can be turned off in
//! Settings) the app asks GitHub for the official repo's newest release and,
//! when it is newer than this build, shows a banner on Home. "Update" opens the
//! APK download; Android's installer replaces the app in place because every
//! release is signed with the same key.
//!
//! Layering: `logic` (pure) <- `service` (prefs file, GitHub) <- this module
//! (context + components).

pub mod logic;
pub mod service;

use dioxus::prelude::*;

use crate::ui::layout::use_toast;
use crate::ui::primitives::{Banner, IconName, ListRow, Switch};
use crate::ui::theme::Tone;
use logic::{check_due, offer, UpdateInfo};
use service::UpdatePrefs;

/// Release list of the repo this build updates from (`core::channel`);
/// `None` in a dev build with no public releases repo.
pub fn releases_api() -> Option<String> {
    crate::core::channel::update_repo()
        .map(|repo| format!("https://api.github.com/repos/{repo}/releases?per_page=10"))
}

/// Release asset name that never changes, so one link always downloads the
/// newest APK (`release.yml` uploads it next to the versioned file). The old
/// name, `opennet-android-arm64.apk`, now serves the farewell build for the
/// old package id (src/farewell.rs) and must never be picked here.
pub const STABLE_APK_NAME: &str = "opennet-arm64.apk";

/// Permanent "download the latest app" link (shared with friends).
pub const LATEST_APK_URL: &str =
    "https://github.com/Opennet-sastra/opennet/releases/latest/download/opennet-arm64.apk";

/// This build's version.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Update context, provided once by `AppRoot`.
#[derive(Clone, Copy)]
pub struct UpdateState {
    prefs: Signal<UpdatePrefs>,
    checking: Signal<bool>,
}

impl UpdateState {
    /// The update to offer, if any (newer than this build, not dismissed).
    pub fn available(&self) -> Option<UpdateInfo> {
        let prefs = self.prefs.read();
        offer(prefs.latest.as_ref(), CURRENT, prefs.dismissed.as_deref()).cloned()
    }

    pub fn enabled(&self) -> bool {
        self.prefs.read().enabled
    }

    pub fn checking(&self) -> bool {
        *self.checking.read()
    }

    fn update(&self, change: impl FnOnce(&mut UpdatePrefs)) {
        let mut prefs = self.prefs;
        change(&mut prefs.write());
        service::save(&prefs.peek());
    }

    pub fn set_enabled(&self, on: bool) {
        self.update(|p| p.enabled = on);
    }

    /// Hides the banner for this version ("Later").
    pub fn dismiss(&self, version: &str) {
        let version = version.to_string();
        self.update(|p| p.dismissed = Some(version));
    }

    /// Runs a check now. Returns the newest release seen, or an error message.
    pub async fn check_now(self) -> Result<Option<UpdateInfo>, String> {
        let mut checking = self.checking;
        if *checking.peek() {
            return Ok(self.prefs.peek().latest.clone());
        }
        checking.set(true);
        let result = service::fetch_latest().await;
        checking.set(false);
        let latest = result?;
        let stored = latest.clone();
        self.update(|p| {
            p.last_check = Some(service::now_unix());
            p.latest = stored;
        });
        Ok(latest)
    }
}

/// Opens a URL in the browser / download manager.
fn open(url: &str) -> bool {
    match webbrowser::open(url) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("update: cannot open {url}: {e}");
            false
        }
    }
}

/// Provides the context and runs the daily check in the background when due.
pub fn use_update_provider() -> UpdateState {
    let state = use_context_provider(|| UpdateState {
        prefs: Signal::new(service::load()),
        checking: Signal::new(false),
    });
    use_hook(move || {
        let prefs = state.prefs.peek().clone();
        if releases_api().is_some()
            && prefs.enabled
            && check_due(prefs.last_check, service::now_unix())
        {
            spawn(async move {
                if let Err(e) = state.check_now().await {
                    log::info!("update: daily check failed: {e}");
                }
            });
        }
    });
    state
}

pub fn use_updates() -> UpdateState {
    use_context::<UpdateState>()
}

/// Home banner: "opennet 0.1.5 is available" with Update and close (Later).
#[component]
pub fn UpdateBanner() -> Element {
    let state = use_updates();
    let toast = use_toast();
    let Some(update) = state.available().filter(|_| state.enabled()) else {
        return rsx! {};
    };
    let url = update.download_url.clone();
    let version = update.version.clone();
    rsx! {
        Banner {
            tone: Tone::Info,
            message: format!("opennet {} is available. You have {CURRENT}.", update.version),
            action_label: "Update",
            on_action: move |()| {
                if !open(&url) {
                    toast.show("Couldn't open the download", Tone::Danger);
                }
            },
            on_close: move |()| state.dismiss(&version),
        }
    }
}

/// Settings → App rows: daily check switch, "Check now" (with this
/// version), and the download when a newer version exists.
#[component]
pub fn UpdatesRows() -> Element {
    let state = use_updates();
    let toast = use_toast();
    let available = {
        let prefs = state.prefs.read();
        offer(prefs.latest.as_ref(), CURRENT, None).cloned()
    };
    let checking = state.checking();
    let suffix = crate::core::channel::version_suffix();
    if releases_api().is_none() {
        return rsx! {
            ListRow {
                title: "Updates",
                subtitle: "Version {CURRENT}{suffix}. Dev builds don't check for updates: install new ones from the dev repo's releases.",
                leading: IconName::Info,
            }
        };
    }
    rsx! {
        ListRow {
            title: "Check for updates every day",
            subtitle: "A banner on Home when a new version is out",
            leading: IconName::Refresh,
            chevron: false,
            trailing: rsx! {
                Switch {
                    checked: state.enabled(),
                    label: "Check for updates every day",
                    onchange: move |on: bool| state.set_enabled(on),
                }
            },
        }
        ListRow {
            title: if checking { "Checking…" } else { "Check for updates now" },
            subtitle: "You have version {CURRENT}{suffix}",
            leading: IconName::Info,
            disabled: checking,
            onclick: move |_| {
                spawn(async move {
                    match state.check_now().await {
                        Ok(Some(u)) if logic::is_newer(&u.version, CURRENT) => {
                            toast.show(format!("Version {} is available", u.version), Tone::Info);
                        }
                        Ok(_) => toast.show("You're on the latest version", Tone::Success),
                        Err(e) => toast.show(e, Tone::Danger),
                    }
                });
            },
        }
        if let Some(u) = available {
            ListRow {
                title: "Download version {u.version}",
                subtitle: "Installs over this one; your data stays",
                leading: IconName::Plus,
                onclick: move |_| {
                    if !open(&u.download_url) {
                        toast.show("Couldn't open the download", Tone::Danger);
                    }
                },
            }
        }
    }
}
