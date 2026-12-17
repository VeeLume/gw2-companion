//! The shell's own settings pages: Appearance and Desktop.

use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, AnyView, App, Context, Window, div, px};
use veelume_kit::parts::{
    Button, ButtonVariant, Segmented, SegmentedOption, SettingsCategory, Switch, Tone,
    settings_page, settings_row, settings_section, status_text,
};
use veelume_kit::{ColorScheme, Density};

use crate::settings::TrayMemory;
use crate::updater::{self, UpdateState};
use crate::{settings_snapshot, spec, update_settings};

pub fn categories() -> Vec<SettingsCategory> {
    vec![
        SettingsCategory::new("appearance", "Appearance", IconName::Palette)
            .description("Theme and density"),
        SettingsCategory::new("desktop", "Desktop", IconName::Monitor)
            .description("Tray, startup, logs and updates"),
    ]
}

pub fn build(id: &str, _window: &mut Window, cx: &mut veelume_kit::gpui::App) -> Option<AnyView> {
    match id {
        "appearance" => Some(cx.new(|_| AppearancePage).into()),
        "desktop" => Some(cx.new(|_| DesktopPage).into()),
        _ => None,
    }
}

struct AppearancePage;

impl Render for AppearancePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let appearance = settings_snapshot(cx).appearance;
        let schemes = Segmented::new(
            "scheme",
            vec![
                SegmentedOption::new(ColorScheme::Light, "Light"),
                SegmentedOption::new(ColorScheme::Dark, "Dark"),
                SegmentedOption::new(ColorScheme::System, "System"),
            ],
            appearance.scheme,
        )
        .on_change(|scheme: &ColorScheme, window, cx| {
            let scheme = *scheme;
            update_settings(Some(window), cx, |s| s.appearance.scheme = scheme);
        });
        let densities = Segmented::new(
            "density",
            vec![
                SegmentedOption::new(Density::Compact, "Compact"),
                SegmentedOption::new(Density::Comfortable, "Comfortable"),
            ],
            appearance.density,
        )
        .on_change(|density: &Density, window, cx| {
            let density = *density;
            update_settings(Some(window), cx, |s| s.appearance.density = density);
        });
        let section = settings_section(None, None, true, cx)
            .child(settings_row(
                "Theme",
                Some("'System' follows the device's setting.".into()),
                schemes,
                cx,
            ))
            .child(settings_row(
                "Density",
                Some(
                    "'Compact' shows more at once; 'Comfortable' gives text and controls more room."
                        .into(),
                ),
                densities,
                cx,
            ));
        settings_page("Appearance", None, section, cx)
    }
}

struct DesktopPage;

impl Render for DesktopPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let desktop = settings_snapshot(cx).desktop;
        let window = settings_section(Some("Window".into()), None, true, cx)
            .child(settings_row(
                "Close to tray",
                Some("Closing the window keeps the app in the tray instead of quitting.".into()),
                Switch::new("close-to-tray", desktop.close_to_tray).on_change(|on: &bool, window, cx| {
                    let on = *on;
                    update_settings(Some(window), cx, |s| s.desktop.close_to_tray = on);
                }),
                cx,
            ))
            .child(settings_row(
                "In the tray",
                Some(
                    "The window and graphics memory are always released. 'Keep state' also keeps \
                     what the app has loaded, so it reopens as you left it; 'Release all' frees that \
                     too and reloads on open."
                        .into(),
                ),
                Segmented::new(
                    "tray-memory",
                    vec![
                        SegmentedOption::new(TrayMemory::KeepState, "Keep state"),
                        SegmentedOption::new(TrayMemory::ReleaseAll, "Release all"),
                    ],
                    desktop.tray_memory,
                )
                .on_change(|memory: &TrayMemory, window, cx| {
                    let memory = *memory;
                    update_settings(Some(window), cx, |s| s.desktop.tray_memory = memory);
                }),
                cx,
            ));
        let startup = settings_section(Some("Startup".into()), None, false, cx)
            .child(settings_row(
                "Run at login",
                Some("Start automatically, in the tray, when you sign in.".into()),
                Switch::new("run-at-login", desktop.run_at_login).on_change(
                    |on: &bool, window, cx| {
                        let on = *on;
                        update_settings(Some(window), cx, |s| s.desktop.run_at_login = on);
                    },
                ),
                cx,
            ))
            .child(settings_row(
                "Start in the tray",
                Some("Launch without opening the window.".into()),
                Switch::new("start-minimized", desktop.start_minimized).on_change(
                    |on: &bool, window, cx| {
                        let on = *on;
                        update_settings(Some(window), cx, |s| s.desktop.start_minimized = on);
                    },
                ),
                cx,
            ));
        settings_page(
            "Desktop",
            None,
            div()
                .flex()
                .flex_col()
                .child(window)
                .child(startup)
                .child(logs(cx))
                .child(updates(cx)),
            cx,
        )
    }
}

/// Where the log files are, and how much goes into them.
fn logs(cx: &App) -> AnyElement {
    let desktop = settings_snapshot(cx).desktop;
    settings_section(Some("Logs".into()), None, false, cx)
        .child(settings_row(
            "Log files",
            Some("A file a day, kept for a week. Send them with a bug report.".into()),
            Button::new("open-logs", "Open log folder")
                .variant(ButtonVariant::Outline)
                .on_click(|_, _, cx| crate::open_logs(cx)),
            cx,
        ))
        .child(settings_row(
            "Detailed logging",
            Some("Write more to the log while you look into a problem.".into()),
            Switch::new("detailed-logging", desktop.detailed_logging).on_change(
                |on: &bool, window, cx| {
                    let on = *on;
                    update_settings(Some(window), cx, |s| s.desktop.detailed_logging = on);
                },
            ),
            cx,
        ))
        .into_any_element()
}

/// Version, update status and the update controls.
fn updates(cx: &App) -> AnyElement {
    let spec = spec(cx);
    let enabled = updater::enabled(cx);
    let state = updater::state(cx);
    let desktop = settings_snapshot(cx).desktop;
    let status = match &state {
        _ if !enabled => Some((
            Tone::Muted,
            "This build does not update itself.".to_string(),
        )),
        UpdateState::Idle => None,
        // The buttons show these two.
        UpdateState::Checking | UpdateState::Downloading => None,
        UpdateState::UpToDate => Some((Tone::Good, "You have the latest version.".into())),
        UpdateState::Available(update) => Some((
            Tone::Warn,
            format!("Version {} is available.", update.version),
        )),
        UpdateState::Failed(error) => Some((Tone::Bad, format!("The update failed: {error}"))),
    };
    let installing = matches!(state, UpdateState::Downloading);
    let action = if installing || matches!(state, UpdateState::Available(_)) {
        Button::new("install-update", "Install and restart")
            .loading(installing)
            .on_click(|_, _, cx| updater::install(cx))
    } else {
        Button::new("check-updates", "Check now")
            .variant(ButtonVariant::Outline)
            .loading(matches!(state, UpdateState::Checking))
            .disabled(!enabled)
            .on_click(|_, _, cx| updater::check(cx))
    };
    let mut section =
        settings_section(Some("Updates".into()), None, false, cx).child(settings_row(
            "Version",
            Some(format!("{} {}", spec.name, spec.version).into()),
            action,
            cx,
        ));
    if let Some((tone, message)) = status {
        section = section.child(div().pt(px(4.)).child(status_text(tone, message, cx)));
    }
    section
        .child(settings_row(
            "Check automatically",
            Some("After start and every few hours; nothing installs without you.".into()),
            Switch::new("check-updates-auto", desktop.check_for_updates)
                .disabled(!enabled)
                .on_change(|on: &bool, window, cx| {
                    let on = *on;
                    update_settings(Some(window), cx, |s| s.desktop.check_for_updates = on);
                }),
            cx,
        ))
        .into_any_element()
}
