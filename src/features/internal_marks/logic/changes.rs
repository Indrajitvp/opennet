//! Turn change events into toast copy and "new" badges.

use std::collections::HashSet;

use crate::features::internal_marks::model::{MarksChange, MarksChangeKind};

/// Toast text: one change -> "New marks: CIA 2 in Data Structures";
/// several in one course -> "New marks in Data Structures";
/// several courses -> "New marks in 3 courses". When every change is a
/// re-evaluation of an existing mark, "Marks updated" replaces "New marks".
/// None for an empty slice.
pub fn toast_message(changes: &[MarksChange]) -> Option<String> {
    let first = changes.first()?;
    let lead = if changes.iter().all(|c| c.kind == MarksChangeKind::Updated) {
        "Marks updated"
    } else {
        "New marks"
    };
    let courses = unseen_courses(changes);
    if courses.len() > 1 {
        Some(format!("{lead} in {} courses", courses.len()))
    } else if changes.len() == 1 {
        Some(format!("{lead}: {} in {}", first.label, first.course_name))
    } else {
        Some(format!("{lead} in {}", first.course_name))
    }
}

/// Course codes to badge as "New" until the user opens the marks screen.
pub fn unseen_courses(changes: &[MarksChange]) -> HashSet<String> {
    changes.iter().map(|c| c.course_code.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(code: &str, name: &str, label: &str) -> MarksChange {
        MarksChange {
            component_id: format!("{code}::{label}"),
            course_code: code.into(),
            course_name: name.into(),
            label: label.into(),
            kind: MarksChangeKind::Added,
        }
    }

    #[test]
    fn copy_variants() {
        assert_eq!(toast_message(&[]), None);
        assert_eq!(
            toast_message(&[ch("DS", "Data Structures", "CIA 2")]).as_deref(),
            Some("New marks: CIA 2 in Data Structures")
        );
        assert_eq!(
            toast_message(&[
                ch("DS", "Data Structures", "CIA 2"),
                ch("DS", "Data Structures", "Assignment")
            ])
            .as_deref(),
            Some("New marks in Data Structures")
        );
        assert_eq!(
            toast_message(&[ch("A", "A", "x"), ch("B", "B", "x"), ch("C", "C", "x")]).as_deref(),
            Some("New marks in 3 courses")
        );
    }

    #[test]
    fn re_evaluation_says_updated() {
        let mut c = ch("DS", "Data Structures", "CIA 2");
        c.kind = MarksChangeKind::Updated;
        assert_eq!(
            toast_message(&[c.clone()]).as_deref(),
            Some("Marks updated: CIA 2 in Data Structures")
        );
        // Mixed with a new mark: still "New marks".
        assert_eq!(
            toast_message(&[c, ch("DS", "Data Structures", "Quiz")]).as_deref(),
            Some("New marks in Data Structures")
        );
    }

    #[test]
    fn unseen_is_distinct_codes() {
        assert_eq!(
            unseen_courses(&[ch("A", "A", "x"), ch("A", "A", "y")]).len(),
            1
        );
    }
}
