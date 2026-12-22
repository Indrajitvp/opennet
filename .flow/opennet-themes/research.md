# SASTRANet 2 themes and OpenNet UI

The request on 2026-12-22 was to understand how the two apps structure themes and UI components so the experience can be replicated. This study assumes SASTRANet 2 is the reference and OpenNet is the target, as in the earlier widget study. It covers the checked-out source only. No app changes, live responses or device checks.

The workspace is at `0029ec8`. Paths starting with S refer to `sastranet-2/src`, B to `SASTRANet-Server` and O to `opennet/src`. OpenNet is a separate checkout at `c207138` on `feat/android-home-widgets`. Compared with its local `origin/master` at `c5d4f06`, the theme provider has two extra widget refresh calls. The picker and palette files match that base.

## What happens when someone chooses a theme

### SASTRANet 2 · Expo and React Native

1. **Catalog.** B/config/themes.js:20–313 defines 19 named palettes, each with its own ID and light flag. Captain Blue is the default. B/routes/settings.js:13–97 serves the list and handles user choices. S/features/settings/services/SettingsApi.ts:97–141 reads the list, reads a signed-in user's preference and saves the ID.
2. **Startup.** S/features/theme/context/ThemeContext.tsx:50–159,289–325,383–458 starts with six bundled fallbacks. It restores the cached list and selected object, then refreshes in the background. Applying a normal theme updates React state, mutable colour exports, local cache and Android widget colours, then requests a server save (463–530). A failed save can return false, so the UI update alone does not prove server persistence.
3. **App state and component state.** S/app/_layout.tsx:224 and S/components/providers/AppProviders.tsx:130–148 nest AppThemeProvider → PartsThemeProvider → ThemeBridge. The app hook owns the selection. The parts hook returns the resolved visual theme. S/components/providers/ThemeBridge.tsx:19–66 maps server roles, computes foreground contrast from the primary colour and skips the ordinary override for the special edition. S/parts/theme/ThemeContext.tsx:50–94 owns that local override and sound preference. The separate syncAllThemeSystems path mutates legacy exports (S/features/theme/context/ThemeContext.tsx:181–247).
4. **Browsing.** S/app/settings/themes.tsx:117–225,238–354 keeps previewTheme separate from the applied choice. Dark, Light and Special are categories. The selector splits up to ten swatches into two rows per page. The preview draws a miniature profile, cards, rows and navigation using the candidate colours. The page background and Apply control also follow the draft. See S/app/settings/components/ThemeSelector.tsx:79–212 and ThemePreview.tsx:28–256. Only Apply commits the selection. The special edition takes a separate branch.

### OpenNet · Rust and Dioxus

1. **Startup.** O/ui/layout/root.rs:70–74 mounts GlobalStyles and ThemeProvider. O/ui/theme/provider.rs:49–103 loads mode and family into one context. O/ui/theme/prefs.rs:10–11,39–99 stores them in two local files and defaults to Auto and Sage on missing or invalid values.
2. **Resolution.** O/ui/theme/palette.rs:6–32,116–178 defines semantic roles and two families, Sage and Blue. Each supplies a light and dark palette. Light, Dark and Auto select how to resolve the family. Auto follows the system through CSS. Four concrete palettes cover six combinations.
3. **Rendering.** The provider sets data-family and data-theme on its wrapper. O/ui/theme/css.rs:18–52,69–126 generates colour variables, tints, scales, shadows and media rules. O/ui/stylesheet.rs:49–101,120–139 collects component CSS once. A normal card inherits its colours without reading a theme hook. Components that display the active choice read the handle.
4. **Settings.** O/features/settings/ui/screen.rs:22–31 dispatches to appearance.rs:12–31. Section → Card → ThemeModePicker and ThemeFamilyPicker. O/ui/patterns/theme_mode_picker.rs:20–74 calls the setters immediately and shows light and dark swatches per family. On this branch each changed setter also requests a widget refresh. O/background/widgets.rs:185–195 resolves both saved values using Android's system mode.

## Where components belong

| Responsibility | SASTRANet 2 | OpenNet |
| --- | --- | --- |
| Theme and scales | S/parts/theme/theme.ts:80–181 | O/ui/theme/{palette,tokens,metrics,css}.rs |
| Public component API | S/parts/index.ts:18–94 | O/ui/mod.rs:10–33 and submodule exports |
| Basic UI | S/parts/Card/Card.tsx and Card.styles.ts, Text, Button, CircularProgress | O/ui/primitives/{card,text,button,progress_ring}.rs |
| Common compositions | S/parts contains ListCard, StatCard and SummaryRow alongside basic controls | O/ui/patterns/mod.rs:1–42 groups reusable StatGrid, GroupedList, AsyncView and pickers |
| Screen layout | Screen, PageHeader, BottomTab | O/ui/layout/{screen,top_bar,tab_bar,shell}.rs |
| Feature-specific UI | S/app/settings/components and S/features/<feature>/components | O/features/<feature>/ui, for example Settings owns AppearanceSection |

**Card example.** S/parts/Card/Card.tsx:21–30 memoizes createStyles(theme). Card.styles.ts:6–21 uses surface, spacing.md (16), borderRadius.lg (16), a faint primary outline and a shadow for its ordinary container. O/ui/primitives/card.rs:26–59 selects classes from variant, padding and click behavior. A plain padded card uses --c-surface, --space-lg (16) and --radius-md (20). Copy by role and measured value. The same token name can produce different geometry (S/parts/theme/theme.ts:110–126 and O/ui/theme/tokens.rs:78–86,116–122).

**Attendance example.** S/features/attendance/components/AttendanceSummary.tsx:195 delegates to smartcard/SmartCardAttendance.tsx:49–58,98–100, which reads parts colours. O/features/attendance/ui/summary_card.rs:59–109 composes Card, Stack, ProgressRing, Text and SemesterProgressBar. Keep attendance logic in the feature and use the underlying primitives with sample data for a theme preview.

## Palette translation

| SASTRANet input | OpenNet role | Porting detail |
| --- | --- | --- |
| bg and bgLight | bg and surface | Give surface_alt its own selected or raised colour. |
| primary | primary and on_primary | Specify a readable foreground for each palette. SASTRANet's bridge uses brightness while its legacy sync uses an ID list. |
| text, textSecondary, textMuted | text, text_secondary, text_muted | Check all three on both page and card surfaces. |
| border, borderLight | border | OpenNet has one dedicated border role. Review lighter dividers individually. |
| Shared success, warning, error, info | success, warning, danger, info | Retain the appropriate status roles for each mode. Include the scrim for overlays. |

**Catalog discrepancy.** B/config/themes.js:176–186 marks Captain Blue light. The selected object is normalized to dark at S/features/theme/context/ThemeContext.tsx:143–159, but the fetched list is assigned directly at 293–295. S/app/settings/themes.tsx:160–171 filters that raw flag. This can put the default dark palette in the light gallery. The local configuration has 12 dark and 7 light flags, or 13 dark and 6 light after correcting Captain Blue. The special edition is local. There is no canonical pairing for the standalone palettes.

**Offline choices.** The six provider fallbacks are all dark. If the list lacks light options, the gallery supplies Minimal Light, Nordic Frost and Solar Amber (S/app/settings/themes.tsx:72–115,166–171). The checked-in server catalog lacks those three IDs, so its validation would reject a save for them (B/routes/settings.js:83–89). Keep the preview catalog and accepted IDs aligned.

## Suggested implementation order for discussion

1. **Preview existing OpenNet families in Appearance.** Keep its single provider, system mode support and local preferences. Use a Settings-owned draft of family and mode in an existing Sheet with a pinned Apply button (O/ui/primitives/sheet.rs:82–104,207–210). Pass values and selection callbacks into the pickers. Use a nested preview scope with explicit foreground and background and real primitives. A user can compare choices, dismiss without changes, or apply once. Save changed choices before requesting one widget refresh on the widget branch.
2. **Add selected SASTRANet palettes after agreeing on pairs.** Put complete light and dark values in O/ui/theme/palette.rs and register each family in ThemeFamily::ALL. The CSS emitter, picker and preference loader iterate that list. Keep existing identifiers valid. Confirm desired pairs, any special-edition behavior and whether account sync is wanted before expanding scope. No evidence that the source catalog supplies matching pairs.

Checks for a future build

- Test all six initial combinations with light and dark system settings. In particular, nested Sage Auto inherits the outer palette on a dark system unless given its own dark baseline before the light media rule (O/ui/theme/css.rs:98–124). Avoid reusing the fixed full-screen .ui-theme class for a preview (O/ui/stylesheet.rs:36).
- Cancel, back, swipe and reopen must restore the saved selection. Browsing must leave the main shell, saved files and widgets untouched. Applying both changes must persist on restart and give widgets the final pair.
- Exercise a failed second write. Current preference writers log errors and return no result. A combined Apply operation should keep the last complete pair recoverable, report failure and withhold the widget refresh until both choices are durable.
- Verify status text, selected controls, small screens and long names. Check missing or malformed preference files. Keep colours in palette.rs, reuse primitives, and retain Screen as the screen root (opennet/CONTRIBUTING.md:51–56 and O/ui/mod.rs:4–8).
- Use OpenNet's just check (format, Clippy and tests) and inspect the native app and widgets for implementation work. Resolve the target checkout before shipping. The current OpenNet checkout has master and the widget branch, with no main branch.
