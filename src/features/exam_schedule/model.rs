//! Plain data for the exam schedule. No IO, no Dioxus, no clock access.

pub use crate::features::timetable::model::{ClockTime, LocalDate, Weekday};

/// Which kind of exam a row is (drives grouping and a small badge).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExamKind {
    Cia,    // continuous internal assessment (CIA I/II/III)
    EndSem, // end-semester theory exam
    Lab,    // end-semester practical / lab exam
    Other,  // could not be classified; shown, never dropped
}

/// Half-day session; derived from the start time when the portal has no label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Session {
    Forenoon,  // starts before 12:00 -> "FN"
    Afternoon, // starts at/after 12:00 -> "AN"
    Unknown,
}

/// Parsed time window. `raw` is kept so an unparsable time still renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExamTime {
    pub start: Option<ClockTime>,
    pub end: Option<ClockTime>,
    pub session: Session,
    pub raw: String,
}

/// Stable identity of one exam across refreshes (course + kind).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExamKey {
    pub course_code: String,
    pub kind: ExamKind,
}

/// One normalised exam. `date == None` means the portal date was unparsable
/// (rendered as "TBA" and sorted last, never dropped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exam {
    pub key: ExamKey,
    pub course_name: String,
    pub date: Option<LocalDate>,
    pub weekday: Option<Weekday>,
    pub time: ExamTime,
    pub venue: Option<String>, // MISSING FROM SASTRAKIT; column hidden while all None
    pub seat: Option<String>,  // MISSING FROM SASTRAKIT; column hidden while all None
    pub portal_status: String, // raw 5th portal column, shown as a note if non-empty
    /// The date came from the student (`custom`), not the portal: lab and
    /// other exams are announced by circular.
    pub set_by_you: bool,
}

/// Where an exam sits relative to today (drives row styling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExamStatus {
    Past,  // dimmed
    Today, // strong highlight + "Today" badge
    Next,  // the first upcoming date (all exams on that date)
    Upcoming,
    Undated, // date TBA (moves to Past once the semester's exams are over)
}

/// One rendered table row: exam + everything derived for "today".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExamRow {
    pub exam: Exam,
    pub status: ExamStatus,
    pub days_left: Option<i32>, // negative = past; None = undated
}

/// Grouping of table rows under sticky headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GroupBy {
    #[default]
    Date, // header per calendar date: "Mon, 08 Dec · in 8 days"
    Kind, // header per ExamKind: "End-sem (6)"
    None, // flat table, date column visible on every row
}

/// Sortable columns (header tap toggles direction).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Date, // date, then start time, then course code
    Course,
    Kind,
}

/// Sort direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortDir {
    #[default]
    Asc,
    Desc,
}

/// One sticky-header group of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExamGroup {
    pub title: String,            // "Mon, 08 Dec" / "End-sem"
    pub subtitle: Option<String>, // countdown ("in 8 days") or count ("6 exams")
    pub status: ExamStatus,       // header inherits Past dimming / Today highlight
    pub rows: Vec<ExamRow>,
}

/// What changed between two schedules (as reported by sastrakit).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExamChange {
    Added(ExamKey),
    Rescheduled {
        key: ExamKey,
        from: Option<LocalDate>,
        to: Option<LocalDate>,
    },
    TimeChanged(ExamKey),
    Removed(ExamKey),
}

/// Home "Today" tile hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExamHint {
    None,                                // no upcoming exams
    Today(Vec<Exam>),                    // one or more exams today
    Next { exam: Exam, days_left: i32 }, // earliest upcoming exam
}
