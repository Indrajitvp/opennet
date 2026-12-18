//! Turning raw portal cells into courses; text cleanup and colours.

use crate::features::timetable::model::Course;

/// Max characters kept for a per-course note.
pub const COURSE_NOTE_MAX_LEN: usize = 120;

/// Number of distinct course colours in the UI palette.
pub const COURSE_COLOR_COUNT: usize = 11;

/// Collapses whitespace, decodes `&nbsp;`, trims.
pub fn normalize_text(raw: &str) -> String {
    raw.replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// True for empty cells and placeholders ("-", "--", "NIL", "NA", "N/A",
/// "Free", "Free Hour", "Free Period"), case-insensitive.
pub fn is_placeholder_subject(raw: &str) -> bool {
    let t = normalize_text(raw).to_lowercase();
    matches!(
        t.as_str(),
        "" | "-" | "--" | "nil" | "na" | "n/a" | "free" | "free hour" | "free period"
    )
}

/// Whether a course is a lab: name contains the *word* "lab"/"laboratory"
/// or "practical" (not substrings like "collaborative").
pub fn is_lab_course(course: &Course) -> bool {
    course
        .name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "lab" | "laboratory" | "practical"))
}

/// Title-cases a course name, keeping short words (< 3 chars) upper-case.
pub fn title_case(name: &str) -> String {
    normalize_text(name)
        .split(' ')
        .map(|w| {
            if w.chars().count() < 3 {
                w.to_uppercase()
            } else {
                let mut cs = w.chars();
                match cs.next() {
                    Some(f) => f
                        .to_uppercase()
                        .chain(cs.flat_map(char::to_lowercase))
                        .collect(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Stable colour index from the course code (hash, not list position), so
/// colours never shuffle when the course list order changes.
pub fn course_color_index(code: &str) -> usize {
    // FNV-1a: stable across runs and platforms (unlike `DefaultHasher`).
    let mut h: u32 = 0x811c_9dc5;
    for b in code.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    h as usize % COURSE_COLOR_COUNT
}

/// One-line, length-capped course note (whitespace collapsed); `None`
/// (empty) means "remove the note".
pub fn sanitize_note(raw: &str) -> Option<String> {
    let line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = line.chars().take(COURSE_NOTE_MAX_LEN).collect();
    let capped = capped.trim_end().to_owned();
    (!capped.is_empty()).then_some(capped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course(name: &str) -> Course {
        Course {
            name: name.into(),
            ..Course::default()
        }
    }

    #[test]
    fn text_helpers() {
        assert_eq!(normalize_text("  a&nbsp;  b\n c "), "a b c");
        assert!(is_placeholder_subject(" NIL "));
        assert!(is_placeholder_subject("Free Period"));
        assert!(!is_placeholder_subject("CSE305"));
        assert_eq!(
            title_case("DATABASE MANAGEMENT of SYSTEMS"),
            "Database Management OF Systems"
        );
    }

    #[test]
    fn lab_detection_is_word_based() {
        assert!(is_lab_course(&course("Networks Lab")));
        assert!(is_lab_course(&course("Physics Laboratory")));
        assert!(!is_lab_course(&course("Collaborative Design")));
    }

    #[test]
    fn colour_is_stable_and_in_range() {
        assert_eq!(course_color_index("CSE305"), course_color_index("CSE305"));
        assert!(course_color_index("CSE305") < COURSE_COLOR_COUNT);
    }
}
