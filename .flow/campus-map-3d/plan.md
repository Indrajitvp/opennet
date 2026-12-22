# Campus map: richer 3D buildings, info cards and a tour

OpenNet's map is already offline and GPS-true, but its buildings read as plain boxes next to the SASTRA 3D guide. This run makes the buildings look like the real ones: window rows, solar roofs, flags and curved wings. Tapping a building opens a card that says what it is and how far away it is, and a guided tour flies through the main places. Positions keep coming from OpenNet's surveyed GeoJSON and the phone's GPS. Nothing is taken from the guide's code.

## Source items

1. (found-2026-12-22) Richer 3D buildings in the style of the SASTRA 3D guide → **phase**
2. (found-2026-12-22) Building info card plus a guided tour → **phase**
3. (found-2026-12-22) Search, walk routes, walk mode → **deferred** (user: "these two first")

## Decisions

- Geo precision → our GeoJSON plus GPS. The surveyed opennet-map data stays the source of truth, and alignment is checked against GPS fixes and imagery (user choice).
- Renderer → three.js (user choice, 2026-12-22). A MapLibre custom layer shares the map's WebGL context, so buildings stay GPS-true while MapLibre keeps the ground, roads, labels, GPS and zones. three.js 0.188.0 ships ESM only and the app evals scripts, so a tree-shaken IIFE bundle (esbuild, `window.THREE`) is vendored in `assets/map/vendor/` with its MIT licence, the version and a one-line rebuild recipe.
- Building geometry → generated at load time from our own footprints and properties (`levels`, `height`, `roof`, `roof_detail`, `dome`, `class`). No hand-made models and nothing from the guide.
- Cost guard → one merged mesh per material, shared textures, no shadow maps or post-processing. three.js draws from zoom 16 up and MapLibre extrusions draw below that. A `?gfx=low` flag, or MapLibre extrusions as the fallback when WebGL2 or the bundle fails.
- Branch → new `feat/campus-map-3d` off the current HEAD (user choice).
- Reference use → visual and feature reference only. Its obfuscated code is not unpacked and its geometry is not copied.
- Card content → name, kind, floors or height, footprint area, straight-line distance and an estimated walk (1.3 × straight line at 80 m/min), plus an optional `about` text when the data has one (default).
- Tour stops → buildings marked `important` in the GeoJSON, in data order (default).

## Likely failures

- Sample GeoJSON only (no private data) → map and card still work, with no extras and no tour stops (Phase 1, 2)
- Low-end phone frame rate → merged meshes, no shadows, three.js only from zoom 16, `gfx=low` falls back to extrusions; frame time is logged in the harness (Phase 1)
- three.js fails to load or no WebGL2 → MapLibre extrusions stay as they are today (Phase 1)
- Taps go to three.js meshes → selection still uses MapLibre feature queries on a hidden-but-queryable layer (Phase 1)
- No GPS fix or off campus → the card shows "distance unknown" instead of a huge or zero distance (Phase 2)
- Tapping a building while the simulator long-press is active → a tap opens the card and a long-press still teleports (Phase 2)
- Dark theme → the new patterns and card follow the night palette (Phase 1, 2)

## Phase 1 — Richer buildings
Status: pending
Tasks: 1
Files: assets/map/vendor/three.iife.js (+ LICENSE, VERSION), assets/map/buildings3d.js (new), assets/map/map.js, src/features/campus_map/ui/map_view.rs, LICENSE, docs/campus-map.md
Risky: yes. A new rendering path, phone frame rate, and a ~0.5 MB vendored bundle.
Scope: Close up, buildings look like real buildings: cream walls with window grids per floor (lit at night), tiled and sloped roofs, solar panels, smooth domes, the temple tower, a flag at the main building, with soft sun shading. A three.js custom layer builds merged meshes from the footprints. It hides the MapLibre building extrusion layers when active, keeps highlight and selection working, follows the theme (light and dark), and falls back to the old extrusions on failure.
Done when: on the real data at zoom 17–19 the buildings render through three.js with walls, windows, roofs and domes; selection and highlight still work; light and dark both look right; there are no console errors; the fallback works with three.js blocked; `just check` is green; desktop and phone screenshots are taken.

## Phase 2 — Info card and tour
Status: pending
Tasks: 2
Files: assets/map/map.js, src/features/campus_map/ui/map_view.rs, a new ui/building_card.rs, src/features/campus_map/zones.rs (distance helper, tested)
Risky: no
Scope: Tapping a building opens a card with its name, what it is, floors and distance, plus a "Tour" button that flies the camera through the main places one by one. In code, the JS sends a `{tap, id}` message, Rust looks up the zone and computes the distance (a tested helper), the Dioxus card shows it, and the tour is a camera sequence over the `important` features.
Done when: tapping any building opens the right card, the tour visits every important stop and can be stopped, and `just check` is green with new unit tests for the distance and walk-time helper.
