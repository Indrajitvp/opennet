//! The Supabase project compiled into this build, and one shared HTTP client.
//!
//! `SUPABASE_URL` and `SUPABASE_ANON_KEY` are read at **compile time**
//! (`option_env!`), like the release workflow does (docs/releasing.md). The
//! anon key is public by design: every table is protected by row level security.

use std::sync::OnceLock;
use std::time::Duration;

/// Project URL (no trailing slash) and anon key.
#[derive(Clone, Debug)]
pub struct SupabaseConfig {
    pub url: String,
    pub anon_key: String,
}

impl SupabaseConfig {
    /// The compiled-in project, or `None` when this build was made without it.
    pub fn from_build_env() -> Option<Self> {
        let url = option_env!("SUPABASE_URL")?.trim().trim_end_matches('/');
        let anon_key = option_env!("SUPABASE_ANON_KEY")?.trim();
        (!url.is_empty() && !anon_key.is_empty()).then(|| Self {
            url: url.to_owned(),
            anon_key: anon_key.to_owned(),
        })
    }
}

/// Shared client (connection pool), 15 s timeout.
pub fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            // Phones drop idle connections (sleep, Wi-Fi ↔ mobile data)
            // without telling us; don't reuse one that has sat for long.
            .pool_idle_timeout(Duration::from_secs(20))
            .tcp_keepalive(Duration::from_secs(15))
            .build()
            .expect("HTTP client")
    })
}
