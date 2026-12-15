//! Route screens: one component per `ui::layout::Route` variant.
//!
//! These are placeholders that establish the app's structure (tab roots,
//! pushed detail screens, navigation). Each is replaced by the feature's own
//! screen (`features/<name>/ui/screen.rs`) as that feature is built.

use dioxus::prelude::*;

use crate::features::campus_map;
use crate::ui::layout::{Route, Screen, TopBar};
use crate::ui::primitives::{Card, EmptyState, IconName, ListRow, Section};

/// Placeholder body for a screen whose feature is not built yet.
#[component]
fn ComingSoon(icon: IconName, title: String, message: String) -> Element {
    rsx! {
        EmptyState { icon, title, message }
    }
}

/// A tab root: large title, no Back button, tab bar visible.
#[component]
fn TabRoot(title: String, icon: IconName, blurb: String, actions: Option<Element>) -> Element {
    rsx! {
        Screen {
            header: rsx! { TopBar { title: title.clone(), actions } },
            ComingSoon { icon, title: "{title} is on its way", message: blurb }
        }
    }
}

/// A pushed detail screen: Back button, tab bar hidden.
#[component]
fn Detail(title: String, icon: IconName, blurb: String) -> Element {
    rsx! {
        Screen {
            header: rsx! { TopBar { title: title.clone(), back: true } },
            ComingSoon { icon, title: "{title} is on its way", message: blurb }
        }
    }
}

// ── Outside the shell ──────────────────────────────────────────────────────

pub use crate::features::account::Welcome;
pub use crate::features::auth::{Login, SyncStatus};

#[component]
pub fn NotFound(segments: Vec<String>) -> Element {
    let path = segments.join("/");
    rsx! {
        Screen {
            header: rsx! { TopBar { title: "Not found", back: true } },
            EmptyState {
                icon: IconName::Compass,
                title: "Nothing here",
                message: "There's no screen at /{path}.",
                action_label: "Go home",
                on_action: move |()| { navigator().replace(Route::Home {}); },
            }
        }
    }
}

// ── Tab roots ──────────────────────────────────────────────────────────────

#[component]
pub fn Home() -> Element {
    rsx! {
        crate::features::home::HomeScreen {}
    }
}

#[component]
pub fn Timetable() -> Element {
    rsx! {
        crate::features::timetable::TimetableScreen {}
    }
}

#[component]
pub fn Attendance() -> Element {
    rsx! {
        crate::features::attendance::ui::AttendanceScreen {}
    }
}

#[component]
pub fn CampusMap() -> Element {
    rsx! {
        campus_map::CampusMap {}
    }
}

/// One More-menu entry: title, subtitle, icon, destination.
type Link = (&'static str, &'static str, IconName, Route);

#[component]
fn LinkGroup(title: String, links: Vec<Link>) -> Element {
    rsx! {
        Section { title,
            Card { padded: false,
                for (t, sub, icon, route) in links {
                    ListRow {
                        key: "{t}",
                        title: t,
                        subtitle: sub,
                        leading: icon,
                        onclick: move |_| { navigator().push(route.clone()); },
                    }
                }
            }
        }
    }
}

#[component]
pub fn More() -> Element {
    let day_scholar = crate::features::student_details::use_details().is_day_scholar();
    let mut groups: [(&str, Vec<Link>); 3] = [
        (
            "Academics",
            vec![
                (
                    "Internal marks",
                    "CIA and assignment scores",
                    IconName::FileText,
                    Route::Marks {},
                ),
                (
                    "Grades & CGPA",
                    "Results and calculator",
                    IconName::Award,
                    Route::Grades {},
                ),
                (
                    "Exam schedule",
                    "Upcoming exams and halls",
                    IconName::Clipboard,
                    Route::Exams {},
                ),
                (
                    "Courses",
                    "Registered this semester",
                    IconName::Book,
                    Route::Courses {},
                ),
                (
                    "Academic calendar",
                    "Holidays, CIAs, events",
                    IconName::Calendar,
                    Route::Calendar {},
                ),
            ],
        ),
        (
            "Campus",
            vec![
                (
                    "Updates",
                    "News and circulars",
                    IconName::Bell,
                    Route::Updates {},
                ),
                (
                    "Faculty",
                    "Directory and contacts",
                    IconName::Users,
                    Route::Faculty {},
                ),
                (
                    "Hostel",
                    "Room and in/out logs",
                    IconName::Building,
                    Route::Hostel {},
                ),
                (
                    "Friends",
                    "Compare timetables",
                    IconName::Users,
                    Route::Friends {},
                ),
            ],
        ),
        (
            "You",
            vec![
                (
                    "Profile",
                    "Your student details",
                    IconName::User,
                    Route::Profile {},
                ),
                (
                    "Fees",
                    "Dues, payments and receipts",
                    IconName::FileText,
                    Route::Fees {},
                ),
                (
                    "Settings",
                    "Appearance and preferences",
                    IconName::Settings,
                    Route::Settings {},
                ),
                (
                    "Share opennet",
                    "QR code and links for friends",
                    IconName::Users,
                    Route::Share {},
                ),
                (
                    "About opennet",
                    "Our promises, plans and website",
                    IconName::Info,
                    Route::About {},
                ),
            ],
        ),
    ];
    if day_scholar {
        for (_, links) in &mut groups {
            links.retain(|(_, _, _, route)| *route != Route::Hostel {});
        }
    }
    rsx! {
        Screen {
            header: rsx! { TopBar { title: "More" } },
            for (title, links) in groups {
                LinkGroup {
                    key: "{title}",
                    title,
                    links,
                }
            }
        }
    }
}

// ── Pushed detail screens ──────────────────────────────────────────────────

#[component]
pub fn Marks() -> Element {
    rsx! {
        crate::features::internal_marks::ui::InternalMarksScreen {}
    }
}

#[component]
pub fn Exams() -> Element {
    rsx! {
        crate::features::exam_schedule::ExamScheduleScreen {}
    }
}

/// Friends on the campus map: invite codes, ghost mode, remove.
#[component]
pub fn MapFriends() -> Element {
    rsx! {
        crate::features::campus_map::ui::MapFriendsScreen {}
    }
}

#[component]
pub fn Friends() -> Element {
    rsx! {
        crate::features::timetable::ui::screen::FriendsScreen {}
    }
}

#[component]
pub fn Grades() -> Element {
    rsx! {
        crate::features::cgpa::ui::CgpaScreen {}
    }
}

#[component]
pub fn Calendar() -> Element {
    rsx! {
        crate::features::academic_calendar::AcademicCalendarScreen {}
    }
}

#[component]
pub fn Hostel() -> Element {
    rsx! {
        crate::features::attendance::hostel::ui::HostelAttendanceScreen {}
    }
}

#[component]
pub fn Fees() -> Element {
    rsx! {
        crate::features::fees::FeesScreen {}
    }
}

#[component]
pub fn Courses() -> Element {
    rsx! {
        crate::features::courses::CoursesScreen {}
    }
}

#[component]
pub fn CourseSyllabus(code: String) -> Element {
    rsx! {
        crate::features::syllabus::SyllabusViewerScreen { code }
    }
}

#[component]
pub fn Updates() -> Element {
    rsx! {
        crate::features::updates::UpdatesScreen {}
    }
}

#[component]
pub fn Curriculum() -> Element {
    rsx! {
        crate::features::syllabus::ui::curriculum::CurriculumScreen {}
    }
}

#[component]
pub fn Faculty() -> Element {
    rsx! {
        crate::features::faculty::FacultyScreen {}
    }
}

#[component]
pub fn Settings() -> Element {
    rsx! {
        crate::features::settings::SettingsScreen {}
    }
}

#[component]
pub fn Share() -> Element {
    rsx! {
        crate::features::share::ShareScreen {}
    }
}

#[component]
pub fn About() -> Element {
    rsx! {
        crate::features::about::AboutScreen {}
    }
}

#[component]
pub fn Profile() -> Element {
    rsx! {
        crate::features::student_details::ProfileScreen {}
    }
}
