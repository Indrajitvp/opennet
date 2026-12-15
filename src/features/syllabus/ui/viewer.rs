//! Syllabus viewer, pushed from Courses.
//!
//! The PDF comes from sastrakit's store, so it opens offline. Android's
//! `WebView` cannot show PDFs, so the pages are drawn by Android's own
//! `PdfRenderer` through the `OpennetAndroid` bridge (android/MainActivity.kt)
//! and shown as images. Desktop hands the file to the system PDF viewer.

use dioxus::prelude::*;
use serde::Deserialize;

use crate::features::auth::use_auth;
use crate::features::syllabus::service;
use crate::ui::layout::{Screen, TopBar};
use crate::ui::primitives::{
    Banner, Button, ButtonVariant, Card, EmptyState, IconName, Skeleton, Stack, Text,
};
use crate::ui::theme::{Space, Tone};

#[derive(Clone, PartialEq)]
enum Load {
    Loading,
    /// Not stored yet; `Some` after a download attempt failed.
    Missing(Option<String>),
    Failed(String),
    Ready {
        path: String,
        size: u64,
        revision: u32,
    },
}

/// One message from the page-rendering script.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum RenderMsg {
    Count(u32),
    Page(String),
    Error(String),
}

#[component]
pub fn SyllabusViewerScreen(code: String) -> Element {
    let auth = use_auth();
    let mut load = use_signal(|| Load::Loading);
    let mut downloading = use_signal(|| false);

    let read_code = code.clone();
    let mut read = move || {
        let Some(kit) = auth.kit() else {
            load.set(Load::Failed("Your portal session isn't available.".into()));
            return;
        };
        load.set(match service::pdf(&kit, &read_code) {
            Err(e) => Load::Failed(e),
            Ok(None) => Load::Missing(None),
            Ok(Some(view)) => match service::file_for(&view) {
                Ok(path) => Load::Ready {
                    path: path.to_string_lossy().into_owned(),
                    size: view.meta.size,
                    revision: view.meta.revision,
                },
                Err(e) => Load::Failed(e),
            },
        });
    };
    use_hook({
        let mut read = read.clone();
        move || read()
    });

    let dl_code = code.clone();
    let mut download = move |()| {
        let Some(kit) = auth.kit() else { return };
        let code = dl_code.clone();
        let mut read = read.clone();
        downloading.set(true);
        spawn(async move {
            match service::fetch_missing(&kit, &code).await {
                Ok(()) => read(),
                Err(e) => load.set(Load::Missing(Some(e))),
            }
            // Still not stored (e.g. no syllabus uploaded for this course).
            if matches!(*load.peek(), Load::Missing(None)) {
                load.set(Load::Missing(Some(
                    "The portal has no syllabus for this course yet.".into(),
                )));
            }
            downloading.set(false);
        });
    };

    let body = match load() {
        Load::Loading => rsx! { Card { Skeleton { height: 48, lines: 6 } } },
        Load::Failed(e) => rsx! {
            EmptyState {
                icon: IconName::Alert,
                title: "Couldn't open the syllabus",
                message: e,
                tone: Tone::Danger,
            }
        },
        Load::Missing(err) => rsx! {
            EmptyState {
                icon: IconName::FileText,
                title: "Syllabus not downloaded",
                message: err.unwrap_or_else(|| {
                    "Syllabi download after your courses sync. Download it now to keep it offline.".into()
                }),
                tone: Tone::Neutral,
                action_label: if downloading() { "Downloading…" } else { "Download" },
                on_action: move |()| {
                    if !*downloading.peek() {
                        download(());
                    }
                },
            }
        },
        Load::Ready {
            path,
            size,
            revision,
        } => rsx! {
            PdfBody { key: "{path}", path, size, revision }
        },
    };

    rsx! {
        Screen {
            header: rsx! { TopBar { title: "{code}", back: true } },
            {body}
        }
    }
}

#[component]
fn PdfBody(path: String, size: u64, revision: u32) -> Element {
    let info = if revision > 1 {
        format!(
            "Saved on this device · {} · updated {} times",
            service::size_label(size),
            revision - 1
        )
    } else {
        format!("Saved on this device · {}", service::size_label(size))
    };
    rsx! { PdfView { path, info } }
}

/// A PDF file: its pages drawn inline on Android, an "Open PDF" button on
/// desktop. `info` is the caption above it. Also used by Profile for the
/// virtual ID card. Key it by the file's version: the pages are drawn once
/// per mount.
#[component]
pub fn PdfView(path: String, info: String) -> Element {
    if cfg!(target_os = "android") {
        rsx! { AndroidPages { path, info } }
    } else {
        rsx! { DesktopOpen { path, info } }
    }
}

/// Renders every page through the bridge, one at a time, appending each as
/// it arrives so the first page shows at once.
#[component]
fn AndroidPages(path: String, info: String) -> Element {
    let mut pages = use_signal(Vec::<String>::new);
    let mut total = use_signal(|| None::<u32>);
    let mut error = use_signal(|| None::<String>);
    let mut zoomed = use_signal(|| false);

    use_hook(move || {
        let args = serde_json::to_string(&path).unwrap_or_default();
        spawn(async move {
            let mut eval = document::eval(&format!(
                "const path = {args};
                 const bridge = window.OpennetAndroid;
                 if (!bridge || !bridge.pdfPageCount) {{
                   dioxus.send(JSON.stringify({{ error: 'This build cannot show PDFs.' }}));
                 }} else {{
                   const width = Math.min(2000, Math.round(window.innerWidth * (window.devicePixelRatio || 1) * 1.5));
                   const n = bridge.pdfPageCount(path);
                   if (n < 0) {{
                     dioxus.send(JSON.stringify({{ error: 'The PDF could not be read.' }}));
                   }} else {{
                     dioxus.send(JSON.stringify({{ count: n }}));
                     for (let i = 0; i < n; i++) {{
                       await new Promise((r) => setTimeout(r, 0));
                       const url = bridge.pdfPage(path, i, width);
                       if (!url) {{
                         dioxus.send(JSON.stringify({{ error: 'Page ' + (i + 1) + ' could not be drawn.' }}));
                         break;
                       }}
                       dioxus.send(JSON.stringify({{ page: url }}));
                     }}
                   }}
                 }}"
            ));
            while let Ok(raw) = eval.recv::<String>().await {
                match serde_json::from_str::<RenderMsg>(&raw) {
                    Ok(RenderMsg::Count(n)) => total.set(Some(n)),
                    Ok(RenderMsg::Page(url)) => pages.write().push(url),
                    Ok(RenderMsg::Error(e)) => {
                        error.set(Some(e));
                        break;
                    }
                    Err(e) => {
                        error.set(Some(e.to_string()));
                        break;
                    }
                }
                if total().is_some_and(|n| pages.peek().len() >= n as usize) {
                    break;
                }
            }
        });
    });

    let width = if zoomed() { "200%" } else { "100%" };
    let loading = error().is_none() && total().is_none_or(|n| pages.read().len() < n as usize);
    rsx! {
        Stack { gap: Space::Md,
            div { style: "display:flex;align-items:center;justify-content:space-between;gap:12px",
                Text { muted: true, "{info}" }
                Button {
                    variant: ButtonVariant::Secondary,
                    label: if zoomed() { "Fit width" } else { "Zoom" },
                    onclick: move |_| zoomed.toggle(),
                }
            }
            if let Some(e) = error() {
                Banner { tone: Tone::Danger, message: e }
            }
            div { style: "overflow-x:auto;-webkit-overflow-scrolling:touch",
                div { style: "width:{width};display:flex;flex-direction:column;gap:8px",
                    for (i, url) in pages.read().iter().enumerate() {
                        img {
                            key: "{i}",
                            src: "{url}",
                            alt: "Page {i + 1}",
                            style: "width:100%;display:block;background:#fff;border-radius:4px;box-shadow:0 1px 3px rgba(0,0,0,.15)",
                        }
                    }
                }
            }
            if loading {
                Card { Skeleton { height: 48, lines: 4 } }
            }
        }
    }
}

#[component]
fn DesktopOpen(path: String, info: String) -> Element {
    let mut error = use_signal(|| None::<String>);
    rsx! {
        Stack { gap: Space::Md,
            Card {
                Stack { gap: Space::Sm,
                    Text { muted: true, "{info}" }
                    Button {
                        label: "Open PDF",
                        icon: IconName::FileText,
                        onclick: move |_| {
                            let opened = url::Url::from_file_path(&path)
                                .map_err(|()| "Bad file path.".to_string())
                                .and_then(|u| webbrowser::open(u.as_str()).map_err(|e| e.to_string()));
                            error.set(opened.err());
                        },
                    }
                }
            }
            if let Some(e) = error() {
                Banner { tone: Tone::Danger, message: e }
            }
        }
    }
}
