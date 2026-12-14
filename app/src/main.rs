//! GW2 Companion, the GPUI app: views only. The frame, tray, settings storage and
//! window handling are veelume-shell's; the look is veelume-kit's; what the app knows
//! is gw2-core's.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod views;

use gw2_core::Companion;
use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::{App, AppContext as _, Global};
use veelume_kit::parts::{NavItem, SettingsCategory};
use veelume_shell::{AppParts, AppSpec, Destination, SettingsPage, UpdateSource};

const SPEC: AppSpec = AppSpec {
    id: "icu.veelume.gw2companion",
    name: "GW2 Companion",
    icon_png: include_bytes!("../assets/tray.png"),
    palettes: veelume_kit::theme::warm,
    version: env!("CARGO_PKG_VERSION"),
    updates: Some(UPDATER),
};

/// Releases on GitHub carry `latest.json` (written by the release workflow). The public
/// key is `updater.pub`, the public half of the signing key; its private half lives in
/// the password manager and the repository's Actions secrets, never in the repo.
const UPDATER: UpdateSource = UpdateSource {
    endpoint: "https://github.com/VeeLume/gw2-companion/releases/latest/download/latest.json",
    pubkey: include_str!("../updater.pub"),
};

/// The domain service, one per process.
struct Core(Companion);

impl Global for Core {}

/// The app's [`Companion`].
pub fn core(cx: &App) -> Companion {
    cx.global::<Core>().0.clone()
}

fn placeholder(
    id: &'static str,
    label: &'static str,
    icon: IconName,
    body: &'static str,
) -> Destination {
    Destination::new(NavItem::new(id, label, icon), move |_, cx: &mut App| {
        cx.new(|_| views::Placeholder { title: label, body }).into()
    })
}

fn main() {
    veelume_shell::run(SPEC, |paths, cx| {
        // The database stays where the Tauri app kept it, so the saved key carries over.
        let companion =
            Companion::open(&paths.config.join("gw2-companion.db")).unwrap_or_else(|error| {
                tracing::error!(%error, "database unavailable; running without saved data");
                Companion::in_memory().expect("an in-memory database")
            });
        cx.set_global(Core(companion));
        AppParts {
            destinations: vec![
                Destination::new(
                    NavItem::new("dashboard", "Dashboard", IconName::House),
                    |_, cx: &mut App| cx.new(views::DashboardView::new).into(),
                ),
                placeholder(
                    "legendaries",
                    "Legendaries",
                    IconName::Sword,
                    "Track legendary crafting progress.",
                ),
                placeholder(
                    "achievements",
                    "Achievements",
                    IconName::Trophy,
                    "Browse achievements and their chains.",
                ),
                placeholder(
                    "trading-post",
                    "Trading Post",
                    IconName::Coins,
                    "Prices and flips.",
                ),
                placeholder(
                    "checklist",
                    "Checklist",
                    IconName::ListChecks,
                    "Dailies, weeklies and the Wizard's Vault.",
                ),
            ],
            settings: vec![SettingsPage::new(
                SettingsCategory::new("api-key", "API key", IconName::KeyRound)
                    .description("The Guild Wars 2 account this app reads"),
                |window, cx: &mut App| cx.new(|cx| views::ApiKeyPage::new(window, cx)).into(),
            )],
        }
    });
}
