//! JSON files saved whole: the shell's settings, and an app's own preferences
//! (`read`/`write` with [`crate::Paths::app_settings_file`]).
//!
//! Give the stored type `#[serde(default)]` so old files keep loading after fields are
//! added: never rename or repurpose a field, add a new one.

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Read `path`; a missing file gives the defaults, an unreadable one too (logged).
pub fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!(%error, path = %path.display(), "unreadable, using defaults");
            T::default()
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => T::default(),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "unreadable, using defaults");
            T::default()
        }
    }
}

/// Write `value` to `path` atomically (a temp file, then a rename).
pub fn write<T: Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
