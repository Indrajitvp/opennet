//! Update prefs on disk (`<data dir>/update.json`) and the GitHub check.

use serde::{Deserialize, Serialize};

use super::logic::{pick_release, ReleaseDto, UpdateInfo};
use super::releases_api;

/// Persisted update settings and the last check's result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePrefs {
    /// Daily automatic check (default on).
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    /// Unix seconds of the last successful check.
    #[serde(default)]
    pub last_check: Option<i64>,
    /// Newest release seen by the last check.
    #[serde(default)]
    pub latest: Option<UpdateInfo>,
    /// Version whose banner the user closed ("Later").
    #[serde(default)]
    pub dismissed: Option<String>,
}

fn enabled_by_default() -> bool {
    true
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            last_check: None,
            latest: None,
            dismissed: None,
        }
    }
}

fn path() -> Option<std::path::PathBuf> {
    crate::ui::theme::prefs::data_dir().map(|d| d.join("update.json"))
}

/// Saved prefs, or the defaults (update check on) when missing or unreadable.
pub fn load() -> UpdatePrefs {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(prefs: &UpdatePrefs) {
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match serde_json::to_vec(prefs) {
        Ok(bytes) => {
            if let Err(e) = std::fs::write(path, bytes) {
                log::warn!("update: cannot save prefs: {e}");
            }
        }
        Err(e) => log::warn!("update: cannot encode prefs: {e}"),
    }
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Asks GitHub for the update repo's recent releases (`core::channel`) and
/// returns the newest one (whether or not it is newer than this build).
pub async fn fetch_latest() -> Result<Option<UpdateInfo>, String> {
    let api = releases_api().ok_or("This dev build doesn't check for updates.")?;
    let response = reqwest::Client::new()
        .get(api)
        .header(reqwest::header::USER_AGENT, "opennet-app")
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach GitHub ({e})."))?;
    if !response.status().is_success() {
        return Err(format!("GitHub answered {}.", response.status()));
    }
    let releases: Vec<ReleaseDto> = response
        .json()
        .await
        .map_err(|e| format!("Couldn't read the release list ({e})."))?;
    Ok(pick_release(&releases))
}
