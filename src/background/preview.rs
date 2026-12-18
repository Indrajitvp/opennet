//! `opennet --bg ...`: run the background jobs on desktop against the
//! signed-in desktop account and print what the phone would show. For
//! checking the roll-call and daily-summary decisions with real data before
//! they reach anyone's phone.
//!
//! ```text
//! cargo run -- --bg rollcall boys [--at 21:00] [--date 2026-12-10]
//! cargo run -- --bg daily [--date 2026-12-10]
//! cargo run -- --bg exams [--date 2026-12-10]
//! cargo run -- --bg zone 10.7286,79.0187,12 [--share]
//! cargo run -- --bg schedule
//! cargo run -- --bg alerts
//! ```
//!
//! `rollcall` and `daily` sync from the portal first (like the phone does),
//! then also print the data behind the decision. `zone` only shares when
//! `--share` is given.

use super::campus;
use super::jobs;
use super::notice::Notice;
use super::prefs::{self, RollCall};
use super::rollcall;
use crate::features::attendance::hostel::service::stored_log;
use crate::features::timetable::model::LocalDate;
use crate::features::timetable::service::local_now;

const USAGE: &str = "usage:
  opennet --bg rollcall <girls|boys> [--at HH:MM] [--date YYYY-MM-DD]
  opennet --bg daily [--date YYYY-MM-DD]
  opennet --bg exams [--date YYYY-MM-DD]
  opennet --bg zone <lat,lon,accuracy_m> [--share]
  opennet --bg schedule
  opennet --bg alerts";

/// Runs `--bg ...` if the arguments ask for it; returns the exit code.
pub fn from_args() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("--bg") {
        return None;
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("no async runtime: {e}");
            return Some(1);
        }
    };
    Some(match runtime.block_on(run(&args[1..])) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            2
        }
    })
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).map(String::as_str)
}

fn parse_date(s: &str) -> Result<LocalDate, String> {
    let d =
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|e| format!("--date {s}: {e}"))?;
    Ok(crate::features::attendance::logic::local_date(d))
}

fn parse_time(s: &str) -> Result<u16, String> {
    let bad = || format!("--at {s}: expected HH:MM");
    let (h, m) = s.split_once(':').ok_or_else(bad)?;
    let (h, m): (u16, u16) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    (h < 24 && m < 60).then_some(h * 60 + m).ok_or_else(bad)
}

fn print_notice(notice: Option<&Notice>) {
    match notice {
        Some(n) => println!(
            "\nNOTIFICATION [{:?}]\n  {}\n  {}",
            n.channel,
            n.title,
            n.body.replace('\n', "\n  ")
        ),
        None => println!("\nNo notification."),
    }
}

async fn run(args: &[String]) -> Result<(), String> {
    let now = local_now();
    let date = flag(args, "--date")
        .map(parse_date)
        .transpose()?
        .unwrap_or(now.date);
    match args.first().map(String::as_str) {
        Some("rollcall") => {
            let rc = match args.get(1).map(String::as_str) {
                Some("girls") => RollCall::Girls,
                Some("boys") => RollCall::Boys,
                _ => return Err("rollcall needs girls or boys".into()),
            };
            let at = flag(args, "--at")
                .map(parse_time)
                .transpose()?
                .unwrap_or(now.time.0);
            preview_rollcall(rc, date, at).await;
        }
        Some("daily") => preview_daily(date).await?,
        Some("exams") => preview_exams(date).await?,
        Some("zone") => preview_zone(args).await?,
        Some("schedule") => preview_schedule(),
        Some("alerts") => preview_alerts(),
        _ => return Err("unknown --bg command".into()),
    }
    Ok(())
}

async fn preview_rollcall(rc: RollCall, date: LocalDate, at: u16) {
    println!("Syncing the hostel log…");
    let state = jobs::rollcall_state(date).await;
    if let Some(kit) = jobs::kit() {
        let mut log: Vec<_> = stored_log(&kit)
            .into_iter()
            .filter(|e| e.date == date)
            .collect();
        log.sort_by(|a, b| a.log_time.cmp(&b.log_time));
        println!(
            "Hostel log on {}-{:02}-{:02}: {} entries",
            date.year,
            date.month,
            date.day,
            log.len()
        );
        for e in &log {
            println!("  {}  {:?}", e.log_time, e.raw_status);
        }
    }
    println!(
        "Reading: {state:?}  (roll call {}, checked at {:02}:{:02})",
        rc.label(),
        at / 60,
        at % 60
    );
    print_notice(rollcall::reminder(rc, state, at).as_ref());
}

async fn preview_exams(date: LocalDate) -> Result<(), String> {
    use crate::features::exam_schedule::{logic, service::read_with_dates};
    let kit = jobs::kit().ok_or("not signed in to the portal on this computer")?;
    println!("Syncing the exam schedule (if out of date)…");
    let notice = jobs::exam_notice(date).await;
    println!("Exams (portal dates, then the ones you set):");
    for e in read_with_dates(&kit, date) {
        let day = e.date.map_or_else(|| "TBA".to_owned(), logic::date_label);
        let by = if e.set_by_you { "  (set by you)" } else { "" };
        println!("  {day:<12} {} {}{by}", e.key.course_code, e.course_name);
    }
    print_notice(notice.as_ref());
    Ok(())
}

async fn preview_daily(date: LocalDate) -> Result<(), String> {
    let kit = jobs::kit().ok_or("not signed in to the portal on this computer")?;
    println!("Syncing attendance…");
    // Same sync + decision as the phone's job, then the inputs it used.
    let notice = jobs::daily_notice(date).await;
    let (planned, marked) = jobs::day_hours(&kit, date);
    println!(
        "Timetable on {}-{:02}-{:02}:",
        date.year, date.month, date.day
    );
    for p in &planned {
        println!("  period {}  {}", p.period, p.course);
    }
    println!("Attendance grid (after your OD / manual-absent marks):");
    for m in &marked {
        let source = if m.from_portal {
            "portal"
        } else {
            "not marked"
        };
        println!(
            "  period {}  {:?}  {}  ({source})",
            m.period,
            m.status,
            m.course.as_deref().unwrap_or("-")
        );
    }
    print_notice(notice.as_ref());
    Ok(())
}

async fn preview_zone(args: &[String]) -> Result<(), String> {
    let arg = args.get(1).ok_or("zone needs lat,lon,accuracy_m")?;
    let Some(jobs::Job::Fix {
        lat,
        lon,
        accuracy_m,
    }) = jobs::Job::parse("fix", arg)
    else {
        return Err(format!("zone {arg}: expected lat,lon,accuracy_m"));
    };
    let fence = campus::geofence();
    println!(
        "Campus geofence: {:.5},{:.5} radius {} m",
        fence.lat, fence.lon, fence.radius_m
    );
    let found = campus::whereabouts(lat, lon, accuracy_m);
    println!("This fix: {found:?}");
    let spot = campus::grid_spot(lat, lon, accuracy_m);
    let code = spot.map(|s| s.map(crate::features::campus_map::grid::Spot::code));
    println!("Grid spot to share: {code:?}");
    if args.iter().any(|a| a == "--share") {
        if let Some(code) = code {
            crate::features::campus_map::presence::set_my_zone_stored(code.as_deref())
                .await
                .map_err(|e| e.message())?;
            println!("Shared.");
        }
    }
    Ok(())
}

fn preview_schedule() {
    let p = prefs::load();
    println!("Prefs: {p:?}");
    // As if sharing were on, to show the circle that would be registered.
    let s = prefs::BackgroundPrefs {
        campus_presence: true,
        ..p
    }
    .schedule(true);
    let hm = |m: u16| format!("{:02}:{:02}", m / 60, m % 60);
    println!(
        "Roll-call alarms: {:?}",
        s.rollcall.iter().map(|m| hm(*m)).collect::<Vec<_>>()
    );
    println!("Daily summary alarm: {:?}", s.daily.map(hm));
    println!(
        "Geofence (registered only when sharing is on): {:?}",
        s.geofence
    );
    println!(
        "Class-alert alarms: {:?}",
        super::class_alerts::load()
            .minutes
            .iter()
            .map(|m| hm(*m))
            .collect::<Vec<_>>()
    );
}

/// The saved class alerts, their alarm minutes, and what each alarm would
/// post today (from the saved timetable and calendar).
fn preview_alerts() {
    use super::class_alerts;
    use crate::features::timetable::model::{ClockTime, LocalDateTime};
    let stored = class_alerts::load();
    if stored.alerts.is_empty() {
        println!("No class alerts. Add one from Timetable → bell button.");
        return;
    }
    for a in &stored.alerts {
        let state = if a.on { "on" } else { "off" };
        println!(
            "#{} {} ({}): {} [{state}]",
            a.id,
            a.name,
            a.code,
            class_alerts::summary(a)
        );
    }
    let today = local_now().date;
    for &m in &stored.minutes {
        let at = format!("{:02}:{:02}", m / 60, m % 60);
        let notices = jobs::class_alert_notices(
            m,
            LocalDateTime {
                date: today,
                time: ClockTime(m),
            },
        );
        if notices.is_empty() {
            println!("{at}: nothing today");
        }
        for n in &notices {
            println!("{at}: {} | {}", n.title, n.body.replace('\n', " / "));
        }
    }
}
