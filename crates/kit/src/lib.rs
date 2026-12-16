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
//! under `gpui::component`, the Lucide icon names under `gpui::assets`), re-exported from
//! gpui-kit so one pin here moves every app at once. GPUI's derive and action macros
//! expand to `gpui::…` paths, which is why the re-export is named `gpui` and must be
//! imported under that name.
//!
//! What the kit adds, mirroring the Svelte kit's layers:
//! - [`theme`]: palette, density, appearance; installs both its own [`theme::Tokens`]
//!   and the matching gpui-component theme.
//! - [`icons`]: icons named by meaning, drawn with Phosphor (also in gpui-component's
//!   own parts).
//! - [`parts`]: controls and composites with the Svelte kit's geometry (button,
//!   segmented, switch, field, nav rail, bar, settings list/page/row, cards, states).
//! - [`format`]: values as text by kind and locale (counts, money, dates, ages,
//!   missing values as reasons), with a tone; never a format string in a view.
//! - [`dev`]: the test window and window snapshots for automated visual checks.
//!
//! Nothing in this crate knows about a particular app, and nothing here may name
//! another crate of the workspace it is incubated in: it splits out unchanged.

pub extern crate gpui_kit as gpui;

pub mod color;
pub mod dev;
pub mod format;
pub mod icons;
pub mod native;
pub mod palette;
pub mod parts;
pub mod theme;

pub use theme::{Appearance, ColorScheme, Density, Tokens, tokens};

/// The GPUI application with the kit's assets registered ([`icons::Assets`]): the
/// Phosphor glyphs, served also for the Lucide icons gpui-component draws, and the
/// complete Lucide set for any other `IconName`.
pub fn application() -> gpui::Application {
    gpui::application().with_assets(icons::Assets)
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

    /// The rem is what the type scale is in: the window's, and gpui-component's theme
    /// font size, which its root plugin re-applies on every frame.
    #[gpui::test]
    fn density_sets_the_rem_size(cx: &mut TestAppContext) {
        use gpui_kit::component::ActiveTheme as _;
        use gpui_kit::{EmptyView, px};

        use crate::{Appearance, Density};

        cx.update(super::init);
        let window = cx.add_window(|_, _| EmptyView);
        cx.update(|cx| {
            let compact = Appearance {
                density: Density::Compact,
                ..Appearance::default()
            };
            crate::theme::apply(compact, None, cx);
            assert_eq!(cx.theme().font_size, px(14.));
            // gpui-component reloads the registered theme when the mode syncs.
            let mode = cx.theme().mode;
            gpui_kit::component::Theme::change(mode, None, cx);
            assert_eq!(cx.theme().font_size, px(14.));
        });
        window
            .update(cx, |_, window, _| assert_eq!(window.rem_size(), px(14.)))
            .unwrap();
    }

    #[gpui::test]
    fn init_installs_tokens(cx: &mut TestAppContext) {
        cx.update(|cx| {
            super::init(cx);
            let tokens = super::tokens(cx);
            assert_eq!(tokens.metrics.target, gpui::px(48.));
        });
    }
}
