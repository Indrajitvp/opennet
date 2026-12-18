//! Reads what sastrakit already holds; never fetches, retries or persists portal data
//! itself (per user spec, sastrakit's sync engine owns that). The only thing stored by
//! the app is the user's calculator draft (a local edit).

use sastrakit::{Freshness, Resource, Sastrakit};
use serde::{Deserialize, Serialize};

use super::logic::attempts::{from_record, normalize_code};
use super::logic::gpa;
use super::logic::grade::{label, parse_grade};
use super::model::{CalcRow, CgpaSnapshot, RowSource};

const DRAFT_FILE: &str = "cgpa-draft.json";

/// Build the CGPA snapshot from cached portal data (`grades` + `gpa`). Cheap; call from a memo.
pub fn snapshot(portal: &Sastrakit) -> CgpaSnapshot {
    let grades = portal.grades().unwrap_or_default();
    let results = portal.semester_results().unwrap_or_default();
    gpa::snapshot(grades.iter().map(from_record).collect(), &results)
}

/// Home stat tile value: portal CGPA string as published, else the computed CGPA to 2 dp;
/// `None` before the first grades sync. Home's `stat_tiles` calls this.
pub fn home_tile_cgpa(portal: &Sastrakit) -> Option<String> {
    snapshot(portal).cgpa.map(|value| gpa::format_gpa(value, 2))
}

/// Current-semester courses as calculator rows, credits from `course_history`
/// (matched by normalised code, never by name). Rows without credits are editable.
///
/// The internal-mark hint (`internal_out_of_50`) is left empty here: it needs the
/// internal-marks feature's `lookup::by_code`.
pub fn registered_rows(portal: &Sastrakit, current_semester: u32) -> Vec<CalcRow> {
    let semester = u8::try_from(current_semester).ok();
    let courses = portal.courses(semester).unwrap_or_default();
    let mut rows: Vec<CalcRow> = Vec::with_capacity(courses.len());
    for (index, c) in courses.iter().enumerate() {
        let code = normalize_code(&c.course_code);
        if code.is_empty()
            || rows
                .iter()
                .any(|r| r.code.as_deref() == Some(code.as_str()))
        {
            continue;
        }
        let name = c
            .course_title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map_or_else(|| code.clone(), str::to_owned);
        rows.push(CalcRow {
            id: index as u64 + 1,
            code: Some(code),
            name,
            credits: c.credits,
            credits_editable: c.credits.is_none(),
            grade: None,
            // Non-credit courses never enter the GPA, so start them excluded.
            included: c.credits != Some(0),
            source: RowSource::Registered,
            internal_out_of_50: None,
        });
    }
    rows
}

/// Current semester number from `profile.semester`; None if unparsable.
pub fn current_semester(portal: &Sastrakit) -> Option<u32> {
    portal
        .profile()
        .ok()
        .flatten()
        .and_then(|p| p.current_semester)
        .map(u32::from)
        .filter(|s| *s > 0)
}

/// True when the last attempt to refresh grades failed (cached data, if any, is still shown).
pub fn grades_failed(portal: &Sastrakit) -> bool {
    portal.sync_status().is_ok_and(|rows| {
        rows.iter()
            .any(|s| s.resource == Resource::Grades && s.freshness == Freshness::Failed)
    })
}

/// On-disk form of the draft (grades by their portal spelling).
#[derive(Serialize, Deserialize)]
struct DraftFile {
    rows: Vec<RowFile>,
    planner_target: Option<f32>,
    planner_credits: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct RowFile {
    id: u64,
    code: Option<String>,
    name: String,
    credits: Option<u32>,
    credits_editable: bool,
    grade: Option<String>,
    included: bool,
    manual: bool,
    internal_out_of_50: Option<u8>,
}

impl From<&Draft> for DraftFile {
    fn from(d: &Draft) -> Self {
        Self {
            rows: d
                .rows
                .iter()
                .map(|r| RowFile {
                    id: r.id,
                    code: r.code.clone(),
                    name: r.name.clone(),
                    credits: r.credits,
                    credits_editable: r.credits_editable,
                    grade: r.grade.as_ref().map(|g| label(g).to_owned()),
                    included: r.included,
                    manual: r.source == RowSource::Manual,
                    internal_out_of_50: r.internal_out_of_50,
                })
                .collect(),
            planner_target: d.planner_target,
            planner_credits: d.planner_credits,
        }
    }
}

impl From<DraftFile> for Draft {
    fn from(f: DraftFile) -> Self {
        Self {
            rows: f
                .rows
                .into_iter()
                .map(|r| CalcRow {
                    id: r.id,
                    code: r.code,
                    name: r.name,
                    credits: r.credits,
                    credits_editable: r.credits_editable,
                    grade: r.grade.as_deref().map(parse_grade),
                    included: r.included,
                    source: if r.manual {
                        RowSource::Manual
                    } else {
                        RowSource::Registered
                    },
                    internal_out_of_50: r.internal_out_of_50,
                })
                .collect(),
            planner_target: f.planner_target,
            planner_credits: f.planner_credits,
        }
    }
}

/// Encode a draft as JSON.
fn encode(draft: &Draft) -> Option<String> {
    serde_json::to_string(&DraftFile::from(draft)).ok()
}

/// Decode JSON written by [`encode`]; `None` if it is corrupt.
fn decode(text: &str) -> Option<Draft> {
    serde_json::from_str::<DraftFile>(text)
        .ok()
        .map(Draft::from)
}

/// Marker file: the CGPA number is hidden (privacy, e.g. showing the phone).
const HIDDEN_FILE: &str = "cgpa-hidden";

/// Whether the student chose to hide the CGPA number.
pub fn load_hidden() -> bool {
    crate::ui::theme::prefs::data_dir().is_some_and(|dir| dir.join(HIDDEN_FILE).exists())
}

/// Remembers the hide choice.
pub fn save_hidden(hidden: bool) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        return;
    };
    let path = dir.join(HIDDEN_FILE);
    let result = if hidden {
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, b"1"))
    } else if path.exists() {
        std::fs::remove_file(&path)
    } else {
        Ok(())
    };
    if let Err(e) = result {
        log::warn!("cgpa: could not save the hide choice: {e}");
    }
}

/// Load the calculator draft (rows + planner inputs) from local app storage.
pub fn load_draft() -> Option<Draft> {
    let dir = crate::ui::theme::prefs::data_dir()?;
    let text = std::fs::read_to_string(dir.join(DRAFT_FILE)).ok()?;
    decode(&text)
}

/// Persist the calculator draft (debounced by the caller).
pub fn save_draft(draft: &Draft) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        log::warn!("cgpa: no data dir; draft not saved");
        return;
    };
    let Some(json) = encode(draft) else {
        log::warn!("cgpa: could not encode the draft");
        return;
    };
    let result =
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(DRAFT_FILE), json));
    if let Err(e) = result {
        log::warn!("cgpa: could not save the draft: {e}");
    }
}

/// Locally stored calculator/planner inputs.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Draft {
    pub rows: Vec<CalcRow>,
    pub planner_target: Option<f32>, // target CGPA or expected SGPA, per mode
    pub planner_credits: Option<u32>, // next semester credits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::cgpa::model::Grade;

    fn draft() -> Draft {
        Draft {
            rows: vec![
                CalcRow {
                    id: 1,
                    code: Some("CSE301".into()),
                    name: "Data Structures".into(),
                    credits: Some(4),
                    credits_editable: false,
                    grade: Some(Grade::APlus),
                    included: true,
                    source: RowSource::Registered,
                    internal_out_of_50: Some(38),
                },
                CalcRow {
                    id: 2,
                    code: None,
                    name: "Elective".into(),
                    credits: None,
                    credits_editable: true,
                    grade: None,
                    included: false,
                    source: RowSource::Manual,
                    internal_out_of_50: None,
                },
            ],
            planner_target: Some(8.5),
            planner_credits: Some(22),
        }
    }

    #[test]
    fn draft_round_trips() {
        let d = draft();
        let json = encode(&d).expect("encodes");
        assert_eq!(decode(&json), Some(d));
    }

    #[test]
    fn empty_draft_round_trips() {
        let d = Draft::default();
        assert_eq!(decode(&encode(&d).expect("encodes")), Some(d));
    }

    #[test]
    fn corrupt_draft_is_ignored() {
        assert_eq!(decode("not json"), None);
        assert_eq!(decode("{}"), None);
        assert_eq!(decode(""), None);
    }
}
