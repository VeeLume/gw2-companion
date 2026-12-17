//! Colour from a seed: an app names a neutral hue, how much of it, and one accent; the
//! kit derives every role of both schemes with its contrast solved, not assumed.
//!
//! - [`oklch`]: sRGB, OKLab and OKLCH, CSS Color 4 gamut mapping.
//! - [`contrast`]: the WCAG 2.2 ratio, the only measure the generator uses.
//! - [`generate`]: [`Seed`] to [`Roles`].
//!
//! [`Palettes::from_seed`] turns the roles into the kit's [`Palettes`], which
//! [`crate::theme::apply`] installs as [`crate::Tokens`] and the gpui-component theme.
//!
//! Outlines are rare: a 3:1 `border` only where the outline alone shows a control or
//! its state (checkbox, radio, an off switch, a hovered field), the focus ring, and
//! otherwise fills (`control`) and the `divider`. The rule, and which part goes
//! where, is in [`generate`]'s docs.

pub mod contrast;
pub mod generate;
pub mod oklch;

#[cfg(test)]
mod tests;

pub use contrast::{contrast_ratio, relative_luminance};
pub use generate::{
    Category, CategoryRoles, Roles, Scheme, Seed, Ships, StatusRoles, Wash, torsion,
};
pub use oklch::{Oklch, Srgb, gamut_map};

use crate::theme::{Palette, Palettes, RoleColors, StatusColors};

impl Palette {
    /// The kit's palette (shadcn names) from one scheme's roles, mapped as [`crate::theme::warm`]
    /// uses them: cards on the layer, popovers on the overlay, quiet fills (secondary,
    /// muted) sunk in light and raised in dark, hover as the accent background.
    pub fn from_roles(roles: &Roles) -> Self {
        let fill = match roles.scheme {
            Scheme::Dark => roles.raised,
            Scheme::Light => roles.sunk,
        };
        let c = Srgb::to_hsla;
        Self {
            background: c(roles.ground),
            foreground: c(roles.text),
            card: c(roles.layer),
            card_foreground: c(roles.text),
            popover: c(roles.overlay),
            popover_foreground: c(roles.text),
            primary: c(roles.accent),
            primary_foreground: c(roles.on_accent),
            secondary: c(fill),
            secondary_foreground: c(roles.text),
            muted: c(fill),
            muted_foreground: c(roles.muted),
            // gpui-component paints its hovered and highlighted items (menus, selects,
            // the command palette) with `accent`, mostly on the overlay surface, where
            // `hover` barely shows in dark. A step of the text colour over the overlay
            // shows on every surface and stays neutral.
            accent: c(roles.overlay).blend(c(roles.text).opacity(0.1)),
            accent_foreground: c(roles.text),
            destructive: c(roles.bad.solid),
            destructive_foreground: c(roles.bad.on_solid),
            border: c(roles.divider),
            // gpui-component's fields and selects take this as their edge at rest: a
            // field's edge is the divider, its 3:1 `role.border` only on hover (see
            // `generate`'s outline rule).
            input: c(roles.divider),
            ring: c(roles.focus),
            warning: c(roles.warn.solid),
            warning_foreground: c(roles.warn.on_solid),
            success: c(roles.good.solid),
            success_foreground: c(roles.good.on_solid),
            role: RoleColors::from_roles(roles),
        }
    }
}

impl StatusColors {
    fn from_roles(status: &StatusRoles) -> Self {
        let c = Srgb::to_hsla;
        Self {
            solid: c(status.solid),
            on_solid: c(status.on_solid),
            tint: c(status.tint),
            text: c(status.text),
        }
    }
}

impl RoleColors {
    /// One scheme's roles as colours.
    pub fn from_roles(roles: &Roles) -> Self {
        let c = Srgb::to_hsla;
        Self {
            sunk: c(roles.sunk),
            ground: c(roles.ground),
            layer: c(roles.layer),
            raised: c(roles.raised),
            overlay: c(roles.overlay),
            hover: c(roles.hover),
            divider: c(roles.divider),
            control: wash(roles.control),
            control_hover: wash(roles.control_hover),
            text: c(roles.text),
            muted: c(roles.muted),
            faint: c(roles.faint),
            border: c(roles.border),
            focus: c(roles.focus),
            accent: c(roles.accent),
            on_accent: c(roles.on_accent),
            accent_tint: c(roles.accent_tint),
            link: c(roles.link),
            good: StatusColors::from_roles(&roles.good),
            warn: StatusColors::from_roles(&roles.warn),
            bad: StatusColors::from_roles(&roles.bad),
            info: StatusColors::from_roles(&roles.info),
            scrim: scrim(roles.scheme),
            sequential: roles.sequential.map(c),
            diverging: roles.diverging.map(c),
        }
    }
}

/// A wash as a translucent colour, which the renderer lays over the surface.
fn wash(wash: Wash) -> crate::gpui::Hsla {
    crate::color::with_alpha(wash.color.to_hsla(), wash.alpha as f32)
}

/// The dim behind a dialog: black, enough to read as dimmed on either scheme.
pub fn scrim(scheme: Scheme) -> crate::gpui::Hsla {
    let alpha = match scheme {
        Scheme::Dark => 0.40,
        Scheme::Light => 0.25,
    };
    crate::gpui::hsla(0., 0., 0., alpha)
}

impl Palettes {
    /// Both palettes of `seed`. A seed that ships one scheme fills both with it.
    pub fn from_seed(seed: &Seed) -> Self {
        let palette = |scheme| Palette::from_roles(&seed.roles(scheme));
        let (light, dark) = match seed.ships {
            Ships::Both => (palette(Scheme::Light), palette(Scheme::Dark)),
            Ships::Dark => {
                let dark = palette(Scheme::Dark);
                (dark, dark)
            }
            Ships::Light => {
                let light = palette(Scheme::Light);
                (light, light)
            }
        };
        Self {
            name: seed.name,
            light,
            dark,
        }
    }
}

/// The seed of [`crate::theme::warm`]: the neutral hue of the Svelte kit's charcoal
/// (`#141110`), a clearly warm chroma, and its amber accent.
pub fn warm_seed() -> Seed {
    Seed::new(
        "warm",
        Oklch::from(Srgb::hex(0x141110)).h,
        0.012,
        Srgb::hex(0xe9a23b),
    )
}
