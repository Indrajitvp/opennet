//! Timetable UI. Components only: they read `state` and call its actions;
//! no time logic or IO here. Built on the shared design system in `crate::ui`.

pub mod alerts_sheet; // bell button: class alerts (which class, days, when, message)
pub mod batch_sheet;
pub mod course_note_sheet;
pub mod day_note;
pub mod day_order_sheet;
pub mod day_tabs;
pub mod day_view;
pub mod free_card;
pub mod header;
pub mod now_banner;
pub mod screen;
pub mod slot_editor_sheet;
pub mod states;
pub mod today_card;
