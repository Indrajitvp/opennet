//! Turn sastrakit `InternalMarkView` rows into per-course marks.

use sastrakit::InternalMarkView;

use super::totals::{assignment_max, mid_max, total, DEFAULT_MID_MAX, INTERNAL_MAX};
use crate::features::internal_marks::model::{
    Component, ComponentKind, CourseKind, CourseMarks, MarkValue,
};

/// Normalised course code: uppercase alphanumerics only.
pub fn normalize_code(raw: &str) -> String {
    raw.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Parse a mark cell: number (with stray chars stripped) -> Scored, "AB" -> Absent,
/// blank/"-" -> NotEntered. Never coerces text to 0.
pub fn parse_value(raw: &str) -> MarkValue {
    let t = raw.trim();
    if t.is_empty()
        || t.chars()
            .all(|c| matches!(c, '-' | '\u{2013}' | '\u{2014}'))
    {
        return MarkValue::NotEntered;
    }
    let upper = t.to_ascii_uppercase();
    if matches!(upper.as_str(), "AB" | "A" | "ABS" | "ABSENT") {
        return MarkValue::Absent;
    }
    // "14/20" -> the scored part.
    let scored = upper.split('/').next().unwrap_or("");
    match numeric(scored) {
        Some(v) if v >= 0.0 => MarkValue::Scored(v),
        _ => MarkValue::NotEntered,
    }
}

/// Parse a max-marks cell; None if not a positive number.
pub fn parse_max(raw: &str) -> Option<f32> {
    numeric(raw).filter(|v| *v > 0.0)
}

/// Keeps digits and the first '.', then parses.
fn numeric(raw: &str) -> Option<f32> {
    let mut seen_dot = false;
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            if *c == '.' && !seen_dot {
                seen_dot = true;
                true
            } else {
                c.is_ascii_digit()
            }
        })
        .collect();
    if !cleaned.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    cleaned.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Classify a component label ("1st Mid-term Test", "CIA-II", "Assignment/Quiz").
/// Assignment words win over "mid"/"cia" so "CIA assignment" is an Assignment.
pub fn classify(label: &str) -> ComponentKind {
    let l = label.to_ascii_lowercase();
    if ["assignment", "seminar", "quiz"]
        .iter()
        .any(|w| l.contains(w))
    {
        return ComponentKind::Assignment;
    }
    if has_word(&l, "practical") || has_word(&l, "laboratory") || has_word(&l, "lab") {
        return ComponentKind::Practical;
    }
    if ["mid", "cia", "test"].iter().any(|w| l.contains(w)) {
        return ComponentKind::MidTerm { n: ordinal(&l) };
    }
    ComponentKind::Other
}

/// True for the portal's own summary rows ("CIA Mark", "Internal Total"). They repeat the
/// internal total, so counting them as a component double-counts it.
pub fn is_summary_row(label: &str) -> bool {
    let l = label.to_ascii_lowercase();
    let plain = matches!(
        classify(label),
        ComponentKind::MidTerm { n: None } | ComponentKind::Other
    );
    plain
        && !l.contains("mid")
        && !l.contains("test")
        && (has_word(&l, "total") || has_word(&l, "mark"))
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn has_word(lower: &str, word: &str) -> bool {
    words(lower).any(|w| w == word || w == format!("{word}s"))
}

/// "1st", "2", "II", "cia3" -> 1-based index.
fn ordinal(lower: &str) -> Option<u8> {
    words(lower).find_map(|w| {
        let rest = ["cia", "mid", "test", "midterm"]
            .iter()
            .find_map(|p| w.strip_prefix(p))
            .filter(|r| !r.is_empty())
            .unwrap_or(w);
        match rest {
            "1" | "1st" | "i" => Some(1),
            "2" | "2nd" | "ii" => Some(2),
            "3" | "3rd" | "iii" => Some(3),
            _ => None,
        }
    })
}

/// Short display label for a component ("CIA 1", "Assignment").
pub fn display_label(kind: ComponentKind, raw: &str) -> String {
    let raw = raw.trim();
    match kind {
        ComponentKind::MidTerm { n: Some(n) } => format!("CIA {n}"),
        ComponentKind::Assignment if raw.is_empty() => "Assignment".into(),
        ComponentKind::Practical if raw.is_empty() => "Practical".into(),
        _ if raw.is_empty() => "Component".into(),
        _ => raw.to_string(),
    }
}

/// Lab when any component is Practical or the course title says "laboratory"/"practical"
/// as a whole word (never a bare "lab" substring).
pub fn course_kind(name: &str, kinds: &[ComponentKind]) -> CourseKind {
    let l = name.to_ascii_lowercase();
    if kinds.contains(&ComponentKind::Practical)
        || has_word(&l, "laboratory")
        || has_word(&l, "practical")
    {
        CourseKind::Lab
    } else {
        CourseKind::Theory
    }
}

/// True for table header rows leaking from the portal ("Sub Code", "Component").
pub fn is_header_row(row: &InternalMarkView) -> bool {
    let eq = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b);
    eq(&row.course_code, "Sub Code") || eq(&row.component, "Component")
}

/// Mark cell of a view row: absent text wins, then the numeric column, then the raw text.
pub(crate) fn row_value(row: &InternalMarkView) -> MarkValue {
    let from_text = parse_value(&row.raw_text);
    match (from_text, row.marks_obtained) {
        (MarkValue::Absent, _) => MarkValue::Absent,
        (_, Some(v)) if v.is_finite() && v >= 0.0 => MarkValue::Scored(v as f32),
        (other, _) => other,
    }
}

/// Group rows by normalised course code, skip headers/blank codes, compute totals.
pub fn group(rows: &[InternalMarkView]) -> Vec<CourseMarks> {
    let mut order: Vec<String> = Vec::new();
    let mut courses: std::collections::HashMap<String, (String, Vec<Component>)> =
        std::collections::HashMap::new();

    for row in rows {
        let code = normalize_code(&row.course_code);
        if code.is_empty() || is_header_row(row) || is_summary_row(&row.component) {
            continue;
        }
        let kind = classify(&row.component);
        let max = row
            .max_marks
            .map(|m| m as f32)
            .filter(|m| *m > 0.0)
            // Filled in below once the course's mid-term max is known.
            .unwrap_or(0.0);
        let id = if row.item_key.trim().is_empty() {
            format!("{code}::{}", row.component.trim())
        } else {
            row.item_key.clone()
        };
        let entry = courses.entry(code.clone()).or_insert_with(|| {
            order.push(code.clone());
            (String::new(), Vec::new())
        });
        if entry.0.is_empty() {
            entry.0 = row
                .course_title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .unwrap_or(&code)
                .to_string();
        }
        entry.1.push(Component {
            id,
            label: display_label(kind, &row.component),
            kind,
            value: row_value(row),
            max,
        });
    }

    order
        .into_iter()
        .filter_map(|code| {
            let (name, mut components) = courses.remove(&code)?;
            fill_missing_max(&mut components);
            let kinds: Vec<ComponentKind> = components.iter().map(|c| c.kind).collect();
            let kind = course_kind(&name, &kinds);
            let total = total(kind, &components);
            Some(CourseMarks {
                code,
                name,
                kind,
                components,
                total,
            })
        })
        .collect()
}

/// Rows the portal gave no max for: mid-terms use the course's mid max (default 20),
/// assignments the leftover budget, practicals the full internal.
fn fill_missing_max(components: &mut [Component]) {
    let known: Vec<Component> = components.iter().filter(|c| c.max > 0.0).cloned().collect();
    let m = if known
        .iter()
        .any(|c| matches!(c.kind, ComponentKind::MidTerm { .. }))
    {
        mid_max(&known)
    } else {
        DEFAULT_MID_MAX
    };
    for c in components.iter_mut().filter(|c| c.max <= 0.0) {
        c.max = match c.kind {
            ComponentKind::MidTerm { .. } => m,
            ComponentKind::Assignment => assignment_max(m),
            ComponentKind::Practical => INTERNAL_MAX,
            ComponentKind::Other => 0.0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        code: &str,
        title: &str,
        comp: &str,
        raw: &str,
        got: Option<f64>,
        max: Option<f64>,
    ) -> InternalMarkView {
        InternalMarkView {
            item_key: format!("{code}::{comp}"),
            course_code: code.into(),
            base_code: code.into(),
            course_title: Some(title.into()),
            component: comp.into(),
            raw_text: raw.into(),
            marks_obtained: got,
            max_marks: max,
        }
    }

    #[test]
    fn summary_rows_are_not_components() {
        for l in [
            "CIA Mark",
            "CIA Marks",
            "Internal Total",
            "Total",
            "CIA total",
        ] {
            assert!(is_summary_row(l), "{l}");
        }
        for l in [
            "Mid-term 1",
            "CIA 1 Mark",
            "Mid Term Mark",
            "Assignment Mark",
            "Lab Mark",
            "ASSIGNMENT/SEMINAR/QUIZ",
        ] {
            assert!(!is_summary_row(l), "{l}");
        }
    }

    /// Real portal shape: three mids, an assignment, and the portal's "CIA Mark" total row.
    #[test]
    fn portal_total_row_is_not_double_counted() {
        let c = "CSE405R02";
        let t = "NATURAL LANGUAGE PROCESSING";
        let rows = [
            row(c, t, "Mid-term 1", "7.2", Some(7.2), Some(20.0)),
            row(c, t, "Mid-term 2", "13.2", Some(13.2), Some(20.0)),
            row(c, t, "Mid-term 3", "16.8", Some(16.8), Some(20.0)),
            row(
                c,
                t,
                "ASSIGNMENT/SEMINAR/QUIZ",
                "10",
                Some(10.0),
                Some(10.0),
            ),
            row(c, t, "CIA Mark", "40", Some(40.0), None),
        ];
        let got = group(&rows);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].components.len(), 4);
        // Best two mids 16.8 + 13.2, plus assignment 10.
        assert!(
            (got[0].total.scored - 40.0).abs() < 1e-4,
            "{:?}",
            got[0].total
        );
        assert!((got[0].total.max - 50.0).abs() < 1e-4);
    }

    #[test]
    fn values() {
        assert_eq!(parse_value("14.5"), MarkValue::Scored(14.5));
        assert_eq!(parse_value(" 14 "), MarkValue::Scored(14.0));
        assert_eq!(parse_value("14/20"), MarkValue::Scored(14.0));
        assert_eq!(parse_value("AB"), MarkValue::Absent);
        assert_eq!(parse_value("a"), MarkValue::Absent);
        assert_eq!(parse_value(""), MarkValue::NotEntered);
        assert_eq!(parse_value("-"), MarkValue::NotEntered);
        assert_eq!(parse_value("n/a"), MarkValue::NotEntered);
        assert_eq!(parse_value("0"), MarkValue::Scored(0.0));
    }

    #[test]
    fn max_cells() {
        assert_eq!(parse_max("20"), Some(20.0));
        assert_eq!(parse_max("0"), None);
        assert_eq!(parse_max(""), None);
        assert_eq!(parse_max("-"), None);
    }

    #[test]
    fn classification() {
        assert_eq!(
            classify("1st Mid-term Test"),
            ComponentKind::MidTerm { n: Some(1) }
        );
        assert_eq!(classify("CIA-II"), ComponentKind::MidTerm { n: Some(2) });
        assert_eq!(classify("CIA 3"), ComponentKind::MidTerm { n: Some(3) });
        assert_eq!(classify("Mid Term"), ComponentKind::MidTerm { n: None });
        assert_eq!(classify("CIA assignment"), ComponentKind::Assignment);
        assert_eq!(classify("Assignment/Quiz"), ComponentKind::Assignment);
        assert_eq!(classify("Seminar"), ComponentKind::Assignment);
        assert_eq!(classify("Practical"), ComponentKind::Practical);
        assert_eq!(classify("Laboratory"), ComponentKind::Practical);
        assert_eq!(classify("Attendance"), ComponentKind::Other);
    }

    #[test]
    fn course_kinds() {
        assert_eq!(course_kind("Chemistry Laboratory", &[]), CourseKind::Lab);
        assert_eq!(
            course_kind("Data Structures", &[ComponentKind::Practical]),
            CourseKind::Lab
        );
        assert_eq!(course_kind("Collaborative Design", &[]), CourseKind::Theory);
        assert_eq!(course_kind("Syllabus", &[]), CourseKind::Theory);
    }

    #[test]
    fn labels() {
        assert_eq!(
            display_label(ComponentKind::MidTerm { n: Some(2) }, "CIA-II"),
            "CIA 2"
        );
        assert_eq!(
            display_label(ComponentKind::Assignment, "Assignment"),
            "Assignment"
        );
    }

    #[test]
    fn header_rows_and_blank_codes_dropped() {
        let rows = vec![
            row("Sub Code", "Description", "Component", "Marks", None, None),
            row("", "X", "CIA 1", "10", Some(10.0), Some(20.0)),
            row(
                "cse 101",
                "Data Structures",
                "CIA 1",
                "14",
                Some(14.0),
                Some(20.0),
            ),
            row("CSE101", "Data Structures", "CIA 2", "AB", None, Some(20.0)),
            row("CSE101", "Data Structures", "CIA 3", "", None, None),
            row(
                "CSE101",
                "Data Structures",
                "Assignment",
                "9",
                Some(9.0),
                Some(10.0),
            ),
        ];
        let courses = group(&rows);
        assert_eq!(courses.len(), 1);
        let c = &courses[0];
        assert_eq!(c.code, "CSE101");
        assert_eq!(c.name, "Data Structures");
        assert_eq!(c.kind, CourseKind::Theory);
        assert_eq!(c.components.len(), 4);
        assert_eq!(c.components[1].value, MarkValue::Absent);
        assert_eq!(c.components[2].value, MarkValue::NotEntered);
        assert_eq!(c.components[2].max, 20.0);
        assert_eq!(c.total.scored, 14.0 + 9.0);
        assert!(!c.total.complete);
    }

    #[test]
    fn lab_course_detected_from_component() {
        let rows = vec![row(
            "CSE110",
            "Programming",
            "Practical",
            "40",
            Some(40.0),
            Some(50.0),
        )];
        assert_eq!(group(&rows)[0].kind, CourseKind::Lab);
    }
}
