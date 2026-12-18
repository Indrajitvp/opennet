<div align="center">

<img src=".github/assets/banner.svg" alt="opennet: the open-source student app for SASTRA" width="100%">

<br>

[![Latest release](https://img.shields.io/github/v/release/Opennet-sastra/opennet?style=flat-square&color=375534&label=release)](https://github.com/Opennet-sastra/opennet/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Opennet-sastra/opennet/ci.yml?branch=master&style=flat-square&label=CI)](https://github.com/Opennet-sastra/opennet/actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/Opennet-sastra/opennet/total?style=flat-square&color=375534)](https://github.com/Opennet-sastra/opennet/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-375534?style=flat-square)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Dioxus-375534?style=flat-square&logo=rust)](https://dioxuslabs.com/)

**[Download](#download)** · **[Features](#features)** · **[Privacy](#privacy)** · **[Build from source](#building-from-source)** · **[Website](https://opennet.punith.tech)**

</div>

---

opennet puts everything a SASTRA student checks every day into one fast,
offline-first app: attendance, marks, grades, timetable, exams, fees, the mess
menu and a live campus map. It logs in to the student portal for you (the
captcha is solved on your phone) and keeps your data on your device.

<div align="center">
<img src=".github/assets/screenshots/home.webp" width="23%" alt="Home: next meal, attendance, CGPA and quick links">
<img src=".github/assets/screenshots/attendance.webp" width="23%" alt="Attendance per course with skips left">
<img src=".github/assets/screenshots/map.webp" width="23%" alt="Offline campus map">
<img src=".github/assets/screenshots/calendar.webp" width="23%" alt="Academic calendar">
<br><br>
<img src=".github/assets/screenshots/updates.webp" width="23%" alt="Academic updates from sastra.edu">
<img src=".github/assets/screenshots/more.webp" width="23%" alt="Everything else in More">
</div>

## Download

| Platform | Get it |
|---|---|
| **Android** (arm64 phones) | [opennet-arm64.apk](https://github.com/Opennet-sastra/opennet/releases/latest/download/opennet-arm64.apk) |
| **Windows** 10/11 | [opennet-windows-x86_64-setup.exe](https://github.com/Opennet-sastra/opennet/releases/latest/download/opennet-windows-x86_64-setup.exe) |
| **Linux** (Debian, Ubuntu) | [opennet-linux-amd64.deb](https://github.com/Opennet-sastra/opennet/releases/latest/download/opennet-linux-amd64.deb) |

The app tells you when an update is out. On Android, allow installing from
your browser or file manager the first time.

**Had opennet 1.0 on Android?** From 1.1 it is a new Android package, so it
can't update in place. Your old app updates once more to a notice that links
here: install the new opennet, sign in again, then uninstall the old one.

## Features

| | |
|---|---|
| **Attendance** | Per-course attendance, your target percentage, and a bunk planner for how many classes you can miss |
| **Timetable** | Your week with the day order from the academic calendar, friends' timetables side by side |
| **Marks & grades** | CIA and assignment scores, results, SGPA/CGPA and a target planner |
| **Exams** | Upcoming exams and halls |
| **Courses & syllabus** | This semester's courses with their syllabus PDFs, saved for offline reading; curriculum by semester |
| **Notifications** | Hostel roll-call reminder (time from your hostel and gender, only if the hostel log doesn't show you in), an evening summary of today's present, absent and not-updated classes, and a heads-up when new marks, exam changes or fee dues arrive |
| **Campus map** | Offline 3D campus map that knows which building you're in; optional friends on the map, even with the app closed |
| **Campus life** | Mess menu (next meal on Home), academic calendar, news and circulars, faculty directory |
| **You** | Profile, hostel in/out logs, fee dues and receipts |
| **Made to fit** | Light, Dark and Auto themes; works offline from the last sync |

## How it works

<img src=".github/assets/architecture.svg" alt="opennet uses the sastrakit library on the phone to talk to the SASTRA portal; Supabase is only used for the calendar, mess menu and optional friends features" width="100%">

The app is the UI. Logging in, solving the captcha, scraping and caching all
live in **[sastrakit](https://github.com/Opennet-sastra/sastrakit)**, an
open-source Rust library that any SASTRA app can use.

## Privacy

- **Your portal login and data** go only to SASTRA's portal. Never to us.
  The password is kept in the OS credential vault.
- **Academic calendar and mess menu** are downloaded (read-only) from the
  project's Supabase backend.
- **Friends on the map (optional, needs Google sign-in):** the backend stores
  your Google account (name, email, photo), your friend list and the campus
  *zone id* you are in (a building, not coordinates). Friends you added see
  your name, photo and zone, only while sharing is on. Raw GPS coordinates
  never leave the phone. With the app closed this needs location "Allow all
  the time"; it only runs inside the campus geofence, and you can turn it off
  in Settings.
- **Notifications** are worked out on the phone: the background jobs talk
  only to SASTRA's portal (your attendance and hostel log) and the calendar.
- No ads, no analytics, no third-party trackers.

## Project layout

```text
src/
├── main.rs        entry point
├── ui/            design system: theme, primitives, patterns, layout (router, shell)
├── screens.rs     one component per route
├── core/          logging, Supabase client config, portal-sync worker thread
├── background/    notifications and campus sharing while the app is closed
└── features/      one folder per feature: attendance/ timetable/ cgpa/ campus_map/ ...
android/           MainActivity.kt: Google sign-in, PDF, alarms, background jobs, geofence
assets/            fonts, icons, map renderer (MapLibre) and sample map
supabase/          database migrations, seed data, RLS tests
tools/             calendar and mess-menu data pipelines, fetch-map.sh
docs/              campus map internals, background jobs, releasing
```

Each feature folder is split by concern: `model.rs` (types), `logic.rs` (pure,
unit-tested), `service.rs` (sastrakit / Supabase calls), `state.rs` (signals)
and `ui/` (one component per file).

## Building from source

**Prerequisites**

- Rust stable (pinned in `rust-toolchain.toml`; `rustup` picks it up).
- [`just`](https://github.com/casey/just) for the shortcuts below (optional).
- **Windows desktop:** nothing extra. `build.rs` copies `WebView2Loader.dll`
  next to the binary.
- **Linux desktop:** WebKitGTK and friends, e.g. on Ubuntu:
  `sudo apt install pkg-config libssl-dev libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev`
- **Android:** the [Dioxus CLI](https://dioxuslabs.com/learn/0.7/getting_started)
  (`dx`, same version as `dioxus` in `Cargo.toml`), the Android SDK + NDK
  (r26 or r27) and a JDK (Android Studio's `jbr` works as `JAVA_HOME`).
  **On Windows, turn on Developer Mode** (Settings → System → For developers):
  `dx` symlinks native libraries into the APK and fails with
  `os error 1314` otherwise.

```bash
just run      # run the desktop app
just desktop  # optimised desktop build
just apk      # Android APK for ARM64 phones
just check    # fmt + clippy + tests, the same gate as CI
```

Bumping `version` in `Cargo.toml` on `master` publishes a release; see
[docs/releasing.md](docs/releasing.md).

**Campus map data** is private and not in this repository. Builds without it
use a small sample map (campus outline only) and skip the map tests;
everything else works the same. Maintainers fetch the real map with
`tools/fetch-map.sh`.

Logs: the library logs through the `log` crate. Run with `RUST_LOG=debug` on
desktop, or read them with `adb logcat` on Android.

**Captcha auto-solve** needs no setup: sastrakit runs the OCR model on
[`tract`](https://github.com/sonos/tract), a pure-Rust runtime compiled into
the app, on every platform.

### Working on the library at the same time

`Cargo.toml` pins sastrakit to a commit. To try local library changes,
clone sastrakit next to this repository and uncomment the `[patch]` section at
the bottom of `Cargo.toml`.

## Contributing

Bug reports and pull requests are welcome. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first; for security issues see
[SECURITY.md](SECURITY.md). **Never commit credentials, session cookies or
real student data.**

## Contributors

opennet was built by:

| | Contributor | Work |
|---|---|---|
| <a href="https://github.com/megabyte44"><img src="https://github.com/megabyte44.png?size=80" width="48" alt="megabyte44"></a> | **[Punith](https://github.com/megabyte44)** | The app, design system, campus map, Supabase backend, Google sign-in, releases |
| <a href="https://github.com/SURYA-91234"><img src="https://github.com/SURYA-91234.png?size=80" width="48" alt="SURYA-91234"></a> | **[SURYA-91234](https://github.com/SURYA-91234)** | Attendance: hour-wise view, semester progress and the academic calendar data layer, OD / manual-absent marking, streaks and absent dates |
| <a href="https://github.com/ShrikrishnaKumaran"><img src="https://github.com/ShrikrishnaKumaran.png?size=80" width="48" alt="ShrikrishnaKumaran"></a> | **[Shrikrishna](https://github.com/ShrikrishnaKumaran)** | Co-built [sastrakit](https://github.com/Opennet-sastra/sastrakit), the library opennet runs on: the SASTRA public website scrapers (updates, faculty), the first portal login, session and logout code, and the syllabus PDF store behind Courses → Syllabus |

The repository was published as a single `v1.0.0` commit, so GitHub's
contributor list shows only one author; this table records everyone's work
from the development history. Portal and scraping work also lives in
[sastrakit](https://github.com/Opennet-sastra/sastrakit#contributors).

## Disclaimer

opennet is an unofficial, independent community project. It is **not
affiliated with, endorsed by, or supported by SASTRA Deemed University**. It
only shows data you can already see with your own login.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at
your option. Bundled fonts, MapLibre and map data keep their own licenses; see
[LICENSE](LICENSE). Map data © OpenStreetMap contributors.
