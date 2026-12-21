# Four Android home-screen widgets

Students can check attendance, the current and next class, the daily timetable and mess food without opening OpenNet. Keep the requested layout structure and use OpenNet branding and colors.

## Source items

1. W1 — Attendance, phase 1.
2. W2 — Current and next class, phase 2.
3. W3 — Timetable list, phase 3.
4. W4 — Mess menu, phase 4.

## Decisions

- Work on local feat/android-home-widgets off master at c5d4f06, no push or issue. Verify each phase before proceeding without intermediate sign-offs.
- Android only. Mirror reference layout hierarchy, resizing and tap behavior with OpenNet icons and palettes. Exclude exams and friends' names. No new server, portal login, permissions or external data source.
- Match the detailed attendance screen. Use OpenNet bell times, calendar and local edits. Show each period, lunch and an adjacent free hour. Use the reference's 18:00 list rollover and fixed meal changes on the campus clock for mess.
- Run cargo fmt --all --check, cargo clippy --all-targets -- -D warnings and cargo test, then check Android packaging and resource wiring. Record unavailable device checks separately. Review each local commit.

## Likely failures

- Old account data reappears on logout or switch → clear visible rows and reject obsolete work (all).
- Missing, failed or offline data → distinguish no data from a valid zero, preserve last good values for this account only (all).
- Resizing or changing theme → update all instances independently (all).
- Delayed wakeup, reboot or changed clock → recompute actual time, restore relevant alarms without a running app (2–4).
- Schedule, meal selection or week changes → invalidate affected rows, never pair old rows with a new heading (2–4).

## Phase 1 — Attendance and Android integration
Status: pending
Tasks: W1
Files: android/, tools/android-release.sh, justfile, src/background/, src/features/attendance/, src/ui/layout/
Risky: Account isolation across foreground and background refreshes.
Scope: Show percentage, absent hours and last sync in an adaptive 2×2 card. Bind a private offline snapshot to native RemoteViews. Include tap routing, account clearing, theme changes and debug and release staging. Exclude the farewell build.
Done when: Adjusted totals agree with the detailed screen. Failed syncs and manual edits preserve the last successful sync time. Zero hours and signed-out data are distinct. At 179 dp hide absent hours and at 180 dp show them. A tap targets Attendance and stale work cannot republish a previous account. Check normal and farewell staging consecutively.

## Phase 2 — Current and next class
Status: pending
Tasks: W2
Files: android/, src/background/, src/features/timetable/
Risky: No new permission. Android may defer alarm delivery.
Scope: Show a 3×2 card with subject, time, venue and next class. Use resolved periods and native clock-based updates.
Done when: Before the first bell show the first and second period with classes. Keep consecutive lab periods distinct. Check lunch, breaks, 15:15 and 16:15 classes, end of day, holidays and swapped days. Tap opens Timetable.

## Phase 3 — Timetable list
Status: pending
Tasks: W3
Files: android/, src/background/, src/features/timetable/
Risky: No.
Scope: Add the 4×2 scrollable daily list, date header and empty states using the same resolved schedule.
Done when: Periods stay separate. On class days use the full bell schedule for the first unoccupied lunch candidate and the immediately following free hour, including after a morning-only schedule. Omit lunch if both candidates are occupied. No friends are read. Header and rows change together at 18:00 even across month and year boundaries. Tap opens Timetable.

## Phase 4 — Mess menu
Status: pending
Tasks: W4
Files: android/, src/background/, src/features/mess/, src/features/home/
Risky: No.
Scope: Add a 3×2 menu, a two-column grid from 280 dp, and a tap into the mess sheet. Use the selected OpenNet mess and pinned week with the fixed widget clock.
Done when: Breakfast, lunch, snacks and dinner change at 00:00, 11:00, 15:00 and 18:30 IST. Menu selection and parity follow OpenNet across Sunday dinner to Monday breakfast. Open the displayed date, picker for missing selection or Home for day scholars.
