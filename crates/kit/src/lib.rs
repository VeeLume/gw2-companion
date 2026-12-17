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
//! - [`metrics`]: the density sets, the spacing scale, corner radii; [`fonts`]: the
//!   faces; [`motion`]: durations, easing and the system's animation setting.
//! - [`icons`]: icons named by meaning, drawn with Phosphor (also in gpui-component's
//!   own parts).
//! - [`parts`]: controls and composites with the Svelte kit's geometry (button,
//!   segmented, switch, field, nav rail, bar, settings list/page/row, cards, states).
//! - [`overlay`]: menus, context menus, dialogs, toasts, popovers and sheets under one
//!   set of rules, and destructive actions guarded by Undo or a dialog.
//! - [`notify`]: work running now and a log of what happened, behind a bell in the
//!   title bar; their toasts on the overlays' toast surface.
//! - [`keyboard`]: focus rings, regions (F6), list keys, the shortcut registry, the
//!   command palette (Ctrl+K) and the Keyboard shortcuts page.
//! - [`l10n`]: text in the user's language: the kit's Fluent catalogue and the app's,
//!   checked while compiling ([`t!`]), resolved at render time, one locale for both.
//! - [`format`]: values as text by kind and locale (counts, money, dates, ages,
//!   missing values as reasons), with a tone; never a format string in a view.
//! - [`dev`]: the test window and window snapshots for automated visual checks.
//!
//! Nothing in this crate knows about a particular app, and nothing here may name
//! another crate of the workspace it is incubated in: it splits out unchanged.

pub extern crate gpui_kit as gpui;

pub mod breakpoint;
pub mod color;
pub mod dev;
pub mod fonts;
pub mod format;
pub mod icons;
pub mod keyboard;
pub mod l10n;
pub mod metrics;
pub mod motion;
pub mod native;
pub mod notify;
pub mod overlay;
pub mod palette;
pub mod parts;
pub mod theme;
pub mod tone;

pub use breakpoint::Breakpoint;
pub use metrics::{radius, space};
pub use theme::{Appearance, ColorScheme, Density, Tokens, tokens};
pub use tone::Tone;

/// The GPUI application with the kit's assets registered ([`icons::Assets`]): the
/// Phosphor glyphs, served also for the Lucide icons gpui-component draws, and the
/// complete Lucide set for any other `IconName`.
pub fn application() -> gpui::Application {
    gpui::application().with_assets(icons::Assets)
}

/// Initialise the kit: gpui-component, the default [`Appearance`] and the system's
/// motion setting. Call once at startup, before opening a window; call
/// [`theme::apply`] to change the appearance.
pub fn init(cx: &mut gpui::App) {
    gpui::init(cx);
    theme::apply(Appearance::default(), None, cx);
    motion::refresh(cx);
    overlay::init(cx);
    keyboard::init(cx);
    parts::search::init(cx);
    notify::init(cx);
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
            assert_eq!(cx.theme().font_size, px(13.), "compact by default");
            let comfortable = Appearance {
                density: Density::Comfortable,
                ..Appearance::default()
            };
            crate::theme::apply(comfortable, None, cx);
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
            assert_eq!(tokens.metrics.control, gpui::px(30.));
            assert_eq!(tokens.radius_md, tokens.radius_surface);
        });
    }

    #[gpui::test]
    fn the_display_face_holds_across_appearances(cx: &mut TestAppContext) {
        cx.update(|cx| {
            super::init(cx);
            crate::fonts::set_display_face("Lekton", Vec::new(), cx).unwrap();
            crate::theme::apply(crate::Appearance::default(), None, cx);
            assert_eq!(super::tokens(cx).font.title_face(), "Lekton");
        });
    }
}
