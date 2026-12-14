//! Where an app keeps its files: per-user, keyed by the app id.
//!
//! - config: `%APPDATA%\<id>` (settings.json; roams with the profile)
//! - data: `%LOCALAPPDATA%\<id>` (databases, caches, logs; stays on the machine)

use std::path::PathBuf;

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

    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }
}
