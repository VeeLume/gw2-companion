//! GW2 Companion, the GPUI app: views only. The frame, tray, settings storage and
//! window handling are veelume-shell's; the look is veelume-kit's; what the app knows
//! is gw2-core's.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod prefs;
mod views;

use gw2_core::Companion;
use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::{App, AppContext as _, Global, SharedString};
use veelume_kit::parts::{AnyIcon, Icon, NavItem, SettingsCategory};
use veelume_shell::{AppParts, AppSpec, Destination, SettingsPage, UpdateSource, WindowSize};

use views::ids;

const SPEC: AppSpec = AppSpec {
    id: "icu.veelume.gw2companion",
    name: "GW2 Companion",
    icon_png: include_bytes!("../assets/tray.png"),
    palettes: veelume_kit::theme::warm,
    version: env!("CARGO_PKG_VERSION"),
    updates: Some(UPDATER),
    window: WindowSize::DEFAULT,
};

/// Releases on GitHub carry `latest.json` (written by the release workflow). The public
/// key is `updater.pub`, the public half of the signing key; its private half lives in
/// the password manager and the repository's Actions secrets, never in the repo.
const UPDATER: UpdateSource = UpdateSource {
    endpoint: "https://github.com/VeeLume/gw2-companion/releases/latest/download/latest.json",
    pubkey: include_str!("../updater.pub"),
};

/// The domain service, one per process, and why it runs without its database, if so.
struct Core {
    companion: Companion,
    problem: Option<SharedString>,
}

impl Global for Core {}

/// The app's [`Companion`].
pub fn core(cx: &App) -> Companion {
    cx.global::<Core>().companion.clone()
}

/// Why nothing is being saved this run (the database could not be opened), if so.
pub fn storage_problem(cx: &App) -> Option<SharedString> {
    cx.global::<Core>().problem.clone()
}

/// The game's own things (a legendary's sword, an achievement's trophy) are not in
/// the kit's icons by meaning; they come as Lucide names, drawn with Phosphor.
fn coming_soon(
    id: &'static str,
    label: &'static str,
    icon: impl Into<AnyIcon>,
    body: &'static str,
) -> Destination {
    Destination::new(NavItem::new(id, label, icon), move |_, cx: &mut App| {
        cx.new(|_| views::ComingSoon { body }).into()
    })
}

/// The app's destinations and settings pages.
fn parts() -> AppParts {
    AppParts {
        destinations: vec![
            Destination::new(
                NavItem::new(ids::DASHBOARD, "Dashboard", Icon::Dashboard),
                |_, cx: &mut App| {
                    let stored = prefs::read(cx).dashboard;
                    cx.new(|cx| views::DashboardView::new(stored, cx)).into()
                },
            ),
            coming_soon(
                "legendaries",
                "Legendaries",
                IconName::Sword,
                "Track legendary crafting progress.",
            ),
            coming_soon(
                "achievements",
                "Achievements",
                IconName::Trophy,
                "Browse achievements and their chains.",
            ),
            coming_soon(
                "trading-post",
                "Trading Post",
                Icon::Money,
                "Prices and flips.",
            ),
            coming_soon(
                "checklist",
                "Checklist",
                IconName::ListChecks,
                "Dailies, weeklies and the Wizard's Vault.",
            ),
        ],
        settings: vec![SettingsPage::new(
            SettingsCategory::new(ids::API_KEY, "API key", Icon::Key)
                .description("The Guild Wars 2 account this app reads"),
            |window, cx: &mut App| cx.new(|cx| views::ApiKeyPage::new(window, cx)).into(),
        )],
    }
}

fn main() {
    veelume_shell::run(SPEC, |paths, cx| {
        // The app's words are English only, so the kit's words and the formats are
        // too, until the app has a catalogue of its own: one language on screen.
        veelume_kit::l10n::set_locale(veelume_kit::l10n::Locale::EN, cx);
        // Machine-local, not roaming; moved from the config folder (where the Tauri app
        // kept it) on first start, so the saved key carries over.
        let core = match Companion::open(&paths.data_file("gw2-companion.db")) {
            Ok(companion) => Core {
                companion,
                problem: None,
            },
            Err(error) => {
                tracing::error!(%error, "database unavailable; running without saved data");
                match Companion::in_memory() {
                    Ok(companion) => Core {
                        companion,
                        problem: Some(error.to_string().into()),
                    },
                    // Not even SQLite in memory or a thread: nothing can work.
                    Err(fatal) => panic!("gw2-core cannot start: {fatal}"),
                }
            }
        };
        cx.set_global(core);
        parts()
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_parts_are_valid() {
        assert_eq!(super::parts().validate(), Ok(()));
    }
}
