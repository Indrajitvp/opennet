//! Body of `DataTable`: group headers, rows, expanded detail, skeleton rows.

use super::header::align_class;
use super::model::{Cell, Column};
use super::rows::{CellCtx, RowGroup, RowTone, TableRow};
use crate::ui::primitives::{Badge, Skeleton};
use dioxus::prelude::*;

/// Shared render settings passed from `DataTable` to the body parts.
#[derive(Clone, PartialEq)]
pub struct BodyCtx {
    /// Visible columns with their index into the full list (for `cells`).
    pub columns: Vec<(usize, Column)>,
    pub template: String,
    pub compact: bool,
    pub dense: bool,
    pub expanded: Vec<String>,
    pub render_cell: Option<Callback<CellCtx, Element>>,
    pub render_expanded: Option<Callback<String, Element>>,
    pub on_row_click: Option<EventHandler<String>>,
}

fn tone_class(tone: RowTone) -> &'static str {
    match tone {
        RowTone::Normal => "",
        RowTone::Dimmed => " ui-tbl__row--dimmed",
        RowTone::Highlight => " ui-tbl__row--highlight",
        RowTone::Accent => " ui-tbl__row--accent",
    }
}

/// One group: header (unless `label` is empty for the single implicit
/// group) followed by its rows. Header sticks just below the column header
/// when `sticky`.
#[component]
pub fn GroupSection(
    group: RowGroup,
    ctx: BodyCtx,
    sticky: bool,
    render_group_header: Option<Callback<RowGroup, Element>>,
) -> Element {
    let show_header = !group.label.is_empty() || render_group_header.is_some();
    let wrap = if sticky {
        "ui-tbl__group-wrap ui-tbl__group-wrap--sticky"
    } else {
        "ui-tbl__group-wrap"
    };
    rsx! {
        div { class: "ui-tbl__group", role: "rowgroup",
            if show_header {
                div { class: wrap,
                    if let Some(cb) = render_group_header {
                        {cb.call(group.clone())}
                    } else {
                        DefaultGroupHeader { group: group.clone() }
                    }
                }
            }
            for row in group.rows.iter() {
                BodyRow { key: "{row.key}", row: row.clone(), ctx: ctx.clone() }
            }
        }
    }
}

/// Default group header: label (Label style) + caption on the right,
/// tone-tinted for Highlight/Accent. Spans all columns.
#[component]
pub fn DefaultGroupHeader(group: RowGroup) -> Element {
    let class = match group.tone {
        RowTone::Highlight | RowTone::Accent => "ui-tbl__ghead ui-tbl__ghead--accent",
        RowTone::Dimmed => "ui-tbl__ghead ui-tbl__ghead--dim",
        RowTone::Normal => "ui-tbl__ghead",
    };
    rsx! {
        div { class,
            span { class: "ui-tbl__ghead-label", "{group.label}" }
            if let Some(c) = &group.caption {
                span { class: "ui-tbl__ghead-caption", "{c}" }
            }
        }
    }
}

/// One row: cells via `render_cell` when set, else built-in `cells`
/// (missing → `Cell::Empty`); tone class applied to the whole row. Pressable
/// (role=button, `aria-expanded`) when `on_row_click` is set; the expanded
/// detail renders below, spanning all columns, via `render_expanded(key)`.
/// Gets `id="row-<key>"` for `scroll_to`.
#[component]
pub fn BodyRow(row: TableRow, ctx: BodyCtx) -> Element {
    let is_open = ctx.expanded.contains(&row.key);
    let pressable = ctx.on_row_click.is_some();
    let mut class = format!("ui-tbl__row{}", tone_class(row.tone));
    if pressable {
        class.push_str(" ui-tbl__row--press");
    }
    if ctx.dense {
        class.push_str(" ui-tbl__row--dense");
    }
    let key = row.key.clone();
    rsx! {
        div {
            class,
            id: "row-{row.key}",
            role: if pressable { "button" } else { "row" },
            "aria-expanded": if pressable { if is_open { "true" } else { "false" } },
            onclick: move |_| {
                if let Some(h) = &ctx.on_row_click {
                    h.call(key.clone());
                }
            },
            for (idx , col) in ctx.columns.iter() {
                div {
                    key: "{col.key}",
                    class: "ui-tbl__cell {align_class(col.align)}",
                    role: "cell",
                    if let Some(render) = &ctx.render_cell {
                        {render.call(CellCtx {
                            row_key: row.key.clone(),
                            column: col.key,
                            compact: ctx.compact,
                        })}
                    } else {
                        {builtin_cell(row.cells.get(*idx).unwrap_or(&Cell::Empty))}
                    }
                }
            }
            if is_open {
                if let Some(render) = &ctx.render_expanded {
                    div { class: "ui-tbl__detail", {render.call(row.key.clone())} }
                }
            }
        }
    }
}

fn builtin_cell(cell: &Cell) -> Element {
    match cell {
        Cell::Text(t) => rsx! {
            span { class: "ui-tbl__text", "{t}" }
        },
        Cell::Stacked { primary, secondary } => rsx! {
            span { class: "ui-tbl__text ui-tbl__primary", "{primary}" }
            span { class: "ui-tbl__secondary", "{secondary}" }
        },
        Cell::Badge { label, tone } => rsx! {
            Badge { label: label.clone(), tone: *tone }
        },
        Cell::Toned { text, tone } => rsx! {
            span { class: "ui-tbl__text", style: "color:{tone.text_var()}", "{text}" }
        },
        Cell::Empty => rsx! {},
    }
}

/// `count` Skeleton rows matching the column template (row-height aware).
#[component]
pub fn SkeletonRows(count: usize, ctx: BodyCtx) -> Element {
    let height = if ctx.dense { 12 } else { 14 };
    rsx! {
        div { class: "ui-tbl__group", role: "rowgroup", "aria-busy": "true",
            for i in 0..count {
                div {
                    key: "{i}",
                    class: if ctx.dense { "ui-tbl__row ui-tbl__row--dense" } else { "ui-tbl__row" },
                    role: "row",
                    for (_ , col) in ctx.columns.iter() {
                        div {
                            key: "{col.key}",
                            class: "ui-tbl__cell {align_class(col.align)}",
                            role: "cell",
                            Skeleton { width: "70%", height }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-tbl__group,.ui-tbl__row{display:contents}.ui-tbl__group-wrap{grid-column:1/-1}.ui-tbl__group-wrap--sticky{position:sticky;top:var(--tbl-sticky-top,0px);z-index:2}.ui-tbl__ghead{display:flex;align-items:baseline;justify-content:space-between;gap:var(--space-sm);padding:var(--space-sm) var(--space-md);background:var(--c-bg);color:var(--c-text-secondary);font-size:var(--fs-sm);font-weight:700}.ui-tbl__ghead--accent{color:var(--c-emphasis)}.ui-tbl__ghead--dim{color:var(--c-text-muted)}.ui-tbl__ghead-caption{font-weight:500;color:var(--c-text-muted)}.ui-tbl__cell{display:flex;flex-direction:column;justify-content:center;gap:2px;min-width:0;min-height:var(--m-table-row-h);padding:var(--space-sm) var(--space-md);background:var(--c-surface);border-top:1px solid var(--c-border);font-size:var(--fs-md);overflow-wrap:anywhere}.ui-tbl__cell.ui-tbl--start{align-items:flex-start}.ui-tbl__cell.ui-tbl--center{align-items:center}.ui-tbl__cell.ui-tbl--end{align-items:flex-end;font-variant-numeric:tabular-nums}.ui-tbl__row--dense .ui-tbl__cell{min-height:var(--m-table-row-h-compact);padding-top:var(--space-xs);padding-bottom:var(--space-xs);font-size:var(--fs-sm)}.ui-tbl__primary{font-weight:600}.ui-tbl__secondary{font-size:var(--fs-sm);color:var(--c-text-muted)}.ui-tbl__row--dimmed .ui-tbl__cell{color:var(--c-text-muted)}.ui-tbl__row--highlight .ui-tbl__cell{background:var(--c-surface-alt);font-weight:600}.ui-tbl__row--accent .ui-tbl__cell:first-child{box-shadow:inset 3px 0 0 var(--c-primary)}.ui-tbl__row--press{cursor:pointer}.ui-tbl__row--press:active .ui-tbl__cell{background:var(--c-surface-alt)}.ui-tbl--striped .ui-tbl__row:nth-child(even) .ui-tbl__cell{background:var(--c-surface-alt)}.ui-tbl--sticky-first .ui-tbl__cell:first-child,.ui-tbl--sticky-first .ui-tbl__h:first-child{position:sticky;left:0;z-index:1}.ui-tbl__detail{grid-column:1/-1;padding:var(--space-md);background:var(--c-surface);border-top:1px solid var(--c-border);font-weight:400}";
