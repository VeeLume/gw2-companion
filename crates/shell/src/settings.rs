//! The shell's own preferences: one JSON snapshot, saved whole.
//!
//! `#[serde(default)]` keeps old files loading after fields are added: never rename
//! or repurpose a field, add a new one. App preferences live with the app.

use std::path::Path;

use serde::{Deserialize, Serialize};
use veelume_kit::{ColorScheme, Density};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellSettings {
    pub appearance: AppearanceSettings,
    pub desktop: DesktopSettings,
    pub window: Option<WindowState>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemeSetting {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DensitySetting {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub scheme: SchemeSetting,
    pub density: DensitySetting,
}

impl AppearanceSettings {
    pub fn scheme(self) -> ColorScheme {
        match self.scheme {
            SchemeSetting::Light => ColorScheme::Light,
            SchemeSetting::Dark => ColorScheme::Dark,
            SchemeSetting::System => ColorScheme::System,
        }
    }
    pub fn density(self) -> Density {
        match self.density {
            DensitySetting::Comfortable => Density::Comfortable,
            DensitySetting::Compact => Density::Compact,
        }
    }
}

/// What closing to the tray keeps. Either way the window and the GPU are released.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TrayMemory {
    /// Views and their data stay in memory: reopening shows the app as it was.
    #[default]
    KeepState,
    /// Views and their data are dropped too: least memory, reopening starts fresh.
    ReleaseAll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSettings {
    /// Closing the window keeps the app in the tray instead of quitting.
    pub close_to_tray: bool,
    pub tray_memory: TrayMemory,
    /// Start in the tray without a window (also forced by `--minimized`).
    pub start_minimized: bool,
    /// Start when the user signs in (the login entry passes `--minimized`).
    pub run_at_login: bool,
    /// Look for updates after start and every few hours.
    pub check_for_updates: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            tray_memory: TrayMemory::KeepState,
            start_minimized: false,
            run_at_login: false,
            check_for_updates: true,
        }
    }
}

/// The main window as the user left it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    /// Logical bounds as GPUI reports them: x, y, width, height.
    pub bounds: [f32; 4],
    pub maximized: bool,
    /// The outer rectangle in physical pixels, to undo GPUI's mixed-DPI shrink.
    #[serde(default)]
    pub physical: Option<[i32; 4]>,
}

/// Read settings; a missing or unreadable file gives the defaults (and is logged).
pub fn load(path: &Path) -> ShellSettings {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!(%error, path = %path.display(), "settings unreadable, using defaults");
            ShellSettings::default()
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ShellSettings::default(),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "settings unreadable, using defaults");
            ShellSettings::default()
        }
    }
}

/// Write settings atomically (temp file, then rename).
pub fn save(path: &Path, settings: &ShellSettings) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_still_load() {
        let settings: ShellSettings =
            serde_json::from_str(r#"{"desktop":{"close_to_tray":false}}"#).unwrap();
        assert!(!settings.desktop.close_to_tray);
        assert_eq!(settings.desktop.tray_memory, TrayMemory::KeepState);
        assert_eq!(settings.appearance.scheme, SchemeSetting::System);
    }

    #[test]
    fn round_trips() {
        let dir = std::env::temp_dir().join(format!("veelume-shell-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut settings = ShellSettings::default();
        settings.desktop.tray_memory = TrayMemory::ReleaseAll;
        settings.window = Some(WindowState {
            bounds: [1., 2., 3., 4.],
            maximized: true,
            physical: None,
        });
        save(&path, &settings).unwrap();
        assert_eq!(load(&path), settings);
        std::fs::remove_dir_all(dir).ok();
    }
}
