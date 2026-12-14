//! Reads marks sastrakit already holds and listens to its change reports.
//! Per user spec the app never fetches, retries, persists or diffs portal data;
//! sastrakit's sync engine does, and reports what changed (see "Needs from sastrakit").

use std::collections::HashMap;

use dioxus::dioxus_core::Task;
use dioxus::prelude::spawn;
use sastrakit::{Event, Freshness, InternalMarkView, Resource, Sastrakit, SyncOptions};

use super::logic::parse;
use super::model::{CourseMarks, MarkValue, MarksChange, MarksChangeKind, WhatIf};

/// Courses from cached `Sastrakit::internal_marks` (`logic::parse::group`). Cheap; call from a memo.
pub fn courses(portal: &Sastrakit) -> Vec<CourseMarks> {
    parse::group(&portal.internal_marks().unwrap_or_default())
}

/// True when the latest marks sync failed (drives the empty-state copy).
pub fn sync_failed(portal: &Sastrakit) -> bool {
    portal.sync_status().ok().is_some_and(|rows| {
        rows.iter()
            .any(|s| s.resource == Resource::InternalMarks && s.freshness == Freshness::Failed)
    })
}

/// Pull-to-refresh: sastrakit syncs only the marks (it owns retries and priority).
pub async fn sync_now(portal: &Sastrakit) {
    if let Err(e) =
        crate::core::sync_worker::sync(portal, SyncOptions::only([Resource::InternalMarks])).await
    {
        log::warn!("marks refresh failed: {e}");
    }
}

/// Subscription to sastrakit's marks change feed; unsubscribes on drop.
pub struct ChangeSubscription {
    task: Option<Task>,
}

impl Drop for ChangeSubscription {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.cancel();
        }
    }
}

/// Maps one sastrakit change report (stable item keys) to marks changes. Components
/// that still have no mark are skipped; the first-ever sync never gets here.
pub fn map_changes(
    inserted: &[String],
    changed: &[String],
    rows: &[InternalMarkView],
) -> Vec<MarksChange> {
    let mut out = Vec::new();
    for (keys, kind) in [
        (inserted, MarksChangeKind::Added),
        (changed, MarksChangeKind::Updated),
    ] {
        for key in keys {
            let Some(row) = rows.iter().find(|r| &r.item_key == key) else {
                continue;
            };
            if parse::is_header_row(row) || parse::row_value(row) == MarkValue::NotEntered {
                continue;
            }
            let code = parse::normalize_code(&row.course_code);
            if code.is_empty() {
                continue;
            }
            let name = row
                .course_title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .unwrap_or(&code)
                .to_string();
            out.push(MarksChange {
                component_id: key.clone(),
                course_code: code,
                course_name: name,
                label: parse::display_label(parse::classify(&row.component), &row.component),
                kind,
            });
        }
    }
    out
}

/// Register `on_change` for sastrakit's per-source change report for marks.
/// Called after each background sync with the changed components only; never for the
/// first-ever sync (sastrakit treats it as the baseline). Must be called inside a
/// Dioxus scope: the listener runs on the UI thread and stops when dropped.
pub fn subscribe_changes(
    kit: &Sastrakit,
    mut on_change: impl FnMut(Vec<MarksChange>) + 'static,
) -> ChangeSubscription {
    let kit = kit.clone();
    let mut events = kit.subscribe();
    let task = spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match events.recv().await {
                Ok(Event::ResourceUpdated {
                    resource: Resource::InternalMarks,
                    changes,
                    ..
                }) => {
                    if changes.baseline || changes.unchanged {
                        continue;
                    }
                    let rows = kit.internal_marks().unwrap_or_default();
                    let list = map_changes(&changes.inserted, &changes.changed, &rows);
                    if !list.is_empty() {
                        on_change(list);
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
    ChangeSubscription { task: Some(task) }
}

const WHAT_IF_FILE: &str = "marks-what-if";

fn what_if_path() -> Option<std::path::PathBuf> {
    crate::ui::theme::prefs::data_dir().map(|d| d.join(WHAT_IF_FILE))
}

/// One line per course: `CODE<TAB>p1,p2<TAB>assignment`.
pub fn encode_what_if(inputs: &HashMap<String, WhatIf>) -> String {
    let mut codes: Vec<&String> = inputs.keys().collect();
    codes.sort();
    let mut out = String::new();
    for code in codes {
        let w = &inputs[code];
        let papers: Vec<String> = w.missing_papers.iter().map(u8::to_string).collect();
        let a = w.assignment.map(|a| a.to_string()).unwrap_or_default();
        out.push_str(&format!("{code}\t{}\t{a}\n", papers.join(",")));
    }
    out
}

/// Inverse of `encode_what_if`; malformed lines are skipped.
pub fn decode_what_if(text: &str) -> HashMap<String, WhatIf> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(code), Some(papers), Some(a)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if code.is_empty() {
            continue;
        }
        let missing_papers = papers
            .split(',')
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<u8>().ok())
            .map(|p| p.min(50))
            .collect();
        let assignment = a.parse::<f32>().ok().filter(|v| v.is_finite());
        map.insert(
            code.to_string(),
            WhatIf {
                missing_papers,
                assignment,
            },
        );
    }
    map
}

/// Load locally stored what-if inputs per course code (user edits stay in the app).
pub fn load_what_if() -> HashMap<String, WhatIf> {
    what_if_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| decode_what_if(&t))
        .unwrap_or_default()
}

/// Persist what-if inputs (debounced by the caller).
pub fn save_what_if(inputs: &HashMap<String, WhatIf>) {
    let Some(path) = what_if_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            log::warn!("what-if: cannot create {dir:?}: {e}");
            return;
        }
    }
    if let Err(e) = std::fs::write(&path, encode_what_if(inputs)) {
        log::warn!("what-if: cannot save: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, comp: &str, raw: &str) -> InternalMarkView {
        InternalMarkView {
            item_key: key.into(),
            course_code: "cse101".into(),
            base_code: "CSE101".into(),
            course_title: Some("Data Structures".into()),
            component: comp.into(),
            raw_text: raw.into(),
            marks_obtained: raw.parse().ok(),
            max_marks: Some(20.0),
        }
    }

    #[test]
    fn what_if_round_trip() {
        let mut m = HashMap::new();
        m.insert(
            "CSE101".to_string(),
            WhatIf {
                missing_papers: vec![40, 12],
                assignment: Some(7.5),
            },
        );
        m.insert("CSE102".to_string(), WhatIf::default());
        assert_eq!(decode_what_if(&encode_what_if(&m)), m);
        assert!(decode_what_if("garbage\n\t\t\n").is_empty());
    }

    #[test]
    fn maps_changes_and_skips_unmarked() {
        let rows = vec![
            row("CSE101::CIA 2", "CIA 2", "16"),
            row("CSE101::CIA 3", "CIA 3", ""),
            row("CSE101::Assignment", "Assignment", "9"),
        ];
        let out = map_changes(
            &["CSE101::CIA 2".into(), "CSE101::CIA 3".into()],
            &["CSE101::Assignment".into(), "GONE::X".into()],
            &rows,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].label, "CIA 2");
        assert_eq!(out[0].course_code, "CSE101");
        assert_eq!(out[0].course_name, "Data Structures");
        assert_eq!(out[0].kind, MarksChangeKind::Added);
        assert_eq!(out[1].kind, MarksChangeKind::Updated);
    }
}
