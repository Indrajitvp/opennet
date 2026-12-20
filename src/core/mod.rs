//! App-wide platform services that are not a feature: logging, the Supabase
//! client, the portal-sync worker thread.

pub mod channel;
pub mod supabase;
pub mod sync_worker;

/// sastrakit logs through the `log` facade; install a platform logger so its
/// output shows up (`RUST_LOG=debug` on desktop, logcat on Android).
pub fn init_logging() {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    #[cfg(not(target_os = "android"))]
    env_logger::init();
}
