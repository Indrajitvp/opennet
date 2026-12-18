//! Pure update rules: version parsing and comparison, the once-a-day check
//! and picking the release to offer. No IO, no clock.

use serde::Deserialize;

/// Seconds between automatic checks.
pub const CHECK_EVERY_SECS: i64 = 24 * 60 * 60;

/// A release the app can update to.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct UpdateInfo {
    /// "0.1.5" (no leading "v").
    pub version: String,
    /// Direct APK download, or the release page when it has no APK.
    pub download_url: String,
    /// The release page (notes).
    pub page_url: String,
}

/// The parts of a GitHub release the check reads.
#[derive(Clone, Debug, Deserialize)]
pub struct ReleaseDto {
    pub tag_name: String,
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<AssetDto>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AssetDto {
    pub name: String,
    pub browser_download_url: String,
}

/// "v0.1.5" / "0.1.5" -> (0, 1, 5). Extra parts or suffixes ("-rc1") make it `None`.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches('v');
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// True when `candidate` is a strictly newer version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

/// An automatic check is due when none ran yet or the last one is a day old
/// (or the clock went backwards).
pub fn check_due(last_check: Option<i64>, now: i64) -> bool {
    last_check.is_none_or(|last| now < last || now - last >= CHECK_EVERY_SECS)
}

/// The newest published (non-draft) release with a valid version tag.
/// Prefers the stable-named APK, then a versioned one (`opennet-vX.Y.Z-arm64.apk`),
/// then the release page. `*-android-arm64.apk` is the old package's farewell
/// build (or a release from before the move), never this app.
pub fn pick_release(releases: &[ReleaseDto]) -> Option<UpdateInfo> {
    let release = releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| parse_version(&r.tag_name).map(|v| (v, r)))
        .max_by_key(|(v, _)| *v)?
        .1;
    let apk = |want: &dyn Fn(&str) -> bool| {
        release
            .assets
            .iter()
            .find(|a| want(&a.name))
            .map(|a| a.browser_download_url.clone())
    };
    let download_url = apk(&|n| n == super::STABLE_APK_NAME)
        .or_else(|| apk(&|n| n.ends_with("-arm64.apk") && !n.ends_with("android-arm64.apk")))
        .unwrap_or_else(|| release.html_url.clone());
    Some(UpdateInfo {
        version: release.tag_name.trim_start_matches('v').to_string(),
        download_url,
        page_url: release.html_url.clone(),
    })
}

/// What to show: the release when it is newer than `current` and the user
/// has not dismissed that exact version.
pub fn offer<'a>(
    latest: Option<&'a UpdateInfo>,
    current: &str,
    dismissed: Option<&str>,
) -> Option<&'a UpdateInfo> {
    latest.filter(|u| is_newer(&u.version, current) && dismissed != Some(u.version.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool, assets: &[&str]) -> ReleaseDto {
        ReleaseDto {
            tag_name: tag.into(),
            html_url: format!("https://x/{tag}"),
            draft,
            assets: assets
                .iter()
                .map(|n| AssetDto {
                    name: (*n).into(),
                    browser_download_url: format!("https://dl/{n}"),
                })
                .collect(),
        }
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v0.1.10"), Some((0, 1, 10)));
        assert_eq!(parse_version("0.2.0-rc1"), None);
        assert!(is_newer("v0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.4", "0.1.4"));
        assert!(!is_newer("0.1.3", "0.1.4"));
        assert!(!is_newer("garbage", "0.1.4"));
    }

    #[test]
    fn checks_once_a_day() {
        assert!(check_due(None, 100));
        assert!(!check_due(Some(100), 100 + CHECK_EVERY_SECS - 1));
        assert!(check_due(Some(100), 100 + CHECK_EVERY_SECS));
        assert!(check_due(Some(500), 100));
    }

    #[test]
    fn picks_newest_published_release_and_its_apk() {
        let list = vec![
            release("v0.1.4", false, &["opennet-v0.1.4-android-arm64.apk"]),
            release("v0.2.0", true, &[]),
            release(
                "v0.1.10",
                false,
                &[
                    "opennet-android-arm64.apk", // the old package's farewell build
                    "opennet-v0.1.10-arm64.apk",
                    "opennet-arm64.apk",
                ],
            ),
            release("nightly", false, &[]),
        ];
        let u = pick_release(&list).unwrap();
        assert_eq!(u.version, "0.1.10");
        assert_eq!(u.download_url, "https://dl/opennet-arm64.apk");

        let only_versioned = vec![release(
            "v0.1.4",
            false,
            &["opennet-android-arm64.apk", "opennet-v0.1.4-arm64.apk"],
        )];
        assert_eq!(
            pick_release(&only_versioned).unwrap().download_url,
            "https://dl/opennet-v0.1.4-arm64.apk"
        );
        // Only the old package's APK: the release page, never that file.
        let old_only = vec![release(
            "v0.1.4",
            false,
            &[
                "opennet-v0.1.4-android-arm64.apk",
                "opennet-android-arm64.apk",
            ],
        )];
        assert_eq!(
            pick_release(&old_only).unwrap().download_url,
            "https://x/v0.1.4"
        );
        let no_apk = vec![release("v0.1.4", false, &["notes.txt"])];
        assert_eq!(
            pick_release(&no_apk).unwrap().download_url,
            "https://x/v0.1.4"
        );
        assert!(pick_release(&[]).is_none());
    }

    #[test]
    fn offer_skips_old_and_dismissed() {
        let u = UpdateInfo {
            version: "0.1.5".into(),
            download_url: String::new(),
            page_url: String::new(),
        };
        assert!(offer(Some(&u), "0.1.4", None).is_some());
        assert!(offer(Some(&u), "0.1.4", Some("0.1.5")).is_none());
        assert!(offer(Some(&u), "0.1.5", None).is_none());
        assert!(offer(None, "0.1.4", None).is_none());
    }
}
