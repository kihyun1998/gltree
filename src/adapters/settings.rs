//! The settings of `gltree serve`'s page: `~/.gltree/settings.toml`.

use crate::adapters::lock;
use crate::tracker::Error;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The intervals automatic refresh takes, in minutes.
pub const REFRESH_MINUTES: [u32; 5] = [15, 30, 60, 180, 720];

/// The colours the page uses: the system's choice, or one of the two whatever the system says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// The settings as kept in their file; a key left out has its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub auto_refresh: bool,
    pub refresh_minutes: u32,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            auto_refresh: true,
            refresh_minutes: 60,
            theme: Theme::System,
        }
    }
}

/// The settings to change; one left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Change {
    pub auto_refresh: Option<bool>,
    pub refresh_minutes: Option<u32>,
    pub theme: Option<Theme>,
}

impl Settings {
    /// `settings.toml` in `.gltree` under `home`.
    pub fn file_in(home: &Path) -> PathBuf {
        home.join(".gltree").join("settings.toml")
    }

    /// The settings `file` holds; the defaults when there is no file.
    pub fn load(file: &Path) -> Result<Settings, Error> {
        let read: Settings = lock::read(file, &named(file))?;
        match interval_error(read.refresh_minutes) {
            Some(why) => Err(Error::malformed(named(file), why)),
            None => Ok(read),
        }
    }

    /// These settings with `change` made; refuses an interval that is not one of
    /// `REFRESH_MINUTES`.
    pub fn with(&self, change: &Change) -> Result<Settings, Error> {
        let next = Settings {
            auto_refresh: change.auto_refresh.unwrap_or(self.auto_refresh),
            refresh_minutes: change.refresh_minutes.unwrap_or(self.refresh_minutes),
            theme: change.theme.unwrap_or(self.theme),
        };
        match interval_error(next.refresh_minutes) {
            Some(why) => Err(Error::Refused(why)),
            None => Ok(next),
        }
    }

    /// Makes `change` to the settings as `file` holds them now, and returns the result; the file is
    /// left as it was when it cannot be read or the change is refused.
    pub fn change(file: &Path, change: &Change) -> Result<Settings, Error> {
        lock::change(file, &named(file), || {
            let next = Settings::load(file)?.with(change)?;
            Ok((next.clone(), next))
        })
    }
}

fn named(file: &Path) -> String {
    format!("the settings {}", file.display())
}

fn interval_error(minutes: u32) -> Option<String> {
    (!REFRESH_MINUTES.contains(&minutes)).then(|| {
        let known: Vec<String> = REFRESH_MINUTES.iter().map(u32::to_string).collect();
        format!(
            "automatic refresh takes {} minutes, not {minutes}",
            known.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gltree-{}-settings-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn with_no_file_the_page_refreshes_every_hour_in_the_systems_colours() {
        let dir = scratch("none");
        let read = Settings::load(&Settings::file_in(&dir)).unwrap();
        assert_eq!(
            (read.auto_refresh, read.refresh_minutes, read.theme),
            (true, 60, Theme::System)
        );
        assert!(!dir.join(".gltree").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_change_is_made_to_what_the_file_holds_then_and_keeps_the_rest() {
        let dir = scratch("change");
        let file = Settings::file_in(&dir);
        let dark = Change {
            theme: Some(Theme::Dark),
            ..Change::default()
        };
        Settings::change(&file, &dark).unwrap();
        std::fs::write(&file, "theme = \"dark\"\nrefresh_minutes = 180\n").unwrap();
        let off = Change {
            auto_refresh: Some(false),
            ..Change::default()
        };
        let kept = Settings {
            auto_refresh: false,
            refresh_minutes: 180,
            theme: Theme::Dark,
        };
        assert_eq!(Settings::change(&file, &off).unwrap(), kept);
        assert_eq!(Settings::load(&file).unwrap(), kept);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_breaks_the_rules_is_malformed_names_itself_and_is_never_written_over() {
        let dir = scratch("malformed");
        let file = Settings::file_in(&dir);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        for (text, says) in [
            ("not toml", "settings.toml"),
            ("theme = \"blue\"\n", "blue"),
            ("colour = \"dark\"\n", "colour"),
            ("refresh_minutes = 45\n", "not 45"),
            ("refresh_minutes = 0\n", "not 0"),
        ] {
            std::fs::write(&file, text).unwrap();
            let change = Change {
                auto_refresh: Some(false),
                ..Change::default()
            };
            for e in [
                Settings::load(&file).unwrap_err(),
                Settings::change(&file, &change).unwrap_err(),
            ] {
                let e = e.to_string();
                assert!(
                    e.contains("the settings") && e.contains("malformed") && e.contains(says),
                    "{text}: {e}"
                );
            }
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_interval_that_is_not_offered_is_refused_and_nothing_is_written() {
        let dir = scratch("interval");
        let file = Settings::file_in(&dir);
        let change = Change {
            refresh_minutes: Some(1),
            ..Change::default()
        };
        let e = Settings::change(&file, &change).unwrap_err().to_string();
        assert!(e.contains("15, 30, 60, 180, 720 minutes, not 1"), "{e}");
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
