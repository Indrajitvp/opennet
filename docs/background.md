# Background jobs

What runs while the app is closed (Android only), how it decides, and how to
check it. Code: `src/background/` (Rust) and the background section of
`android/MainActivity.kt` (Kotlin).

## Jobs

| Job | When | Does |
|---|---|---|
| Roll call | 30 and 10 minutes before roll call (minus 0–4 / 0–2 minutes, per phone) | Refreshes the hostel log; reminds only if it shows you OUT or has no punch today. The second reminder goes out only if the log still shows OUT. |
| Daily summary | One time per phone between 5:30 and 6:00 PM | Checks for a newer calendar (revision only), refreshes a week-old timetable, syncs attendance, posts "Today: N present · N absent · N not updated" |
| Exam reminders | Same evening alarm as the daily summary (runs if either is on) | Refreshes an out-of-date exam schedule, adds the dates you set for exams announced by circular (labs and others), posts "Exam tomorrow: …", or "… in 3 days" when nothing is tomorrow |
| Class alerts | At each minute an alert needs (class start minus its lead, per alert and day) | Looks up today's classes in the saved timetable and academic calendar; posts each alert whose class starts then on a day the student picked. No network needed. |
| Campus fix | While inside the campus geofence, about every 5 minutes | Turns a GPS fix into a building and shares it with friends |
| Left campus | Geofence exit | Clears your building |

Roll-call time comes from your details: hosteller and female 6:30 PM,
hosteller and male 9:30 PM, nothing otherwise. The times are spread per phone
(`prefs::schedule`) so the portal doesn't see every phone at once.

## Rules that keep it quiet

A wrong notification is worse than a missing one (see the tests in each
file):

- **Holidays and cancelled days:** no summary unless the portal marked at
  least one hour today. A cancelled or swapped working day edited in the
  Supabase calendar reaches the evening job the same day.
- **New semester:** if none of today's portal-marked courses are in the saved
  timetable, it is last semester's; only the portal's hours are counted
  (`daily::timetable_fits`).
- **Off campus / at home:** three days with no hostel-log punch means away,
  so no reminder, even when the portal can't be reached (`rollcall::trusted`).
- **Exams:** last semester's exams dropping off the schedule are not news.
  Exam reminders fire only for a real date (the portal's, or one you set);
  a set date older than 120 days is last semester's and is ignored.
- **Class alerts:** the alarm only says which minute it is; the decision is
  made against today's real schedule, so a holiday, a cancelled day or an
  unknown Saturday stays quiet, a Saturday that runs Monday's order counts as
  Monday, and an alarm more than 5 minutes past the class start is dropped.
  A course that left the timetable (new semester) never fires.

## How it runs

`AlarmManager` (inexact, Doze-safe) → `BgReceiver` → `JobScheduler` (waits for
a network, at most 2 minutes) → `BgJobService` in the `:bg` process → JNI
`NativeBg.run` (`src/background/android.rs`) → JSON notices → Kotlin posts
them. The app pushes the schedule on every launch, and the receiver re-arms
alarms after each one fires, after a reboot and after an app update.

Needs `ACCESS_NETWORK_STATE` (Android 14+ refuses network-constrained jobs
without it), `POST_NOTIFICATIONS`, `RECEIVE_BOOT_COMPLETED`, and for campus
sharing fine plus background location. `tools/android-release.sh` fails the
build if one is missing. The app asks for notifications at every launch
until they are allowed.

## Checking it

On the phone: Settings → App → Developer tools → Show →
**Test roll-call reminder** / **Test daily attendance**. A "Test running…"
notification appears at once and is replaced by the result (or by why the
real job would stay quiet). If it never changes, tap again after 3 minutes:
the toast says whether the last run crashed, was stopped, or never started.

On desktop, the same decisions with your saved account:

```sh
cargo run -- --bg rollcall boys --at 21:00     # hostel log, reading, notice
cargo run -- --bg daily --date 2026-12-09      # timetable, grid, summary
cargo run -- --bg exams --date 2026-12-15      # exam dates and the reminder
cargo run -- --bg zone 10.7286,79.0187,12      # which building a fix is in
cargo run -- --bg schedule                     # alarm times and geofence
cargo run -- --bg alerts                       # class alerts and what each alarm posts today
```

Known limits: an alarm can arrive a few minutes late in deep sleep; a
force-stopped app (or an aggressive battery saver) loses its alarms until it
is opened again.
