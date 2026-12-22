# Campus map: OpenNet today vs the SASTRA 3D guide

## The SASTRA 3D guide (reference only)
- A single ~860 KB HTML page. About 730 KB of it is packed, obfuscated script, rebuilt at load time from numbered chunks. It loads nothing else: no tiles, no GeoJSON, no glTF, no fetch. The scene is procedural ("Loading Procedural Core", "Interactive Digital Twin Engine").
- No geolocation/watchPosition in the page: it does not place the viewer by GPS. Distance and walk time are estimates ("Est. Walk").
- Features seen in a headless render (screenshot kept outside the repo): isometric 3D with hand-styled buildings (domes, window rows, solar panels on roofs, curved wings, tiled roofs), low-poly trees, football ground and courts with markings, roads with lane lines, a flag, sky. Also: Tamil and English building and room search (`/` hotkey, voice), "From: Main Gate" routing, Walk mode with an on-screen joystick, a Grand Tour, a cinematic idle orbit, a Names toggle, day/night, fullscreen, compass, and per-building panels (labs, classrooms, elevation, built area, walking distance, events feed placeholder). It warns that phones with under 6 GB of RAM may lag.
- Decision: do not de-obfuscate it or lift its geometry or coordinates. It is used as a visual and feature reference only. "Geo precision" comes from OpenNet's own surveyed GeoJSON (private opennet-map repo) plus open data, checked against GPS.

## OpenNet today
- `src/features/campus_map/`: MapLibre GL 5.24.1 in a WebView, offline, with GeoJSON embedded at build time (`assets/map/campus.geojson`, private, from `tools/fetch-map.sh`; otherwise `campus.sample.geojson`, the outline only).
- Rust handles zone matching (`zones.rs`, point-in-polygon plus 30–40 m snap), smoothing (`tracker.rs`), the simulator (`sim.rs`), and friends via grid spots (`grid.rs`, `presence.rs`).
- `assets/map/map.js` (68 KB) already draws 2.5D: fill-extrusion buildings, with `height` or `levels`×3.5 m, patterned walls, roof slabs, roof extras from survey properties, tiered hemisphere domes, trees, pitch stripes, a night set with lit windows, and the theme palette.
- Verify command: `just check` (cargo fmt --check, clippy -D warnings, cargo test).
- The repo is on branch `feat/opennet-themes`, not main. `.flow/ux-polish/` is untracked.

## Gap (what the reference has that OpenNet lacks)
Building search (including Tamil names), A→B walking routes with times, building info cards, a guided tour, richer per-building 3D detail and window rhythm, a walk/first-person camera, and road markings.
