//! Design tokens: the palette (shadcn token names, as in `@veelume/ui`'s `theme.css`),
//! density, and the appearance an app runs with.
//!
//! The kit installs the palette twice: as [`Tokens`] for its own parts, and as a
//! gpui-component theme so the components it reuses (text input, scrollbars, popovers)
//! draw from the same colours. Apps pick a palette and an [`Appearance`]; they never
//! set gpui-component colours themselves.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Global, Hsla, Pixels, Rgba, Window, WindowAppearance};

use crate::Tone;
use crate::color::with_alpha;
use crate::fonts::Fonts;
pub use crate::metrics::{Density, Header, Metrics, radius, space};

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
    /// The divider, for gpui-component's lines.
    pub border: Hsla,
    /// A field's edge at rest (the divider), for gpui-component's inputs and selects;
    /// the 3:1 outline is `role.border`.
    pub input: Hsla,
    pub ring: Hsla,
    pub warning: Hsla,
    pub warning_foreground: Hsla,
    pub success: Hsla,
    pub success_foreground: Hsla,
    /// The kit's own roles, beyond the shadcn names: surfaces by elevation, the solved
    /// text levels, links, status sets and data ramps. Parts paint with these.
    pub role: RoleColors,
}

/// A status's colours: a solid fill, the label on it, a quiet tint, and text that
/// reads on the tint and on every surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusColors {
    pub solid: Hsla,
    pub on_solid: Hsla,
    pub tint: Hsla,
    pub text: Hsla,
}

/// One scheme's roles as [`crate::palette::Roles`] solves them (without the seed's
/// categories, which an app reads from [`crate::palette::Seed::roles`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoleColors {
    /// Surfaces by elevation, lowest first.
    pub sunk: Hsla,
    pub ground: Hsla,
    pub layer: Hsla,
    pub raised: Hsla,
    pub overlay: Hsla,
    /// A hovered row or control.
    pub hover: Hsla,
    /// Dividers, containers' outlines (panes, cards, widgets, unselected chips) and a
    /// field's edge at rest.
    pub divider: Hsla,
    /// The fill of a control drawn by fill (secondary button, segmented track, field
    /// at rest), translucent so it reads on any surface; `control_hover` is the same
    /// control hovered or pressed.
    pub control: Hsla,
    pub control_hover: Hsla,
    /// Body text (7:1), secondary text (4.5:1), placeholder and disabled text (3:1).
    pub text: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// The 3:1 outline, only where it alone shows a control or its state (checkbox,
    /// radio, an off switch's track, a hovered field), and the focus ring (3:1).
    /// Never on containers or secondary buttons: see [`crate::palette::generate`].
    pub border: Hsla,
    pub focus: Hsla,
    /// The accent fill, its label, the selection tint, links.
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub accent_tint: Hsla,
    pub link: Hsla,
    pub good: StatusColors,
    pub warn: StatusColors,
    pub bad: StatusColors,
    pub info: StatusColors,
    /// What dims the window behind a dialog (and only a dialog): black, at 40 % in
    /// dark and 25 % in light.
    pub scrim: Hsla,
    /// Less to more, in the accent hue.
    pub sequential: [Hsla; 5],
    /// Low (blue), neutral, high (vermilion).
    pub diverging: [Hsla; 5],
}

/// A light and a dark palette that belong together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palettes {
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

/// `warm`: warm charcoal with an amber accent, derived from
/// [`crate::palette::warm_seed`] with every contrast solved.
pub fn warm() -> Palettes {
    Palettes::from_seed(&crate::palette::warm_seed())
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
            density: Density::default(),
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
    /// The faces the type roles draw with.
    pub font: Fonts,
    /// Controls and chips ([`radius::CONTROL`]).
    pub radius_control: Pixels,
    /// Menus, cards and fields ([`radius::SURFACE`]).
    pub radius_surface: Pixels,
    /// Panes and dialogs ([`radius::PANEL`]).
    pub radius_panel: Pixels,
    /// Earlier names, by size: `radius_panel`.
    pub radius_lg: Pixels,
    /// `radius_surface`.
    pub radius_md: Pixels,
    /// `radius_control`.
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
    // The faces are chosen once, and an app's display face holds across appearances.
    let font = cx
        .try_global::<Tokens>()
        .map_or_else(|| Fonts::system(cx), |t| t.font);
    cx.set_global(Tokens {
        color: palette,
        dark,
        density: appearance.density,
        metrics,
        font,
        radius_control: radius::CONTROL,
        radius_surface: radius::SURFACE,
        radius_panel: radius::PANEL,
        radius_lg: radius::PANEL,
        radius_md: radius::SURFACE,
        radius_sm: radius::CONTROL,
    });

    let json = component_themes(&appearance.palettes, metrics, font);
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(&json) {
        // A bug in this module, not a user error: the JSON is generated here.
        panic!("veelume-kit generated an invalid gpui-component theme: {error:#}");
    }
    let registry = ThemeRegistry::global(cx).themes();
    let light = registry
        .get(component_theme_name(&appearance.palettes, "light", metrics, font).as_str())
        .cloned();
    let dark_theme = registry
        .get(component_theme_name(&appearance.palettes, "dark", metrics, font).as_str())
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
/// varies: the palette, the mode, the interface face and the density's unit, which
/// gpui-component's root plugin sets as every window's rem on each frame (its theme's
/// `font.size`).
fn component_theme_name(palettes: &Palettes, mode: &str, metrics: Metrics, font: Fonts) -> String {
    format!(
        "{} {mode} {} {}",
        palettes.name,
        f32::from(metrics.unit),
        font.ui
    )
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
fn component_themes(palettes: &Palettes, metrics: Metrics, font: Fonts) -> String {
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
            // Charts: the axis line is `border` (the divider), its ticks muted text; the
            // grid the divider too, and a series without a colour of its own the one
            // data colour (`Tone::Normal`, the accent).
            ("chart.grid", p.role.divider),
            ("chart.2", Tone::Normal.solid(p)),
            // The dim behind dialogs: gpui-component paints its dialog overlay with it.
            ("overlay", p.role.scrim),
        ];
        let colors = colors
            .iter()
            .map(|(key, color)| format!("\"{key}\": \"{}\"", hex(*color)))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{{ \"name\": \"{name}\", \"mode\": \"{mode}\", \"font.size\": {size}, \
             \"font.family\": \"{family}\", \"radius\": {radius}, \"radius.lg\": {radius_lg}, \
             \"shadow\": false, \"colors\": {{ {colors} }} }}",
            name = component_theme_name(palettes, mode, metrics, font),
            size = f32::from(metrics.unit),
            family = font.ui,
            radius = f32::from(radius::SURFACE),
            radius_lg = f32::from(radius::PANEL),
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

    /// gpui-component's charts take their axis, ticks, grid and default series from the
    /// kit's roles.
    #[gpui_kit::test]
    fn charts_draw_in_the_kits_roles(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            let role = tokens(cx).color.role;
            let theme = cx.theme();
            assert_eq!(hex(theme.border), hex(role.divider), "the axis line");
            assert_eq!(hex(theme.muted_foreground), hex(role.muted), "the ticks");
            assert_eq!(hex(theme.chart_grid), hex(role.divider), "the grid");
            assert_eq!(hex(theme.chart_2), hex(role.accent), "the series");
        });
    }

    #[test]
    fn warm_is_the_warm_seed() {
        let warm = warm();
        assert_eq!(warm.name, "warm");
        assert_eq!(warm.dark.role.accent, warm.dark.primary);
        assert_eq!(warm.light.role.ground, warm.light.background);
    }
}
