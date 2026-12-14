//! One course's internal assessment as published on the portal.

/// What a portal component row represents (classified from its label).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    /// "1st Mid-term Test", "CIA 2", ...; `n` is 1-based when the label carries it.
    MidTerm {
        n: Option<u8>,
    },
    Assignment, // assignment / seminar / quiz
    Practical,  // lab / practical course internal
    Other,      // shown, not counted in the total
}

/// A mark cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkValue {
    Scored(f32),
    Absent,     // "AB"/"A": counts as 0 in totals but is shown as absent
    NotEntered, // blank / "-": component exists but no mark yet
}

/// One assessment component.
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub id: String,    // stable: "<CODE>::<raw label>", matches sastrakit change ids
    pub label: String, // display label (normalised, e.g. "CIA 2")
    pub kind: ComponentKind,
    pub value: MarkValue,
    pub max: f32, // as recorded on the portal (mid-terms are already scaled)
}

/// Theory courses use the mid-term formula; labs just sum their components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourseKind {
    Theory,
    Lab,
}

/// Internal total for a course.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InternalTotal {
    pub scored: f32,    // unrounded
    pub max: f32,       // <= 50
    pub complete: bool, // all counted components entered
}

/// All components of one course.
#[derive(Clone, Debug, PartialEq)]
pub struct CourseMarks {
    pub code: String, // normalised code
    pub name: String,
    pub kind: CourseKind,
    pub components: Vec<Component>, // portal order
    pub total: InternalTotal,
}
