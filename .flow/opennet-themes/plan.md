# Theme collection and Appearance gallery

Students can pick from 15 dark and 7 light named colour themes, each with its own recommended typeface (overridable), preview the choice in Settings, then apply or discard. New installs get Carbon Coral in both light and dark. People who already chose Sage or Blue keep exactly what they had.

Source: the user's saved shortlist (`saved-shortlist.json`), the 57-entry colour library (`colour-library.json`), and the recorded Codex session (agreed: rename, refine three overlapping pairs, categorise, Carbon Coral default, font customisable, Subtle as the single accent style, TDD over selection, saving and contrast). User is away; the defaults below were taken from that session.

## Source items

1. T1 — Theme catalogue: 15 dark themes (renamed, three overlap pairs refined, categorised) plus 7 curated light themes, plus Sage and Blue kept as legacy. Phase 1.
2. T2 — Fresh installs default to Carbon Coral, Auto mode; old Sage/Blue choices are preserved. Phase 1.
3. T3 — Offline typefaces; each theme recommends one, user may override globally. Phase 1 (engine), Phase 2 (picker).
4. T4 — Separate light and dark choice used by Auto mode; saving survives restart and a failed write. Phase 1.
5. T5 — Appearance gallery in Settings: categories, live preview, font picker, Apply or discard. Phase 2.
6. T6 — Android widgets follow the new palette. Phase 1 (data), Phase 2 (refresh on apply).

## Decisions (all defaults from the Codex session unless noted)

- Names: Carbon Coral (Hyrup), Midas (Black Gold), Voltage (Snapchat), Ignition (SoundCloud), Pulse (Spotify), Abyss (Prime Video), Amethyst (Twitch), Afterparty (TikTok), Monochrome (Vercel), Rosé Pine, Graphite, Neon Kyoto, Malachite, Midnight Club, Champagne (Black Tie) → default.
- Refine overlaps → default: Midas warm brushed-gold surfaces vs Champagne cooler ivory-on-onyx; Ignition orange-dominant vs Graphite steel-dominant (tangerine only as emphasis); Afterparty pure black with cyan primary vs Neon Kyoto deep violet with pink primary.
- Categories (dark) → my default: Signature (Carbon Coral, Midas, Afterparty), Bold (Voltage, Ignition, Pulse, Amethyst, Neon Kyoto), Calm (Abyss, Malachite, Midnight Club, Rosé Pine), Neutral (Monochrome, Graphite, Champagne). Light: one list.
- Light set (Codex said 6–8, not finalised) → my default, 7, bundled fonts only: Carbon Coral (Hyrup Light), Rosé Dawn, Delft, Swiss, Monsoon, Sorbet, Cortado. Easy to swap; this is the user's taste call.
- Typeface per theme: library recommendation, restricted to the bundled faces (Auto = the theme's own). Inter+Plex for Carbon Coral, Barlow+DM Sans for Midas.
- New `emphasis` palette role = text-safe version of the accent; primary-coloured text uses it.
- Legacy Sage/Blue stay as hidden-from-gallery entries (ids sage-light, sage-dark, blue-light, blue-dark), emphasis = primary, not subject to the contrast audit. Anyone with a saved theme-family or theme-mode file and no appearance file migrates to them.
- Auto mode uses the chosen light theme in the light OS mode and the chosen dark theme in the dark OS mode.
- Accent style: Subtle only (no style switch).
- Local only: new branch `feat/opennet-themes` stacked on `feat/android-home-widgets`; no push, no `main` here. Verify = fmt check, clippy -D warnings, tests, using `target/verification/env.ps1`.
- Existing users who never opened Appearance have no saved file and look identical to a fresh install, so they move from Sage to Carbon Coral. Accepted: the user asked for Hyrup as the default. Anyone with a saved mode or family file migrates to Sage/Blue.
- Saving: one `appearance` file written via temp file + rename; the save API returns a Result (today's writers swallow errors). Apply writes once and only refreshes widgets on success.
- Auto-mode CSS (specified): each dark theme gets `[data-dark=id][data-theme=dark]` and, for auto, `[data-dark=id][data-theme=auto]` (base); each light theme `[data-light=id][data-theme=light]` and `@media (prefers-color-scheme: light){[data-light=id][data-theme=auto]}`, emitted after all dark rules. `:root` default is Carbon Coral dark. Font: per-theme `--theme-*` vars live in the theme rules; `.ui-theme[data-font=x]` overrides come after theme CSS (fonts::append_css runs after theme_css), covered by a test. Provider sets data-font only when the user overrides.
- Preview scope: `.ui-theme-preview[data-pv=id]` with its own explicit vars and font; never `data-theme=auto`, never the `.ui-theme` class (it is position:fixed).
- Primary-as-text: only text colours switch to `--c-emphasis` (Tone::Primary and the `color:var(--c-primary)` rules, ~24 hits); fills, borders, focus rings and icons stay `--c-primary`. Non-text contrast of primary on bg is not audited (Carbon Coral light is 1.7:1 and relies on black emphasis text) — noted for the user.
- Widgets: snapshot gains `emphasis`; HomeWidgets.kt title/percent text uses emphasis (falling back to primary), icons stay primary.
- Interim picker in Phase 1: `ThemeFamilyPicker` lists catalogue themes as flat tiles (sets both light and dark slot where that theme has the variant); Phase 2 deletes it.
- The tree starts red on purpose (TDD tests exist); `selection_tests` must be rustfmt-clean and registered after `pub mod palette`.
- Refinement of the three overlap pairs is checked by a test: the pairs' bg, surface and primary differ by a minimum colour distance.
- Desktop UI is WebView2, not browser-served, so Playwright cannot drive it; the phone/device check is recorded as not done. A generated-CSS contrast test stands in.

## Likely failures

- Missing, corrupt or half-written appearance file → falls back to defaults or the last complete file; never a blank screen (Phase 1).
- Existing Sage/Blue user updates → same colours as before (Phase 1).
- Auto mode with OS dark/light flip → correct theme of the pair and the theme's recommended font (Phase 1).
- A theme where muted text or a status colour is unreadable on a card → caught by the contrast test (Phase 1).
- Apply while the second write fails → previous complete choice survives, error shown, no widget refresh (Phase 1/2).
- Gallery preview leaking into the app, or the app's theme leaking into the preview → previews use their own scope (Phase 2).
- Cancel, back or swipe-dismiss after browsing → nothing saved (Phase 2).

## Phase 1 — Theme engine
Status: committed (59f24ba, fix 4d949e5; review fixes: android-stage.sh palette source, garbled file no longer re-migrates, wrong-slot ids normalised in apply; 701 tests green)
Tasks: T1, T2, T3, T4, T6
Files: src/ui/theme/{palette,prefs,provider,css,fonts,mod,selection_tests}.rs, src/ui/stylesheet.rs, src/ui/patterns/theme_mode_picker.rs, src/background/widgets.rs, android/widgets/HomeWidgets.kt, src/farewell.rs (second ThemeProvider), text colour usages of --c-primary
Risky: no (bulk edits to CSS colour usages only).
Scope: Nothing visible changes except the default look on fresh installs. A catalogue of themes, a single saved appearance (mode, light theme, dark theme, font) that migrates old choices, CSS for every theme plus preview scopes, bundled fonts wired through the provider, and widgets reading the resolved palette. The existing Sage/Blue picker keeps working until Phase 2 replaces it.
Done when: selection_tests and appearance tests pass (defaults, Auto, migration, corrupt file, atomic save); every named theme passes 4.5:1 for text roles, emphasis and status colours on bg, surface and surface_alt and on_primary on primary; `cargo fmt --check`, clippy and `cargo test` are green.

## Phase 2 — Appearance gallery
Status: committed (1f98393, fix 48fa006; fixed-mode sheets show one scheme, stale error clears on browse, dead base_id removed; 717 tests green; generated CSS cascade and 26 preview scopes rendered in headless Chromium, no failed requests; not checked on device or WebView2)
Tasks: T3, T5, T6
Files: src/features/settings/ui/appearance.rs, src/ui/patterns/, src/ui/primitives/ (reuse Sheet), src/ui/stylesheet.rs
Risky: no.
Scope: Appearance shows the current theme, font and mode. "Change theme" opens a sheet: Light/Dark tabs, categories, swatch tiles, font picker, a preview built from real components in its own scope, and one Apply button. Dismissing discards. Apply saves once, then refreshes widgets.
Done when: browsing changes nothing outside the preview; Apply persists after restart (test of the save path); a failed save reports an error and leaves the previous pair; the preview uses `ui-theme-preview` scope; fmt, clippy, tests green.
