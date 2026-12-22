//! Composed components: reusable arrangements of several primitives that
//! recur across features. Atoms live in `crate::ui::primitives`.
//!
//! - `AsyncView`       loading / empty / error / content switch for one data source
//! - `DataTable`       header + rows, sticky header, column alignment, compact mode
//! - `StatGrid`        grid of StatTiles (CGPA/today/fee, present/absent/total)
//! - `KeyValueList`    card of label → value rows (details sheets, profile)
//! - `ChipRow`         horizontally scrolling filter/tag chips (single or multi select)
//! - `GroupedList`     list with sticky group headers (days, months, semesters)
//! - `DateHeader`      date + weekday + optional note/summary line
//! - `ExpandableCard`  card with a collapsed summary and expandable detail
//! - `ActionMenu`      overflow menu as a bottom sheet of ListRows
//! - `LinkGrid`        grid of icon + label navigation tiles
//! - `ThemeModePicker` Light / Dark / Auto segmented control
//! - `ThemeFamilyPicker` colour theme tiles (interim, until the gallery)

pub mod action_menu;
pub mod async_view;
pub mod chip_row;
pub mod data_table;
pub mod date_header;
pub mod expandable_card;
pub mod grouped_list;
pub mod key_value_list;
pub mod link_grid;
pub mod stat_grid;
pub mod theme_mode_picker;

pub use action_menu::{ActionMenu, MenuItem};
pub use async_view::{AsyncView, LoadPhase};
pub use chip_row::{ChipOption, ChipRow};
pub use data_table::{
    Cell, CellCtx, ColAlign, ColWidth, Column, DataTable, RowGroup, RowTone, SortDir, SortState,
    TableRow,
};
pub use date_header::DateHeader;
pub use expandable_card::ExpandableCard;
pub use grouped_list::GroupedList;
pub use key_value_list::{KeyValue, KeyValueList};
pub use link_grid::{LinkGrid, LinkTile};
pub use stat_grid::{StatGrid, StatItem};
pub use theme_mode_picker::{ThemeFamilyPicker, ThemeModePicker};
