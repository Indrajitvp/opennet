//! Home-screen display values computed from the same local records as the app.

mod class;
mod list;
mod mess;
mod state;

use crate::features::attendance::{
    logic,
    model::{AttendanceRecord, DayRecord},
    overrides::{logic as marks, model::OverrideStore},
    service::{self, PortalStatus},
};
use crate::features::timetable::model::LocalDateTime;

#[derive(serde::Serialize)]
pub struct Attendance {
    pub percent: String,
    pub absent: u32,
    pub updated: String,
}

/// Use the detailed screen's adjusted courses. Reconcile a private copy of the
/// saved marks so a widget refresh never writes to the account.
pub fn attendance(
    courses: &[AttendanceRecord],
    mut days: Vec<DayRecord>,
    mut edits: OverrideStore,
    status: PortalStatus,
    now: i64,
) -> Option<Attendance> {
    if courses.is_empty() {
        return None;
    }
    marks::reconcile(&mut edits, &days);
    marks::apply_to_grid(&edits, &mut days);
    let summary = logic::summarize_courses(&logic::adjust_courses(courses, &days));
    Some(Attendance {
        percent: logic::percent_text(summary.percent),
        absent: summary.absent,
        updated: state::updated(status.last_success_at, now),
    })
}

/// The timetable-driven cards and when any of them next changes, from the same
/// saved timetable, edits and academic calendar as the Timetable screen.
/// Local store only.
struct Timetable {
    class: class::ClassCard,
    list: list::ListCard,
    change: LocalDateTime,
}

fn timetable(kit: &sastrakit::Sastrakit, now: LocalDateTime) -> Option<Timetable> {
    use crate::features::timetable::{
        logic::{build_week, next_class, today_schedule},
        service::TimetableService,
    };
    let service = TimetableService::new(kit.clone());
    let data = service.cached()?;
    let (bell, edits, calendar) = (
        service.bell(),
        service.load_edits(),
        service.calendar_days(),
    );
    let today = today_schedule(&bell, &data, &edits, &calendar, now.date);
    let upcoming = next_class(now, 14, &|start| {
        build_week(&bell, &data, &edits, &calendar, start)
    });
    // The list's header and rows both come from this one date.
    let shown = list::target_date(now);
    let listed = if shown == now.date {
        today.clone()
    } else {
        today_schedule(&bell, &data, &edits, &calendar, shown)
    };
    Some(Timetable {
        class: class::class_card(&today, now, upcoming.as_ref()),
        list: list::list_card(&listed, &bell, now.date),
        change: class::next_change(&today, now).min(list::next_change(now)),
    })
}

/// Epoch milliseconds of a campus-clock moment. A skipped local time falls
/// back to a short retry, since delivery is approximate anyway.
fn at_ms(t: LocalDateTime) -> i64 {
    use chrono::TimeZone;
    chrono::Local
        .with_ymd_and_hms(
            t.date.year,
            t.date.month.into(),
            t.date.day.into(),
            (t.time.0 / 60).into(),
            (t.time.0 % 60).into(),
            0,
        )
        .earliest()
        .map_or_else(
            || chrono::Utc::now().timestamp_millis() + 15 * 60_000,
            |d| d.timestamp_millis(),
        )
}

/// Epoch milliseconds of a campus (IST) moment, independent of the device
/// timezone.
fn ist_ms(t: LocalDateTime) -> i64 {
    use chrono::TimeZone;
    chrono::FixedOffset::east_opt(330 * 60)
        .and_then(|ist| {
            ist.with_ymd_and_hms(
                t.date.year,
                t.date.month.into(),
                t.date.day.into(),
                (t.time.0 / 60).into(),
                (t.time.0 % 60).into(),
                0,
            )
            .single()
        })
        .map_or_else(
            || chrono::Utc::now().timestamp_millis() + 15 * 60_000,
            |d| d.timestamp_millis(),
        )
}

/// The mess card from the same local records the Home card reads: the
/// student's details, the hand-picked mess, the week pin and the cached menu.
/// Local store only.
fn mess_card(kit: &sastrakit::Sastrakit, now: LocalDateTime) -> mess::MessCard {
    use crate::features::mess::{
        logic::{chosen_mess, default_directory},
        service::{self as menus, MessService},
    };
    let details = crate::features::student_details::service::load(kit).ok();
    let day_scholar = details
        .as_ref()
        .is_some_and(|d| d.residence == Some(sastrakit::Residence::DayScholar));
    let service = MessService::new().ok();
    let directory = service
        .as_ref()
        .map_or_else(default_directory, MessService::cached_directory);
    let mut prefs = menus::load_prefs();
    (prefs.mess_override, prefs.override_gender) = menus::load_override(kit);
    let portal = kit.hostel().ok().flatten().map(|h| {
        (
            h.mess_name.unwrap_or_default(),
            h.hostel_name.unwrap_or_default(),
        )
    });
    let chosen = chosen_mess(
        &prefs,
        details.and_then(|d| d.gender),
        portal.as_ref().map(|(m, h)| (m.as_str(), h.as_str())),
        &directory,
    );
    let name = chosen.as_ref().map(|id| {
        directory
            .iter()
            .find(|m| &m.id == id)
            .map_or_else(|| id.0.clone(), |m| m.name.clone())
    });
    let menu = chosen.as_ref().and_then(|id| service.as_ref()?.cached(id));
    mess::mess_card(
        now,
        &mess::Source {
            day_scholar,
            mess: name.as_deref(),
            menu: menu.as_ref(),
            pin: prefs.pin.as_ref(),
        },
    )
}

/// Use the registry only to select the local store. An unreadable registry
/// must never fall back to a different account's cache.
fn active_slot() -> Option<String> {
    let registry = crate::features::auth::accounts::load();
    registry.get(&registry.active)?;
    Some(registry.active)
}

/// Build an ephemeral JNI payload. No account identifiers, course rows,
/// overrides or sign-in details go to the launcher.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn snapshot(system_dark: bool) -> String {
    use crate::features::attendance::overrides::service as edits;
    use crate::ui::theme::{prefs, ThemeMode};

    let family = prefs::load_family();
    let dark = match prefs::load_mode() {
        ThemeMode::Auto => system_dark,
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
    };
    let colors = if dark { family.dark() } else { family.light() };
    let now = crate::features::timetable::service::local_now();
    let campus = crate::features::mess::service::now_ist();
    let cards = state::read_current(active_slot, |slot| {
        let kit = super::jobs::kit_for_slot(slot)?;
        let courses = service::read_courses(&kit).unwrap_or_default();
        let attendance = attendance(
            &courses,
            service::read_days(&kit).unwrap_or_default(),
            edits::load(&kit),
            service::portal_status(&kit),
            chrono::Utc::now().timestamp(),
        );
        let cards = timetable(&kit, now);
        // The earliest moment any card changes, whichever clock it follows.
        let next = cards
            .as_ref()
            .map(|c| at_ms(c.change))
            .into_iter()
            .chain([ist_ms(mess::next_change(campus))])
            .min();
        Some(serde_json::json!({
            "attendance": attendance,
            "timetable": cards.as_ref().map(|c| &c.class),
            "list": cards.as_ref().map(|c| &c.list),
            "mess": mess_card(&kit, campus),
            "next_at_ms": next,
        }))
    });
    let signed_in = cards.is_some();
    let mut snapshot = cards.unwrap_or_else(|| serde_json::json!({}));
    snapshot["signed_in"] = signed_in.into();
    snapshot["colors"] = serde_json::json!({
        "surface": colors.surface, "primary": colors.primary, "text": colors.text,
        "muted": colors.text_muted, "secondary": colors.text_secondary, "border": colors.border,
    });
    snapshot.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::attendance::{
        model::{
            AttendanceRecord, DayRecord, HourCell, HourOverride, HourStatus, LocalDate, PeriodNo,
            PlannedSlot,
        },
        overrides::{
            logic as marks,
            model::{HourKey, OverrideStore},
        },
    };

    fn course(present: u32, absent: u32) -> AttendanceRecord {
        AttendanceRecord {
            course_code: "SYN101".into(),
            base_code: "SYN101".into(),
            course_title: None,
            semester_no: None,
            total_hours: present + absent,
            present_hours: present,
            absent_hours: absent,
            portal_percentage: None,
        }
    }

    #[test]
    fn detailed_totals_include_od_and_unposted_absence() {
        let date = LocalDate {
            year: 2026,
            month: 1,
            day: 1,
        };
        let cell = |period, raw| HourCell {
            period: PeriodNo(period),
            raw,
            effective: raw,
            override_kind: HourOverride::None,
            portal_od: false,
            course_code: Some("SYN101".into()),
            course_name: None,
            time_label: None,
            planned: PlannedSlot::Unknown,
        };
        let days = vec![DayRecord {
            date,
            follows: None,
            hours: vec![
                cell(1, HourStatus::Absent),
                cell(2, HourStatus::NotScheduled),
            ],
        }];
        let mut edits = OverrideStore::default();
        let key = |period| HourKey {
            date,
            period: PeriodNo(period),
        };
        marks::toggle_od(&mut edits, key(1), HourStatus::Absent, 100, date);
        marks::toggle_manual_absent(&mut edits, key(2), HourStatus::NotScheduled, 200, date);

        // 1 out of 2 becomes 2 out of 3, truncated as on Attendance.
        let status = PortalStatus {
            last_success_at: Some(10),
            failed: true,
        };
        let card = attendance(&[course(1, 1)], days, edits, status, 310).unwrap();
        assert_eq!(card.percent, "66.66%");
        assert_eq!(card.absent, 1);
        assert_eq!(card.updated, "Updated 5m ago");
    }

    #[test]
    fn no_courses_zero_hours_and_zero_percent_are_distinct() {
        let render = |rows: &[AttendanceRecord]| {
            attendance(
                rows,
                vec![],
                OverrideStore::default(),
                PortalStatus::default(),
                0,
            )
        };
        assert!(render(&[]).is_none());
        let empty = render(&[course(0, 0)]).unwrap();
        assert_eq!(empty.percent, "-");
        assert_eq!(empty.absent, 0);
        assert_eq!(render(&[course(0, 1)]).unwrap().percent, "0.00%");
    }

    #[test]
    fn campus_moments_are_read_on_the_ist_clock() {
        use crate::features::timetable::model::{ClockTime, LocalDate};
        // 11:00 IST is 05:30 UTC whatever the device timezone is.
        let lunch = LocalDateTime {
            date: LocalDate {
                year: 2026,
                month: 12,
                day: 3,
            },
            time: ClockTime(11 * 60),
        };
        assert_eq!(ist_ms(lunch), 1_796_275_800_000);
    }

    #[test]
    fn campus_moments_convert_to_ordered_epoch_times() {
        use crate::features::timetable::model::{ClockTime, LocalDate};
        let at = |h: u16| {
            at_ms(LocalDateTime {
                date: LocalDate {
                    year: 2026,
                    month: 12,
                    day: 3,
                },
                time: ClockTime(h * 60),
            })
        };
        assert_eq!(at(10) - at(9), 3_600_000);
    }
}
