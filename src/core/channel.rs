//! Which build this is, decided at compile time by the release workflow:
//! the official app (`Opennet-sastra/opennet`) or a dev build from a fork,
//! which sets `OPENNET_DEV_BUILD=1` (and the `.dev` package id).
//!
//! - Developer tools (Settings → App, the map's location simulator) exist only
//!   in dev builds and local debug builds.
//! - Updates come from `OPENNET_UPDATE_REPO`'s releases. The official app
//!   defaults to its own repo; a dev build without one (a private fork's
//!   releases can't be read without a token) never checks.

/// The official repository.
pub const OFFICIAL_REPO: &str = "Opennet-sastra/opennet";

/// Built by a fork's release workflow.
pub const DEV: bool = set(option_env!("OPENNET_DEV_BUILD"));

/// Settings → Developer tools and the map simulator are available.
pub const DEVELOPER_TOOLS: bool = DEV || cfg!(debug_assertions);

/// GitHub sets unused variables to "": treat that as unset.
const fn set(value: Option<&str>) -> bool {
    match value {
        Some(v) => !v.is_empty(),
        None => false,
    }
}

/// `owner/name` of the public repo this build updates from; `None`: no
/// update checks (a dev build with no public releases repo configured).
pub fn update_repo() -> Option<&'static str> {
    resolve_update_repo(DEV, option_env!("OPENNET_UPDATE_REPO"))
}

fn resolve_update_repo(dev: bool, configured: Option<&'static str>) -> Option<&'static str> {
    match configured.map(str::trim) {
        Some(repo) if !repo.is_empty() => Some(repo),
        _ if dev => None,
        _ => Some(OFFICIAL_REPO),
    }
}

/// " (dev)" after the version in dev builds.
pub fn version_suffix() -> &'static str {
    if DEV {
        " (dev)"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_source_per_build() {
        assert_eq!(resolve_update_repo(false, None), Some(OFFICIAL_REPO));
        assert_eq!(resolve_update_repo(false, Some("")), Some(OFFICIAL_REPO));
        assert_eq!(resolve_update_repo(true, None), None);
        assert_eq!(resolve_update_repo(true, Some(" ")), None);
        assert_eq!(
            resolve_update_repo(true, Some("me/opennet-dev-releases")),
            Some("me/opennet-dev-releases")
        );
    }

    #[test]
    fn empty_flag_is_unset() {
        assert!(!set(None) && !set(Some("")) && set(Some("1")));
    }
}
