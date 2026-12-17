//! The shell's own preferences: one JSON snapshot, saved whole through [`crate::store`]
//! (which says how to keep old files loading). An app's own preferences go in a file of
//! their own: [`crate::Paths::app_settings_file`].

use serde::{Deserialize, Serialize};
use veelume_kit::{ColorScheme, Density};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellSettings {
    pub appearance: AppearanceSettings,
    pub desktop: DesktopSettings,
    pub window: Option<WindowState>,
    /// The user collapsed the sidebar to its icons (on wide windows; narrower ones
    /// always show icons only).
    pub sidebar_collapsed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub scheme: ColorScheme,
    pub density: Density,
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
    /// Log at `debug` instead of `info`, while the user looks into a problem.
    pub detailed_logging: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            tray_memory: TrayMemory::KeepState,
            start_minimized: false,
            run_at_login: false,
            check_for_updates: true,
            detailed_logging: false,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_still_load() {
        let settings: ShellSettings =
            serde_json::from_str(r#"{"desktop":{"close_to_tray":false}}"#).unwrap();
        assert!(!settings.desktop.close_to_tray);
        assert_eq!(settings.desktop.tray_memory, TrayMemory::KeepState);
        assert_eq!(settings.appearance.scheme, ColorScheme::System);
        // The names files have always used.
        let settings: ShellSettings =
            serde_json::from_str(r#"{"appearance":{"scheme":"dark","density":"compact"}}"#)
                .unwrap();
        assert_eq!(settings.appearance.scheme, ColorScheme::Dark);
        assert_eq!(settings.appearance.density, Density::Compact);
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
        crate::store::write(&path, &settings).unwrap();
        assert_eq!(crate::store::read::<ShellSettings>(&path), settings);
        std::fs::remove_dir_all(dir).ok();
    }
}
