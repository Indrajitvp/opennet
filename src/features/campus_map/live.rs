//! Live map (dev and debug builds only): the Map tab draws `map.js` and
//! `campus.geojson` fetched from a URL instead of the copies compiled into
//! the app, so style and map-data changes show on a phone without a rebuild.
//! Set under Settings → Developer tools → Live map URL; empty means off.
//!
//! - The URL must serve both files with CORS allowed (opennet-map's
//!   `just preview` does). On Android it must be `https://`: the app does not
//!   allow plain-HTTP traffic.
//! - Only the drawing changes. Where you are (zones, friends' places) still
//!   comes from the bundled map.
//! - If either file can't be loaded, the map says so and uses the bundled one.
//! - Never in the official app (`core::channel::DEVELOPER_TOOLS`), even if
//!   the setting was saved by a dev build.

const FILE: &str = "live-map-url";

/// The saved live map URL, without a trailing `/`; `None`: use the bundled map.
pub fn url() -> Option<String> {
    if !crate::core::channel::DEVELOPER_TOOLS {
        return None;
    }
    let dir = crate::ui::theme::prefs::data_dir()?;
    normalize(&std::fs::read_to_string(dir.join(FILE)).ok()?)
}

/// Saves the URL as typed (an empty or invalid one turns the live map off).
pub fn set_url(text: &str) {
    let Some(dir) = crate::ui::theme::prefs::data_dir() else {
        return;
    };
    let path = dir.join(FILE);
    let result = if text.trim().is_empty() {
        if path.exists() {
            std::fs::remove_file(&path)
        } else {
            Ok(())
        }
    } else {
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text.trim()))
    };
    if let Err(e) = result {
        log::warn!("map: could not save the live map URL: {e}");
    }
}

/// The saved text as typed, for the settings field.
pub fn saved_text() -> String {
    crate::ui::theme::prefs::data_dir()
        .and_then(|d| std::fs::read_to_string(d.join(FILE)).ok())
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// `http(s)://…` without a trailing `/`; anything else is `None`.
pub fn normalize(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches('/');
    let rest = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))?;
    (!rest.is_empty() && !t.contains(char::is_whitespace)).then(|| t.to_string())
}

/// The map script for the Map tab: the bundled `map.js` and map, or, with a
/// live URL, both fetched from it (falling back to the bundled ones).
/// `start_args` is the JSON of the options passed to `opennetMap.start`.
pub fn map_script(live: Option<&str>, map_js: &str, geojson: &str, start_args: &str) -> String {
    let Some(url) = live else {
        return format!(
            "{map_js}\nawait window.opennetMap.start(dioxus, {geojson}, {start_args});"
        );
    };
    let url = serde_json::to_string(url).unwrap_or_default();
    // A load error is reported just after "ready" (which would otherwise
    // replace the message at once); start() itself never returns.
    format!(
        "let live = null, liveError = null;
try {{
  const get = (f) => fetch({url} + '/' + f + '?t=' + Date.now(), {{ cache: 'no-store' }})
    .then((r) => (r.ok ? r.text() : Promise.reject(new Error(f + ': HTTP ' + r.status))));
  const [js, geo] = await Promise.all([get('map.js'), get('campus.geojson')]);
  live = {{ js, geo: JSON.parse(geo) }};
}} catch (e) {{
  liveError = 'Live map not loaded (' + (e && e.message ? e.message : e) + '); showing the built-in map';
}}
if (live) {{
  (0, eval)(live.js);
}} else {{
{map_js}
}}
const bridge = {{ send: (m) => {{
  dioxus.send(m);
  if (m.kind === 'ready' && liveError) {{ dioxus.send({{ kind: 'error', message: liveError }}); liveError = null; }}
}} }};
await window.opennetMap.start(bridge, live ? live.geo : {geojson}, {start_args});"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            normalize(" https://x.example/map/ "),
            Some("https://x.example/map".into())
        );
        assert_eq!(
            normalize("http://localhost:8765"),
            Some("http://localhost:8765".into())
        );
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("https://"), None);
        assert_eq!(normalize("x.example"), None);
        assert_eq!(normalize("https://a b"), None);
    }

    #[test]
    fn script_without_live_url_is_the_bundled_one() {
        let s = map_script(None, "MAPJS", "{}", "{\"a\":1}");
        assert_eq!(
            s,
            "MAPJS\nawait window.opennetMap.start(dioxus, {}, {\"a\":1});"
        );
    }

    #[test]
    fn script_with_live_url_falls_back() {
        let s = map_script(Some("https://x.example"), "MAPJS", "{}", "{}");
        assert!(s.contains("fetch(\"https://x.example\" + '/' + f"));
        assert!(s.contains("} else {\nMAPJS\n}"));
        assert!(s.contains("start(bridge, live ? live.geo : {}, {});"));
    }
}
