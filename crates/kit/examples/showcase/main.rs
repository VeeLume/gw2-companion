//! Workbench: a small furniture workshop's app, built from the kit's parts the way an
//! app uses them (not a catalogue: for every part in its states, see the gallery).
//! Its data comes from a fake backend that waits and fails on request.
//!
//! ```text
//! cargo run -p veelume-kit --example showcase
//! cargo run -p veelume-kit --example showcase --features snapshot -- \
//!     --snapshot orders.png --page orders/open --scheme dark --density compact
//! ```
//!
//! Flags, besides the kit's (`--test-window`, `--snapshot <png>`, `--snapshot-delay
//! <ms>`, `--scheme`, `--density`, `--locale <tag>`, `--width <px>`, `--height <px>`):
//! - `--page <path>`: where to start. `overview`, `orders[/open|ready|delivered|all]
//!   [/<number>]`, `materials[/stock|tiles]`, `customers[/<id>[/overview|orders|notes]]`,
//!   `suppliers[/<id>]`, `settings[/profile|pricing|shortcuts|appearance|simulate]`.
//! - `--open <overlay>`: once the data is in, open an overlay as a user would:
//!   `delete-toast` deletes the open order (or the list's first) and shows its Undo
//!   toast; `delete-old` asks to delete the delivered orders older than a year;
//!   `new-order` opens the new order form; `go-offline` drops the connection once
//!   the data is in; `palette` the command palette (with
//!   `--query <text>` typed in it); `filters` the Filters panel of the orders' search;
//!   `profile-changed` edits the workshop profile; `price-overridden` sets a price
//!   over its calculation; `order-menu` opens the open order's More actions;
//!   `center` opens the notification center; `sync` runs an accounting sync and
//!   opens the center while it runs; `sync-failed` runs one that fails, then opens
//!   the center; `rename` starts renaming the open supplier; `refresh-failed`
//!   refreshes the orders with their area failing, so the page keeps its data and
//!   says the refresh failed; `click:<x>,<y>` clicks there (logical pixels), as a
//!   user opens a menu or popover.
//! - `--simulate <switches>`: start with backend switches on, comma-separated:
//!   `instant`, `normal`, `slow`, `offline`, `fail-next`, `fail:<area>`, `deny:<area>`
//!   (areas: overview, orders, materials, customers, suppliers, workshop).
//!
//! Its words are in its own Fluent catalogue (`locales/`, English and German) beside
//! the kit's; the sample data (names, products) stays as it is.
//!
//! Layout: `model` (the domain and its seed), `backend` (the fake server and its
//! switches), `route`, `app` (the root and navigation), `keys` (shortcuts and the
//! command palette), `jobs` (work the app does on its own, behind the bell),
//! `pages/` (one file per page).

veelume_kit::catalogue! {
    /// Workbench's own words, in English and German, beside the kit's.
    pub Text {
        "en" => include_str!("locales/en.ftl"),
        "de" => include_str!("locales/de.ftl"),
    }
}

/// A message of Workbench's catalogue: `tr!(cx, "id", name = value)`, checked while
/// compiling as [`veelume_kit::t!`] is.
macro_rules! tr {
    ($from:expr, $id:literal $(, $arg:ident = $value:expr)* $(,)?) => {
        veelume_kit::t!($from, $crate::Text, $id $(, $arg = $value)*)
    };
}

mod app;
// Its switches are set from the Simulate page, which only debug builds have.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
mod backend;
mod jobs;
mod keys;
mod model;
mod pages;
mod route;
#[cfg(test)]
mod tests;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{self, App, AsyncApp, WindowOptions, px};
use veelume_kit::parts::{Backdrop, window_options};
use veelume_kit::{Appearance, ColorScheme, dev::DevFlags};

use crate::app::Language;
use crate::backend::{Backend, Simulate};
use crate::route::Route;

fn main() {
    let flags = DevFlags::from_args(std::env::args().skip(1));
    let route = match flags.value_of("--page") {
        Some(path) => Route::parse(path).unwrap_or_else(|| {
            eprintln!("unknown page {path}; starting on the overview");
            Route::Overview
        }),
        None => Route::Overview,
    };
    let mut simulate = Simulate::default();
    if let Some(switches) = flags.value_of("--simulate")
        && let Err(error) = simulate.apply(switches)
    {
        eprintln!("--simulate: {error}");
    }
    veelume_kit::application().run(move |cx: &mut App| {
        veelume_kit::init(cx);
        veelume_kit::l10n::register::<Text>(cx);
        keys::init(cx);
        // The system's language until the user picks one in Appearance.
        app::set_language(flags.locale.map_or(Language::System, Language::Fixed), cx);
        app::init_appearance(
            Appearance {
                scheme: flags.scheme.unwrap_or(ColorScheme::System),
                density: flags.density.unwrap_or_default(),
                ..Appearance::default()
            },
            cx,
        );
        Backend::install(simulate, cx);
        // The app draws its own title bar; a test window keeps to the palette's ground
        // so snapshots do not depend on the desktop behind it.
        let backdrop = if flags.test_window {
            Backdrop::Ground
        } else {
            Backdrop::system()
        };
        let options = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
                None,
                gpui::size(px(1280.), px(820.)),
                cx,
            ))),
            ..window_options(backdrop)
        };
        let opened = veelume_kit::dev::open_window(&flags, options, cx, move |_, cx| {
            cx.new(|cx| app::Workbench::new(route, cx).backdrop(backdrop))
        });
        let overlay = flags.value_of("--open").map(str::to_owned);
        let query = flags.value_of("--query").map(str::to_owned);
        cx.spawn(async move |cx: &mut AsyncApp| {
            let handle = opened.await?;
            if let Some(overlay) = overlay {
                // After the window's first frames and the backend's first answers.
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(700))
                    .await;
                cx.update_window(handle, |_, window, cx| {
                    if let Some(root) = app::root(cx) {
                        root.update(cx, |root, cx| {
                            root.open_overlay(&overlay, query.as_deref(), window, cx)
                        });
                    }
                })?;
            }
            anyhow::Ok(())
        })
        .detach();
        if !flags.test_window {
            cx.activate(true);
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
}
