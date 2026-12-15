//! Faculty directory: scraped from the public site, cached on disk for a
//! month (`faculty/directory.json` in the app data folder) and filtered in
//! memory.
//!
//! Cache rules:
//! - Open: the saved copy shows at once, whatever its age.
//! - Older than [`TTL_SECS`]: still shown, and checked again in the
//!   background ([`fetch`]).
//! - A fetch replaces the saved copy only when it is complete: every school
//!   page read, and not suspiciously smaller than the saved copy. A failed or
//!   half-done fetch leaves the saved copy as it was.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// The saved directory is checked again once it is this old (30 days).
pub const TTL_SECS: i64 = 30 * 24 * 60 * 60;

/// A fetch with fewer than this share of the saved members is treated as
/// half done (a school page that answered with a partial list).
const MIN_SHARE_OF_SAVED: f64 = 0.5;

/// One directory entry with the full public profile (the school page's
/// profile modal): `https://www.sastra.edu/academics/faculty.html` lists the
/// schools, and each `…/staffprofiles/schools/<school>.php` page holds every
/// member of that school.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Faculty {
    /// Stable staff code from the site.
    pub id: String,
    pub name: String,
    pub designation: String,
    pub department: String,
    pub school: String,
    pub email: Option<String>,
    pub photo_url: Option<String>,
    pub qualifications: Vec<String>,
    pub areas_of_interest: Vec<String>,
    pub orcid_url: Option<String>,
    /// The school page the profile was read from.
    pub source_url: String,
}

/// The directory with the time it was fetched.
#[derive(Clone, Debug, PartialEq)]
pub struct Directory {
    pub members: Arc<Vec<Faculty>>,
    /// Unix seconds of the complete fetch.
    pub fetched_at: i64,
}

impl Directory {
    /// Older than [`TTL_SECS`] at `now` (unix seconds).
    pub fn stale(&self, now: i64) -> bool {
        now.saturating_sub(self.fetched_at) >= TTL_SECS
    }
}

/// On-disk form.
#[derive(Serialize, Deserialize)]
struct Saved {
    fetched_at: i64,
    members: Vec<Faculty>,
}

/// In memory once read or fetched.
static SESSION: Mutex<Option<Directory>> = Mutex::new(None);
/// One fetch at a time (screen reopened while the background check runs).
static FETCHING: AtomicBool = AtomicBool::new(false);

/// Unix seconds now.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn file() -> Option<std::path::PathBuf> {
    crate::ui::theme::prefs::data_dir().map(|d| d.join("faculty").join("directory.json"))
}

/// The saved directory (memory, else disk), whatever its age.
pub fn cached() -> Option<Directory> {
    if let Some(d) = SESSION.lock().ok().and_then(|g| g.clone()) {
        return Some(d);
    }
    let saved: Saved = serde_json::from_slice(&std::fs::read(file()?).ok()?).ok()?;
    if saved.members.is_empty() {
        return None;
    }
    let dir = Directory {
        members: Arc::new(saved.members),
        fetched_at: saved.fetched_at,
    };
    if let Ok(mut g) = SESSION.lock() {
        *g = Some(dir.clone());
    }
    Some(dir)
}

fn save(dir: &Directory) -> Result<(), String> {
    let path = file().ok_or("no app data folder")?;
    let json = serde_json::to_vec(&Saved {
        fetched_at: dir.fetched_at,
        members: dir.members.as_ref().clone(),
    })
    .map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Temp file + rename: a crash mid-write keeps the previous copy.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| e.to_string())
}

/// Whether a fresh list may replace `saved`: not empty, and not much
/// smaller (a half-read site).
pub fn complete_enough(fresh: usize, saved: Option<usize>) -> bool {
    #[allow(clippy::cast_precision_loss)] // member counts are small
    let enough = saved.is_none_or(|n| fresh as f64 >= n as f64 * MIN_SHARE_OF_SAVED);
    fresh > 0 && enough
}

/// Scrapes the whole directory (one request per school). Succeeds only when
/// every school page was read; then the result is saved and kept in memory.
/// Any failure leaves the saved copy untouched. `Ok(None)`: another fetch is
/// already running.
pub async fn fetch() -> Result<Option<Directory>, String> {
    /// Clears `FETCHING` even when the task is dropped mid-fetch (the
    /// screen closed).
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            FETCHING.store(false, Ordering::Release);
        }
    }
    if FETCHING.swap(true, Ordering::AcqRel) {
        return Ok(None);
    }
    let _running = Running;
    fetch_complete().await.map(Some)
}

async fn fetch_complete() -> Result<Directory, String> {
    use sastrakit_scraper::public::faculty::{fetch_faculty_schools, fetch_school_faculty};
    let client = sastrakit_scraper::public::public_client();
    let schools = fetch_faculty_schools(&client)
        .await
        .map_err(|e| e.to_string())?;
    let mut members = Vec::new();
    for school in &schools {
        // Unlike `fetch_all_faculty`, a school that fails fails the fetch:
        // a directory missing a school must not replace a complete one.
        let part = fetch_school_faculty(&client, school)
            .await
            .map_err(|e| format!("{}: {e}", school.name))?;
        members.extend(part);
    }
    let saved = cached().map(|d| d.members.len());
    if !complete_enough(members.len(), saved) {
        return Err(format!(
            "only {} faculty found (saved: {}); keeping the saved directory",
            members.len(),
            saved.unwrap_or(0)
        ));
    }
    let mut list: Vec<Faculty> = members
        .into_iter()
        .map(|m| Faculty {
            id: m.id,
            name: m.name,
            designation: m.designation,
            department: m.department,
            school: m.school,
            email: m.email,
            photo_url: m.photo_url,
            qualifications: m.qualifications,
            areas_of_interest: m.areas_of_interest,
            orcid_url: m.orcid_url,
            source_url: m.source_url,
        })
        .collect();
    sort_by_position(&mut list);
    let dir = Directory {
        members: Arc::new(list),
        fetched_at: now_unix(),
    };
    if let Err(e) = save(&dir) {
        // Still shown this session; fetched again next launch.
        log::warn!("faculty: could not save the directory: {e}");
    }
    if let Ok(mut g) = SESSION.lock() {
        *g = Some(dir.clone());
    }
    Ok(dir)
}

/// Seniority of a designation, lower = more senior: leadership (Vice
/// Chancellor, Dean, Director, Head) first, then Professor, Associate,
/// Senior Assistant, Assistant, then everyone else (teaching assistants,
/// research staff, unknown).
pub fn position_rank(designation: &str) -> u8 {
    let d = designation.to_lowercase();
    let has = |w: &str| d.contains(w);
    if has("chancellor") || has("dean") || has("director") || has("registrar") {
        0
    } else if has("head") || d.starts_with("hod") {
        1
    } else if has("assistant") && has("senior") {
        4
    } else if has("assistant") && has("professor") {
        5
    } else if has("associate") && has("professor") {
        3
    } else if has("professor") {
        2
    } else {
        6
    }
}

/// Most senior first; same rank by name.
pub fn sort_by_position(list: &mut [Faculty]) {
    list.sort_by(|a, b| {
        position_rank(&a.designation)
            .cmp(&position_rank(&b.designation))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Every school with its member count, alphabetical.
pub fn schools(all: &[Faculty]) -> Vec<(String, u32)> {
    let mut counts: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for f in all {
        if !f.school.is_empty() {
            *counts.entry(f.school.clone()).or_default() += 1;
        }
    }
    counts.into_iter().collect()
}

/// Shorter chip label: "School of Computing" -> "Computing".
pub fn school_short(school: &str) -> &str {
    school
        .strip_prefix("School of ")
        .or_else(|| school.strip_prefix("school of "))
        .unwrap_or(school)
}

/// Entries in `school` (all schools when `None`) whose name, school,
/// department, designation or areas of interest contain every word of
/// `query` (case-insensitive). Keeps the input order.
pub fn search(all: &[Faculty], query: &str, school: Option<&str>) -> Vec<Faculty> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    all.iter()
        .filter(|f| school.is_none_or(|s| f.school == s))
        .filter(|f| {
            let hay = format!(
                "{} {} {} {} {}",
                f.name,
                f.school,
                f.department,
                f.designation,
                f.areas_of_interest.join(" ")
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .cloned()
        .collect()
}

/// List subtitle: "Professor · Computer Science" (falls back to the school).
pub fn role_line(f: &Faculty) -> String {
    let place = if f.department.is_empty() {
        &f.school
    } else {
        &f.department
    };
    match (f.designation.is_empty(), place.is_empty()) {
        (false, false) => format!("{} · {place}", f.designation),
        (false, true) => f.designation.clone(),
        (true, _) => place.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str, school: &str, email: Option<&str>) -> Faculty {
        Faculty {
            id: name.into(),
            name: name.into(),
            designation: "Professor".into(),
            department: "CSE".into(),
            school: school.into(),
            email: email.map(Into::into),
            photo_url: None,
            qualifications: Vec::new(),
            areas_of_interest: vec!["Machine Learning".into()],
            orcid_url: None,
            source_url: String::new(),
        }
    }

    fn with_role(name: &str, role: &str) -> Faculty {
        Faculty {
            designation: role.into(),
            ..f(name, "School of Computing", None)
        }
    }

    #[test]
    fn half_done_fetches_never_replace_the_saved_copy() {
        assert!(complete_enough(900, None));
        assert!(complete_enough(880, Some(900)));
        assert!(complete_enough(450, Some(900)));
        assert!(!complete_enough(300, Some(900)));
        assert!(!complete_enough(0, None));
    }

    #[test]
    fn stale_after_a_month() {
        let dir = Directory {
            members: Arc::new(Vec::new()),
            fetched_at: 1_000,
        };
        assert!(!dir.stale(1_000 + TTL_SECS - 1));
        assert!(dir.stale(1_000 + TTL_SECS));
    }

    #[test]
    fn sorted_by_position_then_name() {
        let mut list = vec![
            with_role("Zed", "Assistant Professor"),
            with_role("Amy", "Assistant Professor - III"),
            with_role("Bob", "Senior Assistant Professor"),
            with_role("Cat", "Associate Professor"),
            with_role("Dan", "Professor"),
            with_role("Eve", "Dean"),
            with_role("Fay", "Teaching Assistant"),
        ];
        sort_by_position(&mut list);
        let names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Eve", "Dan", "Cat", "Bob", "Amy", "Zed", "Fay"]);
    }

    #[test]
    fn school_filter_and_counts() {
        let all = vec![
            f("Asha", "School of Computing", None),
            f("Ravi", "School of Mechanical Engineering", None),
            f("Uma", "School of Computing", None),
        ];
        assert_eq!(search(&all, "", Some("School of Computing")).len(), 2);
        assert_eq!(search(&all, "ravi", Some("School of Computing")).len(), 0);
        assert_eq!(
            schools(&all),
            [
                ("School of Computing".to_string(), 2),
                ("School of Mechanical Engineering".to_string(), 1)
            ]
        );
        assert_eq!(school_short("School of Computing"), "Computing");
    }

    #[test]
    fn search_matches_all_words_any_field() {
        let all = vec![
            f("Asha Rao", "School of Computing", None),
            f("Ravi Kumar", "School of Mechanical Engineering", None),
        ];
        assert_eq!(search(&all, "", None).len(), 2);
        assert_eq!(search(&all, "asha comp", None).len(), 1);
        assert_eq!(search(&all, "SCHOOL", None).len(), 2);
        assert_eq!(search(&all, "machine", None).len(), 2);
        assert_eq!(search(&all, "zzz", None).len(), 0);
    }

    #[test]
    fn role_line_prefers_department() {
        assert_eq!(
            role_line(&f("A", "School of Computing", None)),
            "Professor · CSE"
        );
    }
}
