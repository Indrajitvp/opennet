//! Header row of `DataTable`.

use super::model::{ColAlign, Column, SortDir, SortState};
use dioxus::prelude::*;

/// CSS class suffix for a column alignment.
pub(super) fn align_class(align: ColAlign) -> &'static str {
    match align {
        ColAlign::Start => "ui-tbl--start",
        ColAlign::Center => "ui-tbl--center",
        ColAlign::End => "ui-tbl--end",
    }
}

/// Row of visible column titles (Label text style, `surface_alt` fill,
/// alignment per column). Sticky at the top of the nearest scroll container
/// (below the TopBar) when `sticky`. Sortable headers are buttons (≥ 44px hit
/// area) showing ▲/▼ for the active column with `aria-sort`; a tap emits
/// `on_sort(column.key)` — the caller decides the new `SortState`.
#[component]
pub fn TableHeader(
    columns: Vec<Column>,
    template: String,
    sticky: bool,
    sort: Option<SortState>,
    on_sort: Option<EventHandler<&'static str>>,
) -> Element {
    // `template` is applied by the table root; kept so a header can also be
    // used on its own grid.
    let _ = &template;
    let row_class = if sticky {
        "ui-tbl__hrow ui-tbl__hrow--sticky"
    } else {
        "ui-tbl__hrow"
    };
    rsx! {
        div { class: row_class, role: "row",
            for col in columns.iter() {
                {
                    let active = sort.filter(|s| s.column == col.key);
                    let aria_sort = match active.map(|s| s.dir) {
                        Some(SortDir::Asc) => "ascending",
                        Some(SortDir::Desc) => "descending",
                        None => "none",
                    };
                    let arrow = match active.map(|s| s.dir) {
                        Some(SortDir::Asc) => "\u{25B2}",
                        Some(SortDir::Desc) => "\u{25BC}",
                        None => "",
                    };
                    let class = format!("ui-tbl__h {}", align_class(col.align));
                    let key = col.key;
                    let tappable = col.sortable && on_sort.is_some();
                    rsx! {
                        if tappable {
                            button {
                                key: "{col.key}",
                                class: "{class} ui-tbl__h--sort ui-press",
                                role: "columnheader",
                                "aria-sort": aria_sort,
                                onclick: move |_| {
                                    if let Some(h) = &on_sort {
                                        h.call(key);
                                    }
                                },
                                span { class: "ui-tbl__h-text", "{col.title}" }
                                span { class: "ui-tbl__arrow", "aria-hidden": "true", "{arrow}" }
                            }
                        } else {
                            div {
                                key: "{col.key}",
                                class: "{class}",
                                role: "columnheader",
                                "aria-sort": if col.sortable { aria_sort },
                                span { class: "ui-tbl__h-text", "{col.title}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) const CSS: &str = ".ui-tbl__hrow{display:contents}.ui-tbl__h{display:flex;align-items:center;gap:var(--space-xs);min-width:0;min-height:var(--m-touch-min);padding:0 var(--space-md);background:var(--c-surface-alt);color:var(--c-text-muted);font-size:var(--fs-xs);font-weight:600;text-transform:uppercase;letter-spacing:.06em;text-align:left}.ui-tbl__h-text{min-width:0;overflow-wrap:anywhere}.ui-tbl__hrow--sticky .ui-tbl__h{position:sticky;top:0;z-index:3}.ui-tbl__h--sort{cursor:pointer;color:var(--c-text-secondary)}.ui-tbl__arrow{font-size:9px;color:var(--c-emphasis)}.ui-tbl--center{justify-content:center;text-align:center}.ui-tbl--end{justify-content:flex-end;text-align:right}.ui-tbl--start{justify-content:flex-start}";
