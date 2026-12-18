//! Pure timetable logic. Every function is deterministic: "now" and all data
//! are parameters, nothing reads the clock, storage or network. Unit-test
//! everything here with fixed dates/times (see the doc's test list).

mod batch;
mod build;
mod clock;
mod dates;
mod free;
mod now;
mod resolve;
mod rows;

pub use batch::{cell_codes, choose_code, split_choices, with_pick, SplitChoice};
pub use build::{
    apply_slot_overrides, build_week, labs_needing_choice, lunch_period, resolve_day,
    today_schedule,
};
pub use clock::{
    clock, format_clock, format_hm, format_minutes, format_range, lab_pair, next_boundary_after,
    next_period_after, period_at, period_slot,
};
pub use dates::{
    add_days, day_order_for, short_date_label, teaching_week_start, weekday_of, weekday_short,
    SATURDAY_HOLIDAY,
};
pub use free::{common_free_blocks, free_blocks, free_together_at};
pub use now::{default_tab, is_now, next_class, now_status};
pub use resolve::{
    course_color_index, is_lab_course, is_placeholder_subject, normalize_text, sanitize_note,
    title_case, COURSE_COLOR_COUNT, COURSE_NOTE_MAX_LEN,
};
pub use rows::{day_rows, DayRow, RowKind};
