//! Persists the appearance choice (mode, light theme, dark theme, typeface) to
//! one small file in the app data dir.
//! Missing from sastrakit: its `Storage` is in-memory only, so UI preferences
//! are stored here with a plain file read/write.

use std::io;
use std::path::{Path, PathBuf};

use super::fonts::Font;
use super::palette::{self, Scheme, ThemeEntry, DEFAULT_DARK, DEFAULT_LIGHT};
use super::provider::ThemeMode;

/// The single saved appearance file.
const FILE: &str = "appearance";
/// Written next to `FILE`, then renamed over it, so a crash or a failed write
/// never leaves a half-written `appearance`.
const TEMP_FILE: &str = "appearance.tmp";
/// Before the appearance file existed, the mode and the Sage/Blue family were
/// saved in these two files. They are only read, never written.
const OLD_MODE_FILE: &str = "theme-mode";
const OLD_FAMILY_FILE: &str = "theme-family";

/// Per-app writable directory.
/// - Android: the app's internal files dir, `/data/data/<package>/files`
///   (the package name is the process name in `/proc/self/cmdline`, minus a
///   `:bg` style process suffix).
/// - Desktop: `$XDG_CONFIG_HOME/opennet`, `~/.config/opennet` or
///   `%APPDATA%\opennet`.
pub(crate) fn data_dir() -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        let cmdline = std::fs::read("/proc/self/cmdline").ok()?;
        let package = cmdline.split(|b| *b == 0).next()?;
        let package = std::str::from_utf8(package).ok()?.trim();
        // Background jobs run in "<package>:bg"; the data folder is the app's.
        let package = package.split(':').next().unwrap_or(package);
        return (!package.is_empty()).then(|| PathBuf::from(format!("/data/data/{package}/files")));
    }
    let env_dir = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    env_dir("XDG_CONFIG_HOME")
        .or_else(|| env_dir("APPDATA"))
        .or_else(|| env_dir("HOME").map(|h| h.join(".config")))
        .map(|base| base.join("opennet"))
}

/// What the person chose: a mode, one theme per OS mode, and an optional
/// typeface override (`Font::Auto` = each theme's own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub mode: ThemeMode,
    /// Theme id used when the app is light.
    pub light: &'static str,
    /// Theme id used when the app is dark.
    pub dark: &'static str,
    pub font: Font,
}

impl Default for Appearance {
    /// Fresh install: follow the system, Carbon Coral in both modes.
    fn default() -> Self {
        Self {
            mode: ThemeMode::Auto,
            light: DEFAULT_LIGHT,
            dark: DEFAULT_DARK,
            font: Font::Auto,
        }
    }
}

impl Appearance {
    /// The same choice with each slot holding a theme of its own scheme; a
    /// misplaced or unknown id falls back to that slot's default.
    pub fn normalized(self) -> Self {
        Self {
            light: slot(self.light, Scheme::Light, DEFAULT_LIGHT),
            dark: slot(self.dark, Scheme::Dark, DEFAULT_DARK),
            ..self
        }
    }

    const fn is_dark(&self, system_dark: bool) -> bool {
        match self.mode {
            ThemeMode::Auto => system_dark,
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
        }
    }

    /// Id of the theme in force. Auto uses the light theme in the light OS
    /// mode and the dark theme in the dark one.
    pub const fn resolved_id(&self, system_dark: bool) -> &'static str {
        if self.is_dark(system_dark) {
            self.dark
        } else {
            self.light
        }
    }

    /// The theme in force (see [`Appearance::resolved_id`]).
    pub fn resolved(&self, system_dark: bool) -> &'static ThemeEntry {
        let scheme = if self.is_dark(system_dark) {
            Scheme::Dark
        } else {
            Scheme::Light
        };
        palette::resolve(self.resolved_id(system_dark), scheme)
    }

    /// The typeface in force: the override, else the theme's own.
    pub fn resolved_font(&self, system_dark: bool) -> Font {
        match self.font {
            Font::Auto => self.resolved(system_dark).font,
            chosen => chosen,
        }
    }

    fn to_text(self) -> String {
        format!(
            "mode={}\nlight={}\ndark={}\nfont={}\n",
            self.mode.attr(),
            self.light,
            self.dark,
            self.font.attr()
        )
    }

    /// `None` when no line is recognised (empty, garbage, wrong file). Single
    /// unknown values fall back to the default for that field only.
    fn from_text(text: &str) -> Option<Self> {
        let mut found = false;
        let mut out = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "mode" => {
                    found = true;
                    out.mode = parse_mode(value);
                }
                "light" => {
                    found = true;
                    out.light = slot(value, Scheme::Light, DEFAULT_LIGHT);
                }
                "dark" => {
                    found = true;
                    out.dark = slot(value, Scheme::Dark, DEFAULT_DARK);
                }
                "font" => {
                    found = true;
                    out.font = Font::ALL
                        .into_iter()
                        .find(|f| f.attr() == value)
                        .unwrap_or_default();
                }
                _ => {}
            }
        }
        found.then_some(out)
    }
}

/// A saved theme id for `scheme`, or `default` when unknown or of the other scheme.
fn slot(id: &str, scheme: Scheme, default: &'static str) -> &'static str {
    palette::find(id)
        .filter(|entry| entry.scheme == scheme)
        .map_or(default, |entry| entry.id)
}

fn parse_mode(text: &str) -> ThemeMode {
    ThemeMode::ALL
        .into_iter()
        .find(|m| m.attr() == text.trim())
        .unwrap_or_default()
}

/// Reads the saved appearance. Falls back to the old mode/family files, then to
/// the defaults, when the file is missing or unreadable; never fails.
pub fn load() -> Appearance {
    data_dir().map(|dir| load_from(&dir)).unwrap_or_default()
}

/// Writes the appearance to disk. The caller shows the error and keeps the
/// previous choice when this fails.
pub fn save(appearance: &Appearance) -> io::Result<()> {
    let dir = data_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no data dir"))?;
    save_to(&dir, appearance)
}

fn load_from(dir: &Path) -> Appearance {
    match std::fs::read_to_string(dir.join(FILE)) {
        Ok(text) => Appearance::from_text(&text).unwrap_or_default(),
        // Only a person who never saved an appearance can still have old files.
        Err(e) if e.kind() == io::ErrorKind::NotFound => migrate(dir),
        Err(_) => Appearance::default(),
    }
}

/// Anyone with a saved mode or family file keeps it: the family maps to the
/// matching legacy Sage/Blue pair. With neither file this is the default.
fn migrate(dir: &Path) -> Appearance {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let (mode, family) = (read(OLD_MODE_FILE), read(OLD_FAMILY_FILE));
    if mode.is_none() && family.is_none() {
        return Appearance::default();
    }
    let family = match family.as_deref().map(str::trim) {
        Some("blue") => "blue",
        _ => "sage",
    };
    Appearance {
        mode: mode.as_deref().map(parse_mode).unwrap_or_default(),
        light: slot(&format!("{family}-light"), Scheme::Light, DEFAULT_LIGHT),
        dark: slot(&format!("{family}-dark"), Scheme::Dark, DEFAULT_DARK),
        font: Font::Auto,
    }
}

/// Temp file + rename: the old complete file stays until the new one is whole.
fn save_to(dir: &Path, appearance: &Appearance) -> io::Result<()> {
    use std::io::Write as _;
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(TEMP_FILE);
    let written = std::fs::File::create(&temp).and_then(|mut file| {
        file.write_all(appearance.to_text().as_bytes())?;
        file.sync_all()
    });
    let result = written.and_then(|()| std::fs::rename(&temp, dir.join(FILE)));
    if result.is_err() {
        // Best effort; a leftover temp file is ignored by `load`.
        let _ = std::fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_round_trips_and_defaults() {
        for m in ThemeMode::ALL {
            assert_eq!(parse_mode(m.attr()), m);
        }
        assert_eq!(parse_mode("light\n"), ThemeMode::Light);
        assert_eq!(parse_mode("garbage"), ThemeMode::Auto);
    }
}

#[cfg(test)]
mod appearance_tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh empty directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "opennet-appearance-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn chosen() -> Appearance {
        Appearance {
            mode: ThemeMode::Dark,
            light: "swiss-light",
            dark: "midas-dark",
            font: Font::Manrope,
        }
    }

    #[test]
    fn fresh_install_follows_system_with_coral_in_both_modes() {
        let choice = Appearance::default();
        assert_eq!(choice.mode, ThemeMode::Auto);
        assert_eq!(choice.resolved_id(false), "carbon-coral-light");
        assert_eq!(choice.resolved_id(true), "carbon-coral-dark");
    }

    #[test]
    fn fresh_directory_loads_the_default() {
        let dir = TempDir::new();
        assert_eq!(load_from(&dir.0), Appearance::default());
    }

    #[test]
    fn auto_uses_the_light_theme_in_light_and_the_dark_theme_in_dark() {
        let choice = Appearance {
            mode: ThemeMode::Auto,
            ..chosen()
        };
        assert_eq!(choice.resolved_id(false), "swiss-light");
        assert_eq!(choice.resolved_id(true), "midas-dark");
        assert_eq!(choice.resolved(false).id, "swiss-light");
        assert_eq!(choice.resolved(true).id, "midas-dark");
    }

    #[test]
    fn fixed_modes_ignore_the_system_setting() {
        let light = Appearance {
            mode: ThemeMode::Light,
            ..chosen()
        };
        let dark = Appearance {
            mode: ThemeMode::Dark,
            ..chosen()
        };
        for system_dark in [false, true] {
            assert_eq!(light.resolved_id(system_dark), "swiss-light");
            assert_eq!(dark.resolved_id(system_dark), "midas-dark");
        }
    }

    #[test]
    fn auto_font_is_the_themes_own_and_an_override_wins() {
        let auto = Appearance::default();
        assert_eq!(auto.resolved_font(true), Font::InterPlex);
        let midas = Appearance {
            dark: "midas-dark",
            mode: ThemeMode::Dark,
            ..auto
        };
        assert_eq!(midas.resolved_font(false), Font::BarlowDm);
        let overridden = Appearance {
            font: Font::Geist,
            ..midas
        };
        assert_eq!(overridden.resolved_font(false), Font::Geist);
    }

    #[test]
    fn saved_choice_survives_a_restart() {
        let dir = TempDir::new();
        save_to(&dir.0, &chosen()).unwrap();
        assert_eq!(load_from(&dir.0), chosen());
        // A later save replaces it.
        let next = Appearance {
            mode: ThemeMode::Light,
            ..chosen()
        };
        save_to(&dir.0, &next).unwrap();
        assert_eq!(load_from(&dir.0), next);
        assert!(!dir.0.join(TEMP_FILE).exists());
    }

    #[test]
    fn failed_write_keeps_the_previous_file() {
        let dir = TempDir::new();
        save_to(&dir.0, &chosen()).unwrap();
        // A directory where the temp file goes makes the write fail.
        std::fs::create_dir(dir.0.join(TEMP_FILE)).unwrap();
        let attempt = Appearance {
            mode: ThemeMode::Light,
            ..chosen()
        };
        assert!(save_to(&dir.0, &attempt).is_err());
        assert_eq!(load_from(&dir.0), chosen());
    }

    #[test]
    fn leftover_half_written_temp_file_is_ignored() {
        let dir = TempDir::new();
        save_to(&dir.0, &chosen()).unwrap();
        std::fs::write(dir.0.join(TEMP_FILE), "mode=li").unwrap();
        assert_eq!(load_from(&dir.0), chosen());
    }

    #[test]
    fn corrupt_file_falls_back_to_the_defaults() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join(FILE), "\u{0}\u{1}not an appearance").unwrap();
        assert_eq!(load_from(&dir.0), Appearance::default());
        std::fs::write(dir.0.join(FILE), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(load_from(&dir.0), Appearance::default());
        std::fs::write(dir.0.join(FILE), "").unwrap();
        assert_eq!(load_from(&dir.0), Appearance::default());
    }

    #[test]
    fn unknown_or_misplaced_values_fall_back_per_field() {
        let dir = TempDir::new();
        // `delft-light` is not a dark theme; `nope` does not exist.
        std::fs::write(
            dir.0.join(FILE),
            "mode=dark\nlight=nope\ndark=delft-light\nfont=comic\n",
        )
        .unwrap();
        let loaded = load_from(&dir.0);
        assert_eq!(loaded.mode, ThemeMode::Dark);
        assert_eq!(loaded.light, DEFAULT_LIGHT);
        assert_eq!(loaded.dark, DEFAULT_DARK);
        assert_eq!(loaded.font, Font::Auto);
    }

    #[test]
    fn old_mode_and_family_files_migrate_to_sage_or_blue() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join(OLD_MODE_FILE), "dark").unwrap();
        std::fs::write(dir.0.join(OLD_FAMILY_FILE), "blue").unwrap();
        let loaded = load_from(&dir.0);
        assert_eq!(loaded.mode, ThemeMode::Dark);
        assert_eq!(loaded.light, "blue-light");
        assert_eq!(loaded.dark, "blue-dark");
        assert_eq!(loaded.font, Font::Auto);
    }

    #[test]
    fn a_saved_mode_alone_keeps_sage() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join(OLD_MODE_FILE), "light").unwrap();
        let loaded = load_from(&dir.0);
        assert_eq!(loaded.mode, ThemeMode::Light);
        assert_eq!(loaded.light, "sage-light");
        assert_eq!(loaded.dark, "sage-dark");
    }

    #[test]
    fn a_saved_family_alone_keeps_auto_mode() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join(OLD_FAMILY_FILE), "sage").unwrap();
        let loaded = load_from(&dir.0);
        assert_eq!(loaded.mode, ThemeMode::Auto);
        assert_eq!((loaded.light, loaded.dark), ("sage-light", "sage-dark"));
    }

    #[test]
    fn a_garbled_appearance_file_does_not_resurrect_the_old_files() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join(OLD_FAMILY_FILE), "blue").unwrap();
        std::fs::write(dir.0.join(FILE), "").unwrap();
        assert_eq!(load_from(&dir.0), Appearance::default());
    }

    #[test]
    fn a_theme_in_the_wrong_slot_is_normalised() {
        let wrong = Appearance {
            light: "midas-dark",
            dark: "rose-dawn-light",
            ..Appearance::default()
        };
        let fixed = wrong.normalized();
        assert_eq!((fixed.light, fixed.dark), (DEFAULT_LIGHT, DEFAULT_DARK));
        assert_eq!(chosen().normalized(), chosen());
    }

    #[test]
    fn the_appearance_file_wins_over_the_old_files() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join(OLD_FAMILY_FILE), "blue").unwrap();
        save_to(&dir.0, &chosen()).unwrap();
        assert_eq!(load_from(&dir.0), chosen());
    }

    #[test]
    fn legacy_themes_round_trip_and_resolve() {
        let dir = TempDir::new();
        let sage = Appearance {
            mode: ThemeMode::Auto,
            light: "sage-light",
            dark: "sage-dark",
            font: Font::Auto,
        };
        save_to(&dir.0, &sage).unwrap();
        assert_eq!(load_from(&dir.0), sage);
        assert_eq!(sage.resolved(true).id, "sage-dark");
        assert_eq!(sage.resolved(false).id, "sage-light");
        assert_eq!(sage.resolved_font(true), Font::Urbanist);
    }
}
