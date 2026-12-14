//! Where an app keeps its files: per-user, keyed by the app id.
//!
//! - config: `%APPDATA%\<id>` (small settings files; roams with the profile)
//! - data: `%LOCALAPPDATA%\<id>` (databases, caches, logs; stays on the machine)

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    pub fn for_app(id: &str) -> Self {
        let config = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(id);
        let data = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(id);
        Self { config, data }
    }

    pub fn logs(&self) -> PathBuf {
        self.data.join("logs")
    }

    /// The shell's own settings.
    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    /// The app's own preferences, read and written with [`crate::store`].
    pub fn app_settings_file(&self) -> PathBuf {
        self.config.join("app.json")
    }

    /// `name` in the data folder. A file of that name left in the config folder (where
    /// an older version kept it) is moved over first, with SQLite's `-wal` and `-shm`
    /// files beside it, unless the data folder already has one.
    pub fn data_file(&self, name: &str) -> PathBuf {
        let wanted = self.data.join(name);
        let old = self.config.join(name);
        if old.exists() && !wanted.exists() {
            match move_with_companions(&old, &wanted) {
                Ok(()) => tracing::info!(from = %old.display(), to = %wanted.display(), "moved"),
                Err(error) => {
                    tracing::error!(%error, from = %old.display(), "could not move; using it where it is");
                    return old;
                }
            }
        }
        wanted
    }
}

fn move_with_companions(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    for suffix in ["-wal", "-shm"] {
        let companion = with_suffix(from, suffix);
        if companion.exists() {
            std::fs::rename(&companion, with_suffix(to, suffix))?;
        }
    }
    std::fs::rename(from, to)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_paths(name: &str) -> Paths {
        let root =
            std::env::temp_dir().join(format!("veelume-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Paths {
            config: root.join("config"),
            data: root.join("data"),
        }
    }

    #[test]
    fn a_file_left_in_config_moves_to_data_with_its_companions() {
        let paths = temp_paths("move");
        std::fs::create_dir_all(&paths.config).unwrap();
        std::fs::write(paths.config.join("app.db"), "db").unwrap();
        std::fs::write(paths.config.join("app.db-wal"), "wal").unwrap();

        let file = paths.data_file("app.db");
        assert_eq!(file, paths.data.join("app.db"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "db");
        assert_eq!(
            std::fs::read_to_string(paths.data.join("app.db-wal")).unwrap(),
            "wal"
        );
        assert!(!paths.config.join("app.db").exists());
        std::fs::remove_dir_all(paths.config.parent().unwrap()).ok();
    }

    #[test]
    fn an_existing_data_file_wins_and_nothing_moves() {
        let paths = temp_paths("keep");
        for dir in [&paths.config, &paths.data] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(paths.config.join("app.db"), "old").unwrap();
        std::fs::write(paths.data.join("app.db"), "new").unwrap();

        let file = paths.data_file("app.db");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert!(
            paths.config.join("app.db").exists(),
            "the old file is left alone"
        );
        std::fs::remove_dir_all(paths.config.parent().unwrap()).ok();
    }
}
