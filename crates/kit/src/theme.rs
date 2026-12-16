//! Design tokens: the palette (shadcn token names, as in `@veelume/ui`'s `theme.css`),
//! density, and the appearance an app runs with.
//!
//! The kit installs the palette twice: as [`Tokens`] for its own parts, and as a
//! gpui-component theme so the components it reuses (text input, scrollbars, popovers)
//! draw from the same colours. Apps pick a palette and an [`Appearance`]; they never
//! set gpui-component colours themselves.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeRegistry, oklch};
use gpui_kit::{App, Global, Hsla, Pixels, Rgba, Window, WindowAppearance, px};

use crate::color::with_alpha;

/// One scheme's colours, named as the Svelte kit names its CSS custom properties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Hsla,
    pub foreground: Hsla,
    pub card: Hsla,
    pub card_foreground: Hsla,
    pub popover: Hsla,
    pub popover_foreground: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub secondary: Hsla,
    pub secondary_foreground: Hsla,
    pub muted: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    pub destructive: Hsla,
    pub destructive_foreground: Hsla,
    pub border: Hsla,
    pub input: Hsla,
    pub ring: Hsla,
    pub warning: Hsla,
    pub warning_foreground: Hsla,
    pub success: Hsla,
    pub success_foreground: Hsla,
}

/// A light and a dark palette that belong together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palettes {
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

fn ok(l: f32, c: f32, h: f32) -> Hsla {
    oklch(l, c, h)
}

/// `warm`: warm charcoal with an amber accent. Values from the Svelte kit's `warm`
/// seed, oklch as written there.
pub fn warm() -> Palettes {
    // The kit-level tones `styles.css` falls back to when an app defines none.
    let warning = ok(0.75, 0.14, 70.);
    let warning_foreground = ok(0.98, 0.02, 80.);
    let success = ok(0.62, 0.15, 150.);
    let success_foreground = ok(0.98, 0.02, 150.);
    let light = Palette {
        background: ok(0.985, 0.004, 85.),
        foreground: ok(0.22, 0.012, 60.),
        card: ok(1., 0., 0.),
        card_foreground: ok(0.22, 0.012, 60.),
        popover: ok(1., 0., 0.),
        popover_foreground: ok(0.22, 0.012, 60.),
        primary: ok(0.68, 0.155, 62.),
        primary_foreground: ok(0.19, 0.012, 60.),
        secondary: ok(0.955, 0.008, 80.),
        secondary_foreground: ok(0.28, 0.014, 60.),
        muted: ok(0.955, 0.008, 80.),
        muted_foreground: ok(0.53, 0.014, 65.),
        accent: ok(0.93, 0.024, 75.),
        accent_foreground: ok(0.28, 0.02, 60.),
        destructive: ok(0.577, 0.245, 27.325),
        destructive_foreground: ok(0.985, 0., 0.),
        border: ok(0.9, 0.01, 75.),
        input: ok(0.9, 0.01, 75.),
        ring: ok(0.68, 0.155, 62.),
        warning,
        warning_foreground,
        success,
        success_foreground,
    };
    let dark = Palette {
        background: ok(0.18, 0.008, 60.),
        foreground: ok(0.95, 0.008, 80.),
        card: ok(0.23, 0.01, 60.),
        card_foreground: ok(0.95, 0.008, 80.),
        popover: ok(0.23, 0.01, 60.),
        popover_foreground: ok(0.95, 0.008, 80.),
        primary: ok(0.76, 0.15, 65.),
        primary_foreground: ok(0.19, 0.012, 60.),
        secondary: ok(0.28, 0.012, 60.),
        secondary_foreground: ok(0.95, 0.008, 80.),
        muted: ok(0.28, 0.012, 60.),
        muted_foreground: ok(0.71, 0.014, 70.),
        accent: ok(0.32, 0.028, 65.),
        accent_foreground: ok(0.95, 0.008, 80.),
        destructive: ok(0.704, 0.191, 22.216),
        destructive_foreground: ok(0.985, 0., 0.),
        border: with_alpha(ok(1., 0., 0.), 0.12),
        input: with_alpha(ok(1., 0., 0.), 0.16),
        ring: ok(0.76, 0.15, 65.),
        warning,
        warning_foreground,
        success,
        success_foreground,
    };
    Palettes {
        name: "warm",
        light,
        dark,
    }
}

/// Light, dark, or whatever the system uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum ColorScheme {
    Light,
    Dark,
    #[default]
    System,
}

/// Comfortable (48 px targets, touch) or compact (36 px, mouse).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// The density scale: every interactive control's height follows `target`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Body text size.
    pub unit: Pixels,
    pub padding: Pixels,
    pub gap: Pixels,
    /// Height of a field-sized control (input, field button, nav row).
    pub target: Pixels,
}

impl Density {
    pub fn metrics(self) -> Metrics {
        match self {
            Self::Comfortable => Metrics {
                unit: px(16.),
                padding: px(16.),
                gap: px(12.),
                target: px(48.),
            },
            Self::Compact => Metrics {
                unit: px(14.),
                padding: px(12.),
                gap: px(8.),
                target: px(36.),
            },
        }
    }
}

/// What an app runs with: a palette pair, a scheme and a density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    pub palettes: Palettes,
    pub scheme: ColorScheme,
    pub density: Density,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            palettes: warm(),
            scheme: ColorScheme::System,
            density: Density::Comfortable,
        }
    }
}

/// The resolved tokens the kit's parts paint with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub color: Palette,
    pub dark: bool,
    pub density: Density,
    pub metrics: Metrics,
    /// `--radius` (0.5rem): large surfaces; controls use `radius_md`.
    pub radius_lg: Pixels,
    pub radius_md: Pixels,
    pub radius_sm: Pixels,
}

impl Global for Tokens {}

/// The current tokens. Panics if [`apply`] never ran, which `veelume_kit::init` does.
pub fn tokens(cx: &App) -> Tokens {
    *cx.global::<Tokens>()
}

fn system_is_dark(window: Option<&Window>, cx: &App) -> bool {
    let appearance = window.map_or_else(|| cx.window_appearance(), |w| w.appearance());
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

/// Install `appearance`: the kit's [`Tokens`], the matching gpui-component theme, and
/// every open window's rem size (the density's `unit`, which the type scale is in).
/// Call again whenever the appearance or the system scheme changes.
pub fn apply(appearance: Appearance, mut window: Option<&mut Window>, cx: &mut App) {
    let dark = match appearance.scheme {
        ColorScheme::Light => false,
        ColorScheme::Dark => true,
        ColorScheme::System => system_is_dark(window.as_deref(), cx),
    };
    let palette = if dark {
        appearance.palettes.dark
    } else {
        appearance.palettes.light
    };
    let metrics = appearance.density.metrics();
    // `window` is mid-update and so not reachable through its handle: set it directly.
    let current = window.as_deref().map(|w| w.window_handle());
    if let Some(window) = window.as_deref_mut() {
        window.set_rem_size(metrics.unit);
    }
    for handle in cx.windows() {
        if Some(handle) != current {
            handle
                .update(cx, |_, window, _| window.set_rem_size(metrics.unit))
                .ok();
        }
    }
    cx.set_global(Tokens {
        color: palette,
        dark,
        density: appearance.density,
        metrics,
        radius_lg: px(8.),
        radius_md: px(6.),
        radius_sm: px(4.),
    });

    let json = component_themes(&appearance.palettes, metrics);
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(&json) {
        // A bug in this module, not a user error: the JSON is generated here.
        panic!("veelume-kit generated an invalid gpui-component theme: {error:#}");
    }
    let registry = ThemeRegistry::global(cx).themes();
    let light = registry
        .get(component_theme_name(&appearance.palettes, "light", metrics).as_str())
        .cloned();
    let dark_theme = registry
        .get(component_theme_name(&appearance.palettes, "dark", metrics).as_str())
        .cloned();
    let theme = Theme::global_mut(cx);
    if let Some(light) = light {
        theme.light_theme = light;
    }
    if let Some(dark_theme) = dark_theme {
        theme.dark_theme = dark_theme;
    }
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        window,
        cx,
    );
    debug_assert_eq!(cx.theme().mode.is_dark(), dark);
}

/// The registry keeps the first theme of a name, so the name carries everything that
/// varies: the palette, the mode and the density's unit, which gpui-component's root
/// plugin sets as every window's rem on each frame (its theme's `font.size`).
fn component_theme_name(palettes: &Palettes, mode: &str, metrics: Metrics) -> String {
    format!("{} {mode} {}", palettes.name, f32::from(metrics.unit))
}

fn hex(color: Hsla) -> String {
    let Rgba { r, g, b, a } = color.to_rgb();
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        byte(r),
        byte(g),
        byte(b),
        byte(a)
    )
}

/// The palette pair as a gpui-component theme set (its JSON theme format).
fn component_themes(palettes: &Palettes, metrics: Metrics) -> String {
    let scheme = |p: &Palette, mode: &str| {
        let colors = [
            ("background", p.background),
            ("foreground", p.foreground),
            ("border", p.border),
            ("input.border", p.input),
            ("ring", p.ring),
            ("caret", p.foreground),
            ("selection.background", with_alpha(p.primary, 0.3)),
            ("accent.background", p.accent),
            ("accent.foreground", p.accent_foreground),
            ("muted.background", p.muted),
            ("muted.foreground", p.muted_foreground),
            ("primary.background", p.primary),
            ("primary.hover.background", with_alpha(p.primary, 0.9)),
            ("primary.active.background", p.primary),
            ("primary.foreground", p.primary_foreground),
            ("secondary.background", p.secondary),
            ("secondary.hover.background", p.accent),
            ("secondary.active.background", p.accent),
            ("secondary.foreground", p.secondary_foreground),
            ("danger.background", p.destructive),
            ("danger.foreground", p.destructive_foreground),
            ("warning.background", p.warning),
            ("warning.foreground", p.warning_foreground),
            ("success.background", p.success),
            ("success.foreground", p.success_foreground),
            ("popover.background", p.popover),
            ("popover.foreground", p.popover_foreground),
            ("list.background", p.background),
            ("list.hover.background", p.accent),
            ("list.active.background", p.accent),
            ("list.active.border", p.ring),
            ("sidebar.background", p.background),
            ("sidebar.foreground", p.foreground),
            ("sidebar.border", p.border),
            ("sidebar.accent.background", p.accent),
            ("sidebar.accent.foreground", p.accent_foreground),
            ("sidebar.primary.background", p.primary),
            ("sidebar.primary.foreground", p.primary_foreground),
            ("switch.background", p.muted),
            ("title_bar.background", p.background),
            ("title_bar.border", p.border),
            ("window.border", p.border),
            ("scrollbar.background", with_alpha(p.background, 0.)),
            (
                "scrollbar.thumb.background",
                with_alpha(p.muted_foreground, 0.5),
            ),
            ("scrollbar.thumb.hover.background", p.muted_foreground),
            ("skeleton.background", p.muted),
        ];
        let colors = colors
            .iter()
            .map(|(key, color)| format!("\"{key}\": \"{}\"", hex(*color)))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{{ \"name\": \"{name}\", \"mode\": \"{mode}\", \"font.size\": {size}, \
             \"radius\": 6, \"radius.lg\": 8, \"shadow\": false, \"colors\": {{ {colors} }} }}",
            name = component_theme_name(palettes, mode, metrics),
            size = f32::from(metrics.unit),
        )
    };
    format!(
        "{{ \"name\": \"veelume {name}\", \"author\": \"veelume-kit\", \"themes\": [{light}, {dark}] }}",
        name = palettes.name,
        light = scheme(&palettes.light, "light"),
        dark = scheme(&palettes.dark, "dark"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_rgba() {
        assert_eq!(hex(gpui_kit::rgb(0x112233).into()), "#112233ff");
    }

    #[test]
    fn warm_dark_matches_the_svelte_values() {
        // oklch(0.18 0.008 60) is #141110 in the browser (the screenshots' background).
        let bg = warm().dark.background.to_rgb();
        let byte = |v: f32| (v * 255.).round() as i32;
        assert!(
            (byte(bg.r) - 0x14).abs() <= 1 && (byte(bg.g) - 0x11).abs() <= 1,
            "{bg:?}"
        );
    }
}
