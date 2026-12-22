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
- Cost guard → one merged mesh per material, shared textures, no shadow maps or post-processing. three.js draws from zoom 16 up and MapLibre extrusions draw below that. Rust passes `opts.buildings3d` (default on). If the bundle fails to load, three.js throws, or the context is lost, the MapLibre extrusions come back as they are today (MapLibre 5 already needs WebGL2, so that is not a separate case).
- Geo precision → three.js vertices are placed with MapLibre's own `MercatorCoordinate` around a campus-local origin (no float32 jitter), so a building's walls sit on its MapLibre ground footprint to within 0.5 m. The harness checks this.
- Load order → `assets/map/vendor/three.iife.js` and `assets/map/buildings3d.js` are embedded with `include_str!` and evaled once behind a flag, like `MAPLIBRE_LOADED`. `start()` waits for `window.THREE` with a timeout and falls back. Live-map mode keeps using the embedded `buildings3d.js` (code, not data).
- Taps and highlight → selection keeps using MapLibre `queryRenderedFeatures` on the existing building layers, kept at opacity 0 rather than hidden, so taps still hit. The highlight is drawn by three.js as a tinted copy of the selected building.
- Screenshots of real data stay in the scratchpad and are never committed (CONTRIBUTING rule).
- Branch → new `feat/campus-map-3d` off the current HEAD (user choice).
- Reference use → visual and feature reference only. Its obfuscated code is not unpacked and its geometry is not copied.
- Card content → name, kind, floors or height, footprint area, straight-line distance and an estimated walk (1.3 × straight line at 80 m/min), plus an optional `about` text when the data has one (default).
- Tour stops → the data has only 4 `important` buildings, so the tour uses landmarks: `important` OR has a `dome` or `roof_detail`, OR `class` academic with a name, capped at 10, in a fixed walking order. Tour is hidden when there are none (sample map).

## Likely failures

- Sample GeoJSON only (no private data) → map and card still work, with no extras and no tour stops (Phase 1, 2)
- Low-end phone frame rate → merged meshes, no shadows, three.js only from zoom 16; the scratchpad harness logs triangles and draw calls (budget: under 150k triangles, under 30 draw calls); a real-phone fps check is the user's (Phase 1b)
- three.js fails to load or throws → MapLibre extrusions as today (Phase 1a)
- Labels hidden behind three.js buildings → the custom layer is inserted below the label layers (Phase 1a)
- No GPS fix or off campus → the card shows "distance unknown" instead of a huge or zero distance (Phase 2)
- In simulator mode taps place you (`selectAt` returns early) → the card never opens there; unchanged (Phase 2)
- Map left and re-entered (`stop()` → `map.remove()`) → three.js renderer, geometries and textures disposed; no leak across visits (Phase 1a)
- Dark theme → the new patterns and card follow the night palette (Phase 1, 2)

## Phase 1a — three.js engine in the map
Status: committed (23d3063, bd48ba4, 56647ff)
Verified on InstaBox with the public sample and synthetic buildings: just check passed (717 tests, 4 ignored). Chromium verified label order, taps, sub-0.001 m fixture alignment, zoom handoff, renderer disposal on re-entry, context loss and library/shader failures. Physical phone testing is outstanding.
Tasks: 1
Files: assets/map/vendor/three.iife.js (+ THREE-LICENSE, VERSION note), assets/map/buildings3d.js (new), assets/map/map.js, src/features/campus_map/ui/map_view.rs, docs/campus-map.md; LICENSE in its own commit
Risky: yes. A new rendering path in a shared WebGL context.
Scope: three.js draws the buildings inside the map. Plain walls and flat roofs are enough at this stage, and the map looks as before if three.js fails. In code: a MapLibre custom layer below the labels, sharing the GL context (`renderer.autoClear=false`, `resetState()` each frame); a campus-local origin; MapLibre building layers set to opacity 0 but still queryable; fallback on any failure; dispose on `stop()`.
Done when: harness screenshots at zoom 17–18.5 show three.js buildings exactly on the MapLibre footprints (vertex check under 0.5 m) with labels on top; tapping a building still sends `select`; blocking three.js gives today's map; no console errors; `just check` is green.

## Phase 1b — Detailed buildings, theme and highlight
Status: committed (see git log). Verified: fmt, clippy -D warnings and 717 tests green on InstaBox; headless Chromium on the real private map at zoom 18-19, desktop and phone, light and dark: windows, hip roofs, parapets, solar roofs, smooth domes, lit night windows, tap selects (LTC) and tints; no console errors. Phone frame rate not measured (no GPU here).
Tasks: 1
Files: assets/map/buildings3d.js, assets/map/map.js
Risky: no (builds on 1a)
Scope: Close up, buildings look real: cream walls with a window grid per floor (lit at night), parapets, tiled hip roofs for `roof: TILE`, solar-panel arrays for `SOLAR`, smooth domes, the stepped temple tower, skylights and light wells, and soft sun shading. They follow light and dark mode and the selected building is tinted. In code: textures from canvas, merged geometry per material, `setTheme` hook, a highlight mesh, and roof extras and canopies moved over from MapLibre.
Done when: harness screenshots at zoom 17–19, light and dark, desktop and phone, show windows, roofs, domes and the tower; highlight follows selection; under 150k triangles and under 30 draw calls; no console errors; `just check` is green.

## Phase 2 — Info card and tour
Status: committed (7737d75, f0d7baf, 9f9dee7 + review fixes). Verified: fmt, clippy -D warnings, 726 tests green on InstaBox; JS tour harness on the real map (10 stops, Next/Prev/Stop, tap during tour, sim mode, sample map hides Tour). Not verified: the Rust card in Light/Dark and on a 360 px phone (the card may overlap the tour buttons on a short phone), and real-phone frame rate.
Tasks: 2
Files: assets/map/map.js, src/features/campus_map/ui/map_view.rs, ui/mod.rs, a new ui/building_card.rs, src/features/campus_map/sim.rs (reuse `haversine_m`, `representative_point`), docs/campus-map.md
Risky: no
Scope: Tapping a building opens a card with its name, what it is, floors and distance, plus a "Tour" button that flies the camera through the main places one by one. In code: extend the existing `select` message and `.cm-pill` into a card; Rust computes the distance from the last fix to the zone's representative point with `haversine_m`, plus a tested walk-time and area helper; the tour is a camera sequence over the landmark stops.
Done when: tapping any building opens the right card, the tour visits every important stop and can be stopped, and `just check` is green with new unit tests for the distance and walk-time helper.
