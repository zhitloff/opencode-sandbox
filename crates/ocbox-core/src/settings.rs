//! User-level settings that live outside the managed docker project.
//!
//! The only setting for now is the list of workspace directories chosen
//! earlier: the workspace page offers them so a previous project can be picked
//! again. The file is `~/.opencode-sandbox/settings.json`, next to the default
//! workspace, and never travels with `docker-opencode/`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::config::{ConfigError, FileIo, home_dir, normalize};

const RECENT_KEY: &str = "recentWorkspaces";

/// Settings read from and written to the application settings file.
#[derive(Clone, Debug, Default)]
pub struct AppSettings {
    path: Option<PathBuf>,
    recent_workspaces: Vec<PathBuf>,
}

impl AppSettings {
    /// Reads the settings file from its default location. A missing or broken
    /// file is not an error: the app simply starts with empty settings.
    pub fn load() -> Self {
        Self::load_from(default_settings_path())
    }

    /// Reads settings from `path`; used by tests and by [`AppSettings::load`].
    pub fn load_from(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut settings = Self {
            path: Some(path.clone()),
            recent_workspaces: Vec::new(),
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return settings;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return settings;
        };
        let Some(items) = value.get(RECENT_KEY).and_then(Value::as_array) else {
            return settings;
        };
        // The file stores the most recent first; `remember` inserts in front,
        // so walk the list backwards to keep the original order.
        for item in items.iter().rev() {
            if let Some(raw) = item.as_str() {
                settings.remember(Path::new(raw));
            }
        }
        settings
    }

    pub fn recent_workspaces(&self) -> &[PathBuf] {
        &self.recent_workspaces
    }

    /// Puts `path` in front of the recent list, dropping duplicates. The list
    /// has no size limit. Returns `true` when the list actually changed.
    pub fn remember(&mut self, path: &Path) -> bool {
        if path.as_os_str().is_empty() || path.to_string_lossy().trim().is_empty() {
            return false;
        }
        let path = normalize(path);
        let before = self.recent_workspaces.clone();
        self.recent_workspaces.retain(|entry| entry != &path);
        self.recent_workspaces.insert(0, path);
        self.recent_workspaces != before
    }

    /// Drops the recent workspace at `index`. Returns `true` when an entry was
    /// removed.
    pub fn forget(&mut self, index: usize) -> bool {
        if index < self.recent_workspaces.len() {
            self.recent_workspaces.remove(index);
            true
        } else {
            false
        }
    }

    pub fn save(&self) -> Result<(), ConfigError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let entries = Value::Array(
            self.recent_workspaces
                .iter()
                .map(|entry| Value::String(entry.to_string_lossy().into_owned()))
                .collect(),
        );
        let mut object = Map::new();
        object.insert(RECENT_KEY.to_string(), entries);
        let text = serde_json::to_string_pretty(&Value::Object(object)).unwrap_or_default();
        FileIo::write(path, &format!("{text}\n"))
    }
}

/// `~/.opencode-sandbox/settings.json`.
pub fn default_settings_path() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".opencode-sandbox")
        .join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn temp_settings() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ocbox-settings-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn remembers_recent_workspaces_newest_first() {
        let mut settings = AppSettings::load_from(temp_settings());
        assert!(settings.recent_workspaces().is_empty());

        settings.remember(Path::new("/tmp/first"));
        settings.remember(Path::new("/tmp/second"));
        assert_eq!(
            settings.recent_workspaces(),
            [PathBuf::from("/tmp/second"), PathBuf::from("/tmp/first")]
        );

        // Повторный выбор поднимает каталог наверх, но не дублирует его.
        settings.remember(Path::new("/tmp/first/"));
        assert_eq!(
            settings.recent_workspaces(),
            [PathBuf::from("/tmp/first"), PathBuf::from("/tmp/second")]
        );
    }

    #[test]
    fn recent_list_keeps_every_entry() {
        let mut settings = AppSettings::load_from(temp_settings());
        for index in 0..24 {
            settings.remember(Path::new(&format!("/tmp/project-{index}")));
        }
        assert_eq!(settings.recent_workspaces().len(), 24);
        assert_eq!(
            settings.recent_workspaces()[0],
            PathBuf::from("/tmp/project-23")
        );
        assert_eq!(
            settings.recent_workspaces()[23],
            PathBuf::from("/tmp/project-0")
        );
    }

    #[test]
    fn forgetting_removes_only_the_given_entry() {
        let mut settings = AppSettings::load_from(temp_settings());
        settings.remember(Path::new("/tmp/one"));
        settings.remember(Path::new("/tmp/two"));
        settings.remember(Path::new("/tmp/three"));

        assert!(settings.forget(1));
        assert_eq!(
            settings.recent_workspaces(),
            [PathBuf::from("/tmp/three"), PathBuf::from("/tmp/one")]
        );
        assert!(!settings.forget(5));
        assert_eq!(settings.recent_workspaces().len(), 2);
    }

    #[test]
    fn empty_paths_are_ignored() {
        let mut settings = AppSettings::load_from(temp_settings());
        assert!(!settings.remember(Path::new("   ")));
        assert!(settings.recent_workspaces().is_empty());
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = temp_settings();
        let mut settings = AppSettings::load_from(&path);
        settings.remember(Path::new("/tmp/one"));
        settings.remember(Path::new("/tmp/two"));
        settings.save().unwrap();

        let reloaded = AppSettings::load_from(&path);
        assert_eq!(reloaded.recent_workspaces(), settings.recent_workspaces());
    }

    #[test]
    fn broken_settings_file_starts_empty() {
        let path = temp_settings();
        FileIo::write(&path, "{ not json").unwrap();
        assert!(
            AppSettings::load_from(&path)
                .recent_workspaces()
                .is_empty()
        );
    }
}
