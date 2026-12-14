//! # veelume-kit
//!
//! VeeLume's GPUI kit, the GPUI counterpart of `@veelume/ui`. Apps reach GPUI only
//! through this crate:
//!
//! ```ignore
//! use veelume_kit::gpui::{self, prelude::*};
//! ```
//!
//! `gpui` is the whole matched set (gpui 0.3, its platform backend, gpui-component
//! under `gpui::component`, the Lucide icons under `gpui::assets`), re-exported from
//! gpui-kit so one pin here moves every app at once. GPUI's derive and action macros
//! expand to `gpui::…` paths, which is why the re-export is named `gpui` and must be
//! imported under that name.
//!
//! What the kit adds, mirroring the Svelte kit's layers:
//! - [`theme`]: palette, density, appearance; installs both its own [`theme::Tokens`]
//!   and the matching gpui-component theme.
//! - [`parts`]: controls and composites with the Svelte kit's geometry (button,
//!   segmented, switch, field, nav rail, bar, settings list/page/row, cards, states).
//! - [`dev`]: the test window and window snapshots for automated visual checks.
//!
//! Nothing in this crate knows about a particular app, and nothing here may name
//! another crate of the workspace it is incubated in: it splits out unchanged.

pub extern crate gpui_kit as gpui;

pub mod color;
pub mod dev;
pub mod parts;
pub mod native;
pub mod theme;

pub use theme::{Appearance, ColorScheme, Density, Tokens, tokens};

/// The GPUI application with the kit's assets registered: the complete Lucide set.
/// (`gpui::assets::Assets` holds only the icons gpui-component draws itself; any other
/// `IconName` renders blank with it.)
pub fn application() -> gpui::Application {
    gpui::application().with_assets(gpui::assets::AllAssets)
}

/// Initialise the kit: gpui-component and the default [`Appearance`]. Call once at
/// startup, before opening a window; call [`theme::apply`] to change the appearance.
pub fn init(cx: &mut gpui::App) {
    gpui::init(cx);
    theme::apply(Appearance::default(), None, cx);
}

#[cfg(test)]
mod tests {
    use crate::gpui::{self, TestAppContext};

    #[gpui::test]
    fn init_installs_tokens(cx: &mut TestAppContext) {
        cx.update(|cx| {
            super::init(cx);
            let tokens = super::tokens(cx);
            assert_eq!(tokens.metrics.target, gpui::px(48.));
        });
    }
}
