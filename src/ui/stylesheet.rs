//! Assembles the single global stylesheet injected once by the app root.
//!
//! Each primitive/layout file owns a `pub(crate) const CSS: &str` with its own
//! `ui-*` classes; this module concatenates them so there is exactly one
//! `<style>` element and no per-render string building.

use std::sync::LazyLock;

use dioxus::prelude::*;

use super::layout::{
    crash_screen, offline_banner, pull_refresh, screen, shell, tab_bar, toast_host, top_bar,
};
use super::patterns::data_table::{body as table_body, header as table_header, table};
use super::patterns::{
    action_menu, chip_row, date_header, expandable_card, grouped_list, key_value_list, link_grid,
    stat_grid, theme_mode_picker,
};
use super::primitives::{
    avatar, badge, banner, button, card, chip, confirm_dialog, count_badge, empty_state, fab, grid,
    icon, list_row, progress_bar, progress_ring, section, section_header, segmented_bar, sheet,
    skeleton, spinner, stack, stat_tile, stepper, switch, tabs, text, text_field, toast,
};
use super::theme::css::theme_css;

/// Base reset + native-app feel shared by every page: no tap highlight, no
/// text selection on chrome, no overscroll bounce, inputs >= 16px to stop
/// webview zoom, `env(safe-area-inset-*)` exposed as `--safe-*` vars, press
/// feedback, hidden scrollbars, easing tokens (`--ease-out` enter,
/// `--ease-std` state change, `--ease-in` exit) and reduced-motion support.
pub(crate) const BASE_CSS: &str = "*,*::before,*::after{box-sizing:border-box}\
:root{--ease-out:cubic-bezier(.05,.7,.1,1);--ease-std:cubic-bezier(.2,0,0,1);--ease-in:cubic-bezier(.3,0,.8,.15);--safe-top:env(safe-area-inset-top,0px);--safe-right:env(safe-area-inset-right,0px);--safe-bottom:env(safe-area-inset-bottom,0px);--safe-left:env(safe-area-inset-left,0px)}\
html,body{margin:0;padding:0;height:100%;overflow:hidden;overscroll-behavior:none;background:var(--c-bg)}\
body{font-family:'Urbanist',system-ui,-apple-system,'Segoe UI',Roboto,'Helvetica Neue',sans-serif;font-size:var(--fs-md);line-height:1.45;color:var(--c-text);-webkit-font-smoothing:antialiased;-moz-osx-font-smoothing:grayscale;-webkit-text-size-adjust:100%;text-size-adjust:100%;-webkit-tap-highlight-color:transparent;-webkit-touch-callout:none;touch-action:manipulation;user-select:none;-webkit-user-select:none;font-variant-numeric:tabular-nums}\
#main{height:100%}\
.ui-theme{position:fixed;inset:0;display:flex;flex-direction:column;background:var(--c-bg);color:var(--c-text);transition:background-color 200ms ease,color 200ms ease}\
h1,h2,h3,h4,p{margin:0}\
button{font:inherit;color:inherit;background:none;border:0;padding:0;margin:0;cursor:pointer;-webkit-appearance:none;appearance:none}\
input,textarea,select{font:inherit;font-size:max(16px,1em);color:inherit;user-select:text;-webkit-user-select:text}\
img,svg{display:block}\
::-webkit-scrollbar{width:0;height:0}\
*{scrollbar-width:none}\
:focus{outline:none}\
:focus-visible{outline:2px solid var(--c-primary);outline-offset:2px}\
.ui-press{transition:transform 120ms ease,background-color 160ms ease}\
.ui-press:active:not(:disabled):not(.ui-row){transform:scale(0.97)}\
@media (prefers-reduced-motion: reduce){*,*::before,*::after{animation-duration:1ms!important;animation-delay:0s!important;animation-iteration-count:1!important;transition-duration:1ms!important;transition-delay:0s!important}}";

/// Every component stylesheet, in a stable order (base and theme first).
const PARTS: &[&str] = &[
    BASE_CSS,
    // primitives
    text::CSS,
    icon::CSS,
    stack::CSS,
    grid::CSS,
    card::CSS,
    section::CSS,
    section_header::CSS,
    list_row::CSS,
    button::CSS,
    spinner::CSS,
    empty_state::CSS,
    banner::CSS,
    toast::CSS,
    text_field::CSS,
    sheet::CSS,
    confirm_dialog::CSS,
    badge::CSS,
    progress_bar::CSS,
    progress_ring::CSS,
    stat_tile::CSS,
    tabs::CSS,
    avatar::CSS,
    chip::CSS,
    count_badge::CSS,
    fab::CSS,
    segmented_bar::CSS,
    skeleton::CSS,
    stepper::CSS,
    switch::CSS,
    // patterns
    link_grid::CSS,
    action_menu::CSS,
    chip_row::CSS,
    date_header::CSS,
    expandable_card::CSS,
    grouped_list::CSS,
    key_value_list::CSS,
    stat_grid::CSS,
    table::CSS,
    table_header::CSS,
    table_body::CSS,
    theme_mode_picker::CSS,
    // layout
    shell::CSS,
    screen::CSS,
    pull_refresh::CSS,
    top_bar::CSS,
    tab_bar::CSS,
    toast_host::CSS,
    offline_banner::CSS,
    crash_screen::CSS,
    // motion last: its entrance rules wrap everything above
    super::motion::CSS,
];

/// Urbanist variable font (OFL, `assets/fonts/OFL.txt`), bundled so the app
/// stays offline; embedded as a data URI because assets are compiled in.
const URBANIST_TTF: &[u8] = include_bytes!("../../assets/fonts/Urbanist.ttf");

fn font_face_css() -> String {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(URBANIST_TTF);
    format!(
        "@font-face{{font-family:'Urbanist';font-style:normal;font-weight:100 900;font-display:swap;src:url(data:font/ttf;base64,{b64}) format('truetype')}}"
    )
}

static STYLESHEET: LazyLock<String> = LazyLock::new(|| {
    let mut css = font_face_css();
    css.push_str(&theme_css());
    for part in PARTS {
        css.push_str(part);
    }
    css
});

/// Returns the full stylesheet: theme/metric variable blocks + base + every
/// primitive/pattern/layout `CSS` constant, in a stable order.
pub fn full_stylesheet() -> String {
    STYLESHEET.clone()
}

/// Injects the stylesheet once (built on first use) as a `style` element.
#[component]
pub fn GlobalStyles() -> Element {
    rsx! {
        style { dangerous_inner_html: STYLESHEET.as_str() }
    }
}
