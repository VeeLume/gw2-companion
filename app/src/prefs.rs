//! The app's own preferences (the shell keeps its own): one JSON file in the config
//! folder, through `veelume_shell::store`. Test and control runs read it but never
//! write it.

use serde::{Deserialize, Serialize};
use veelume_kit::gpui::App;
use veelume_kit::parts::Arrangement;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The dashboard's widgets as the user arranged them; `None` for the default.
    pub dashboard: Option<Arrangement>,
}

/// The preferences as saved.
pub fn read(cx: &App) -> Prefs {
    veelume_shell::store::read(&veelume_shell::paths(cx).app_settings_file())
}

/// Change the preferences and save them (not in test and control runs).
pub fn update(cx: &App, f: impl FnOnce(&mut Prefs)) {
    if !veelume_shell::persists(cx) {
        return;
    }
    let path = veelume_shell::paths(cx).app_settings_file();
    let mut prefs: Prefs = veelume_shell::store::read(&path);
    f(&mut prefs);
    if let Err(error) = veelume_shell::store::write(&path, &prefs) {
        tracing::error!(%error, "could not save the app's preferences");
    }
}
