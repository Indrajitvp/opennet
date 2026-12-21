//! The background jobs: open the signed-in account's sastrakit store, sync
//! only what the job needs, decide, and return notifications to show.
//! Called from the `:bg` process through JNI (see `android`), and on desktop
//! by `opennet --bg ...` (see `preview`).

use sastrakit::{Resource, Sastrakit, SyncOptions};

use super::campus;
use super::class_alerts;
use super::daily::{self, Marked as MarkedHour, Planned};
use super::exam_alerts;
use super::notice::{Channel, Notice, TEST_ID};
use super::prefs;
use super::rollcall::{self, LogState};
use crate::features::attendance::hostel::service::stored_log;
use crate::features::attendance::model::HourStatus;
use crate::features::auth::{accounts, service::open_kit};
use crate::features::timetable::model::{DayOrder, LocalDate, SlotKind};
use crate::features::timetable::service::local_now;

/// What Android asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// A roll-call reminder alarm.
    RollCall,
    /// The end-of-day summary alarm.
    Daily,
    /// A location update inside the campus geofence.
    Fix { lat: f64, lon: f64, accuracy_m: f64 },
    /// The geofence reported leaving campus.
    LeftCampus,
    /// Settings → Developer: the roll-call decision now, as if 30 minutes
    /// before roll call; always posts something.
    TestRollCall,
    /// Settings → Developer: today's summary now; always posts something.
    TestDaily,
    /// A class-alert alarm, for the alerts due at `minute` (since midnight).
    ClassAlert { minute: u16 },
}

impl Job {
    /// `kind` from Kotlin; `arg` is "lat,lon,accuracy" for `fix`.
    pub fn parse(kind: &str, arg: &str) -> Option<Self> {
        Some(match kind {
            "rollcall" => Self::RollCall,
            "daily" => Self::Daily,
            "test_rollcall" => Self::TestRollCall,
            "test_daily" => Self::TestDaily,
            "left_campus" => Self::LeftCampus,
            "class_alert" => Self::ClassAlert {
                minute: arg.trim().parse().ok()?,
            },
            "fix" => {
                let mut it = arg.split(',').map(|v| v.trim().parse::<f64>());
                let (Some(Ok(lat)), Some(Ok(lon)), Some(Ok(accuracy_m))) =
                    (it.next(), it.next(), it.next())
                else {
                    return None;
                };
                Self::Fix {
                    lat,
                    lon,
                    accuracy_m,
                }
            }
            _ => return None,
        })
    }
}

/// Runs one job. Failures are logged and produce no notification, except
/// that a gentle roll-call reminder still goes out when the hostel log can't
/// be read (see `rollcall`).
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // the JNI entry point calls it
pub async fn run(job: Job) -> Vec<Notice> {
    let prefs = prefs::load();
    let now = local_now();
    match job {
        Job::RollCall => match prefs.rollcall {
            Some(rc) => rollcall_notice(rc, now.date, now.time.0)
                .await
                .into_iter()
                .collect(),
            None => Vec::new(),
        },
        Job::Daily => {
            let mut out = Vec::new();
            if prefs.daily_summary {
                out.extend(daily_notice(now.date).await);
            }
            if prefs.exam_reminders {
                out.extend(exam_notice(now.date).await);
            }
            out
        }
        Job::TestRollCall => {
            vec![within_test_time(test_rollcall(prefs.rollcall, now.date), Channel::Rollcall).await]
        }
        Job::TestDaily => vec![within_test_time(test_daily(now.date), Channel::Attendance).await],
        Job::Fix {
            lat,
            lon,
            accuracy_m,
        } => {
            if prefs.campus_presence {
                if let Some(spot) = campus::grid_spot(lat, lon, accuracy_m) {
                    share_spot(spot, lat, lon).await;
                }
            }
            Vec::new()
        }
        Job::LeftCampus => {
            if share(None).await {
                campus::save_last_sent(None, now_unix());
            }
            Vec::new()
        }
        Job::ClassAlert { minute } => class_alert_notices(minute, now),
    }
}

/// The class alerts due at `minute`, against today's schedule as the saved
/// timetable and academic calendar have it. Reads the local store only.
pub fn class_alert_notices(
    minute: u16,
    now: crate::features::timetable::model::LocalDateTime,
) -> Vec<Notice> {
    let alerts = class_alerts::load();
    if !alerts.alerts.iter().any(|a| a.on) {
        return Vec::new();
    }
    let Some(kit) = kit() else {
        return Vec::new();
    };
    let week = crate::features::attendance::service::timetable_week(&kit).unwrap_or_default();
    week.iter()
        .find(|d| d.date == now.date)
        .map_or_else(Vec::new, |d| {
            class_alerts::due(&alerts.alerts, &d.order, &d.slots, minute, now.time.0)
        })
}

/// The active account's store, if it is signed in to the portal.
pub fn kit() -> Option<Sastrakit> {
    kit_for_slot(&accounts::load().active)
}

pub(super) fn kit_for_slot(slot: &str) -> Option<Sastrakit> {
    match open_kit(slot) {
        Ok(handle) if handle.kit.is_logged_in() => Some(handle.kit),
        Ok(_) => None,
        Err(e) => {
            log::warn!("background: {e}");
            None
        }
    }
}

async fn sync(kit: &Sastrakit, resources: impl IntoIterator<Item = Resource>) -> bool {
    sync_with(kit, resources, true).await
}

/// Saves a newer academic calendar from Supabase, if there is one.
async fn refresh_calendar(kit: &Sastrakit) {
    use crate::features::attendance::semester_progress::service as semester;
    let saved = semester::cached(kit);
    if let Err(e) = semester::refresh(kit, saved.as_ref()).await {
        log::warn!("background: calendar refresh failed: {e:?}");
    }
}

/// `force: false` refreshes only what sastrakit considers out of date.
async fn sync_with(
    kit: &Sastrakit,
    resources: impl IntoIterator<Item = Resource>,
    force: bool,
) -> bool {
    let options = SyncOptions {
        resources: Some(resources.into_iter().collect()),
        force,
    };
    match kit.sync(options).await {
        Ok(report) if report.failed.is_empty() => true,
        Ok(report) => {
            log::warn!("background: sync failed for {:?}", report.failed);
            false
        }
        Err(e) => {
            log::warn!("background: sync failed: {e}");
            false
        }
    }
}

/// Roll-call job: refreshes the hostel log, then decides (`rollcall`).
/// `now`: minutes since midnight.
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // the JNI entry point calls it
pub async fn rollcall_notice(rc: prefs::RollCall, today: LocalDate, now: u16) -> Option<Notice> {
    let state = rollcall_state(today).await;
    log::info!("background: roll call {today:?} {now}: {state:?}");
    rollcall::reminder(rc, state, now)
}

/// What the (freshly synced) hostel log says about `today`.
pub async fn rollcall_state(today: LocalDate) -> LogState {
    let Some(kit) = kit() else {
        return LogState::Unknown;
    };
    let fresh = sync(&kit, [Resource::HostelLogs]).await;
    rollcall::trusted(rollcall::state(&stored_log(&kit), today), fresh)
}

/// A test that hangs (portal not answering) still reports back.
async fn within_test_time(
    test: impl std::future::Future<Output = Notice>,
    channel: Channel,
) -> Notice {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(100);
    tokio::time::timeout(LIMIT, test).await.unwrap_or_else(|_| {
        test_notice(
            channel,
            "Test timed out".into(),
            "The portal didn't answer within 100 seconds. Try again later.",
        )
    })
}

fn test_notice(channel: Channel, title: String, body: &str) -> Notice {
    Notice {
        id: TEST_ID,
        channel,
        title,
        body: body.to_owned(),
    }
}

/// The roll-call decision as the first alarm would make it right now, or
/// why there would be no reminder.
pub async fn test_rollcall(rc: Option<prefs::RollCall>, today: LocalDate) -> Notice {
    let Some(rc) = rc else {
        return test_notice(
            Channel::Rollcall,
            "Roll-call test".into(),
            "Turn on Hostel roll call in Settings → Notifications (it needs your hostel and gender in Account).",
        );
    };
    let state = rollcall_state(today).await;
    if let Some(n) = rollcall::reminder(rc, state, rc.minutes() - prefs::REMINDER_LEADS[0]) {
        return Notice {
            id: TEST_ID,
            title: format!("Test · {}", n.title),
            ..n
        };
    }
    let why = match state {
        LogState::In => "The hostel log's latest punch today is IN.",
        LogState::Leave => "The hostel log shows leave or permission today.",
        LogState::Away => {
            "No hostel log punches in the last 3 days, so you look away from the hostel."
        }
        _ => "Nothing to remind about.",
    };
    test_notice(Channel::Rollcall, "Roll-call test: no reminder".into(), why)
}

/// Today's summary now, or why the evening job would send nothing.
pub async fn test_daily(today: LocalDate) -> Notice {
    if kit().is_none() {
        return test_notice(
            Channel::Attendance,
            "Daily attendance test".into(),
            "Not signed in to the portal.",
        );
    }
    match daily_notice(today).await {
        Some(n) => Notice {
            id: TEST_ID,
            title: format!("Test · {}", n.title),
            ..n
        },
        None => test_notice(
            Channel::Attendance,
            "Daily attendance test: nothing to send".into(),
            "The portal hasn't marked any of today's classes yet, or there were no classes today.",
        ),
    }
}

/// Daily job: refreshes attendance, then summarises `today` (`daily`).
pub async fn daily_notice(today: LocalDate) -> Option<Notice> {
    let kit = kit()?;
    // Your edits to the Supabase calendar (cancelled or swapped working
    // days) reach the day's plan: a ~60-byte revision check, the calendar
    // itself only when it changed.
    refresh_calendar(&kit).await;
    // A new semester's timetable, when the saved one is a week old (see
    // `daily::summarize` for when it is still last semester's).
    sync_with(&kit, [Resource::Timetable], false).await;
    sync(
        &kit,
        [Resource::AttendanceSummary, Resource::AttendanceLogs],
    )
    .await;
    let (planned, marked) = day_hours(&kit, today);
    daily::summarize(&planned, &marked).map(|s| daily::notice(&s))
}

/// Exam reminder for the evening of `today` (`exam_alerts`): refreshes the
/// portal's schedule when sastrakit thinks it is out of date, then adds the
/// dates the student set. Quiet without an exam 1 or 3 days away.
pub async fn exam_notice(today: LocalDate) -> Option<Notice> {
    use crate::features::exam_schedule::service::read_with_dates;
    let kit = kit()?;
    sync_with(&kit, [Resource::ExamSchedule], false).await;
    exam_alerts::reminder(&read_with_dates(&kit, today), today)
}

/// `date`'s classes from the timetable and its hours from the attendance
/// grid, with your OD / manual-absent marks applied (as on the attendance
/// screen). Reads the local store only.
pub fn day_hours(kit: &Sastrakit, date: LocalDate) -> (Vec<Planned>, Vec<MarkedHour>) {
    use crate::features::attendance::overrides::{logic::apply_to_grid, service as marks};
    use crate::features::attendance::service::{read_days, timetable_week};
    use crate::features::timetable::logic::weekday_of;

    // This week's day for `date`; for another week (desktop preview of an
    // older date) the same weekday stands in, without its holiday info.
    let week = timetable_week(kit).unwrap_or_default();
    let day = week
        .iter()
        .find(|d| d.date == date)
        .or_else(|| week.iter().find(|d| d.weekday == weekday_of(date)));
    let planned: Vec<Planned> = day
        .filter(|d| !matches!(d.order, DayOrder::NoClasses(_)))
        .map_or_else(Vec::new, |d| {
            d.slots
                .iter()
                .filter_map(|slot| match &slot.kind {
                    SlotKind::Class(info) => Some(Planned {
                        period: slot.period.no.0,
                        course: if info.course.name.trim().is_empty() {
                            info.course.code.clone()
                        } else {
                            info.course.name.clone()
                        },
                        code: Some(info.course.code.clone()),
                    }),
                    SlotKind::Lunch | SlotKind::Free => None,
                })
                .collect()
        });

    let mut days = read_days(kit).unwrap_or_default();
    apply_to_grid(&marks::load(kit), &mut days);
    let marked: Vec<MarkedHour> =
        days.into_iter()
            .find(|d| d.date == date)
            .map_or_else(Vec::new, |d| {
                d.hours
                    .into_iter()
                    .map(|h| MarkedHour {
                        period: h.period.0,
                        status: h.effective,
                        from_portal: h.raw != HourStatus::NotScheduled,
                        code: h.course_code.clone(),
                        course: h.course_name.or(h.course_code),
                    })
                    .collect()
            });
    (planned, marked)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))] // the JNI entry point calls it
/// Shares a place; true when the server took it.
async fn share(zone: Option<&str>) -> bool {
    use crate::features::campus_map::presence::set_my_zone_stored;
    match set_my_zone_stored(zone).await {
        Ok(()) => {
            campus::save_last_error(None);
            true
        }
        Err(e) => {
            let message = e.message();
            log::warn!("background: could not share zone: {message}");
            campus::save_last_error(Some((&message, now_unix())));
            false
        }
    }
}

/// Sends a fix's grid spot only when its 30 m square differs from the last
/// one sent (or the heartbeat is due), and remembers what was sent: each fix
/// runs in a fresh process, so the memory is a small file.
async fn share_spot(spot: Option<crate::features::campus_map::grid::Spot>, lat: f64, lon: f64) {
    use crate::features::campus_map::grid;
    let now = now_unix();
    let (x, y) = grid::to_xy(lat, lon);
    let previous = campus::last_sent();
    if let Some(code) = grid::background_send(previous.as_ref(), spot, x, y, now) {
        if share(code.as_deref()).await {
            campus::save_last_sent(code.as_deref(), now);
        }
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kinds() {
        assert_eq!(Job::parse("rollcall", ""), Some(Job::RollCall));
        assert_eq!(
            Job::parse("fix", "10.5, 79.25,12"),
            Some(Job::Fix {
                lat: 10.5,
                lon: 79.25,
                accuracy_m: 12.0
            })
        );
        assert_eq!(Job::parse("fix", "10.5"), None);
        assert_eq!(Job::parse("nope", ""), None);
        assert_eq!(Job::parse("test_daily", ""), Some(Job::TestDaily));
        assert_eq!(
            Job::parse("class_alert", "515"),
            Some(Job::ClassAlert { minute: 515 })
        );
        assert_eq!(Job::parse("class_alert", ""), None);
    }
}
