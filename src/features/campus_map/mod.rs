//! Campus map: offline `MapLibre` view, zones and on-device zone tracking.
//!
//! - `zones`: campus zone polygons and point-in-zone lookup (pure).
//! - `tracker`: smooths GPS fixes into zone enter/leave updates (pure).
//! - `sim`: location simulator (teleport, route replay, GPS noise) for testing off campus (pure).
//! - `ui`: the map screen (`WebView` + `MapLibre` bridge).
//!
//! Design: [docs/campus-map.md](../../../docs/campus-map.md).

pub mod grid;
pub mod live;
pub mod presence;
pub mod sim;
pub mod tracker;
pub mod ui;
pub mod zones;

pub use ui::CampusMap;
