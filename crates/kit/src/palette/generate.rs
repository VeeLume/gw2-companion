//! Seed to roles: surfaces from the neutral, text solved against them, the accent, the
//! kit-owned status colours, and data ramps.
//!
//! Every text, border and focus role has a design lightness and a WCAG 2.2 target. If
//! the design colour misses the target on any surface the role can sit on, its OKLCH
//! lightness moves away from those surfaces (bisection, chroma and hue fixed, checked
//! on the final 8-bit colour) until it meets it on all of them. The design values are
//! set so the dark scheme also meets the APCA aims the tests check; WCAG alone
//! decides at run time.
//!
//! # Outlines
//!
//! A 3:1 outline (`border`, WCAG 1.4.11) goes only where the outline is the one thing
//! that shows a control or its state: a checkbox's or radio's box, an off switch's
//! track (its fill is quieter than 3:1, and the thumb is read against it), and a
//! field's edge while the pointer is over it. The focus ring is `focus`, 3:1 too.
//!
//! Everything else is drawn by fill or by a quiet line:
//! - Secondary buttons, segmented tracks and fields at rest sit on `control`, a wash
//!   of the text colour over whatever surface is under them, so they read on the
//!   ground, a pane and a dialog alike; hovered or pressed, `control_hover`, one step
//!   stronger. A secondary button has no outline at all; a field adds the `divider`
//!   as its edge, the label above it names it, and hover, focus and an error each
//!   give it a stronger edge.
//! - Containers (panes, cards, dashboard widgets, the table's lines, chips that are
//!   not selected) use the `divider`, never `border`.
//! - A status pill is its tint and its text, with no outline.

use super::contrast::contrast_ratio;
use super::oklch::{Oklch, Srgb};

/// Status hues, the same in every app: good leans teal and bad vermilion, so the two
/// part in hue and lightness for colour-blind users too.
pub const GOOD_HUE: f64 = 165.;
pub const WARN_HUE: f64 = 75.;
pub const BAD_HUE: f64 = 28.;
pub const INFO_HUE: f64 = 245.;

/// The hue a warm neutral's light surfaces lean toward: paper, not pink.
const PAPER_HUE: f64 = 70.;

/// The diverging ramp's ends: blue against vermilion.
const DIVERGING_LOW_HUE: f64 = 250.;
const DIVERGING_HIGH_HUE: f64 = 35.;

/// WCAG 2.2 targets per role.
pub mod target {
    /// Body text: 7:1 (AAA), on every surface and row state.
    pub const TEXT: f64 = 7.0;
    /// Secondary text and links: 4.5:1 (AA).
    pub const MUTED: f64 = 4.5;
    pub const LINK: f64 = 4.5;
    /// Placeholder and disabled text are exempt; the kit keeps 3:1.
    pub const FAINT: f64 = 3.0;
    /// Non-text contrast (WCAG 1.4.11): the outline that alone shows a control or
    /// its state (see the module docs), the focus ring, graphics.
    pub const BORDER: f64 = 3.0;
    pub const FOCUS: f64 = 3.0;
    pub const GRAPHIC: f64 = 3.0;
    /// A label on a filled control or status.
    pub const ON_FILL: f64 = 4.5;
    /// Status text on its tint and on the surfaces.
    pub const STATUS_TEXT: f64 = 4.5;
    /// A control drawn by fill stands apart from every surface by this step (a
    /// contrast ratio, no WCAG target: its label names it), and its hover from its
    /// rest by [`CONTROL_HOVER_STEP`].
    pub const CONTROL_STEP: f64 = 1.12;
    pub const CONTROL_HOVER_STEP: f64 = 1.08;
}

/// A colour laid over whatever surface is under it, at `alpha`: one fill that reads
/// the same on the ground, a pane and a dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wash {
    pub color: Srgb,
    pub alpha: f64,
}

impl Wash {
    /// The wash over `surface`, as the renderer blends it (in 8-bit sRGB).
    pub fn over(self, surface: Srgb) -> Srgb {
        let mix = |top: u8, below: u8| {
            (f64::from(top) * self.alpha + f64::from(below) * (1. - self.alpha)).round() as u8
        };
        Srgb {
            r: mix(self.color.r, surface.r),
            g: mix(self.color.g, surface.g),
            b: mix(self.color.b, surface.b),
        }
    }
}

/// Which schemes an app ships.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ships {
    #[default]
    Both,
    Dark,
    Light,
}

/// One of the two schemes a seed derives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    Dark,
    Light,
}

/// A category hue named by its role in the app (a currency, a rarity, a game mode).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Category {
    pub role: &'static str,
    /// OKLCH hue in degrees.
    pub hue: f64,
}

/// What an app gives; the kit derives everything else from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seed {
    /// Names the palettes and their gpui-component themes, whose registry keeps the
    /// first theme of a name: give every distinct seed its own name.
    pub name: &'static str,
    /// OKLCH hue of the neutral (the surfaces' and text's tint), in degrees.
    pub neutral_hue: f64,
    /// How much of that hue the neutrals carry: 0 is pure grey, 0.012 is clearly warm.
    pub neutral_chroma: f64,
    /// The accent: kept as the fill while a label reads on it, else solved.
    pub accent: Srgb,
    /// At most six reads well inline; the rest belong in a neutral "Other".
    pub categories: &'static [Category],
    pub ships: Ships,
}

impl Seed {
    /// A seed with no categories that ships both schemes.
    pub fn new(name: &'static str, neutral_hue: f64, neutral_chroma: f64, accent: Srgb) -> Self {
        Self {
            name,
            neutral_hue,
            neutral_chroma,
            accent,
            categories: &[],
            ships: Ships::Both,
        }
    }

    /// The roles of one scheme.
    pub fn roles(&self, scheme: Scheme) -> Roles {
        derive(self, scheme)
    }
}

/// A status (good, warn, bad, info) in one scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StatusRoles {
    /// A fill: badge, banner stripe, chart mark.
    pub solid: Srgb,
    /// The label on `solid`.
    pub on_solid: Srgb,
    /// A quiet background for a status message.
    pub tint: Srgb,
    /// Status text, on `tint` and on every surface.
    pub text: Srgb,
}

/// A category's colours in one scheme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CategoryRoles {
    pub role: &'static str,
    /// A mark (chart series, dot): 3:1 on the ground, layer and raised surfaces.
    pub mark: Srgb,
    /// Text in the category's colour: 4.5:1 on every surface.
    pub text: Srgb,
}

/// Every colour role of one scheme, as 8-bit sRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct Roles {
    pub scheme: Scheme,
    /// Surfaces by elevation. Dark: lighter is higher, never pure black. Light: the
    /// ground is off-white, raised and overlay are white.
    pub sunk: Srgb,
    pub ground: Srgb,
    pub layer: Srgb,
    pub raised: Srgb,
    pub overlay: Srgb,
    /// A hovered row or control.
    pub hover: Srgb,
    /// Dividers, containers' outlines and a field's edge at rest (no contrast target).
    pub divider: Srgb,
    /// A control drawn by fill (a secondary button, a segmented track, a field at
    /// rest): the text colour washed over the surface, [`target::CONTROL_STEP`] apart
    /// from every surface.
    pub control: Wash,
    /// The same control hovered or pressed: one step stronger.
    pub control_hover: Wash,
    /// Body text, 7:1 on every surface, hover, the selection tint and a control's
    /// fill at rest and hovered ([`Roles::text_grounds`], [`Roles::label_grounds`]).
    pub text: Srgb,
    /// Secondary text, 4.5:1 on the same and a field's fill
    /// ([`Roles::field_grounds`]; a hovered control's label is body text).
    pub muted: Srgb,
    /// Placeholder and disabled text, 3:1 on the ground and layer, bare and under
    /// the control fill.
    pub faint: Srgb,
    /// The outline that alone shows a control or its state (a checkbox's box, an off
    /// switch's track, a hovered field's edge), 3:1 on the ground, layer and raised;
    /// see the module docs for where it does not go.
    pub border: Srgb,
    /// The focus ring, 3:1 on every surface and hover.
    pub focus: Srgb,
    /// The accent fill (primary button, selected segment).
    pub accent: Srgb,
    /// The label on `accent`: white or a dark shade of the accent hue.
    pub on_accent: Srgb,
    /// Selection background, a quiet tint of the accent.
    pub accent_tint: Srgb,
    /// Links, 4.5:1 where text sits.
    pub link: Srgb,
    pub good: StatusRoles,
    pub warn: StatusRoles,
    pub bad: StatusRoles,
    pub info: StatusRoles,
    /// From less to more, in the accent hue: lighter means more on dark, darker on light.
    pub sequential: [Srgb; 5],
    /// Blue (low) to a neutral (middle) to vermilion (high).
    pub diverging: [Srgb; 5],
    /// The seed's categories, in its order.
    pub categories: Vec<CategoryRoles>,
}

impl Roles {
    /// The five surfaces, lowest first.
    pub fn surfaces(&self) -> [Srgb; 5] {
        [
            self.sunk,
            self.ground,
            self.layer,
            self.raised,
            self.overlay,
        ]
    }

    /// Everything text is read on: the surfaces, a hovered row, a selected row.
    pub fn text_grounds(&self) -> [Srgb; 7] {
        let [a, b, c, d, e] = self.surfaces();
        [a, b, c, d, e, self.hover, self.accent_tint]
    }

    /// A field's fill over each surface: what its value (body text), its unit and
    /// hint (muted) and its placeholder (faint) sit on.
    pub fn field_grounds(&self) -> Vec<Srgb> {
        washed(&self.surfaces(), &[self.control])
    }

    /// A control's fill at rest and hovered over each surface: what a secondary
    /// button's label (body text) sits on.
    pub fn label_grounds(&self) -> Vec<Srgb> {
        washed(&self.surfaces(), &[self.control, self.control_hover])
    }
}

/// Each of `washes` over each of `surfaces`.
fn washed(surfaces: &[Srgb], washes: &[Wash]) -> Vec<Srgb> {
    washes
        .iter()
        .flat_map(|wash| surfaces.iter().map(|surface| wash.over(*surface)))
        .collect()
}

/// Yellows and ambers darkened in place turn brown or olive: between hues 55 and 115
/// they turn toward orange as they darken below L 0.78 (Fluent's hue torsion).
pub fn torsion(l: f64, h: f64) -> f64 {
    if (55. ..=115.).contains(&h) && l < 0.78 {
        h - (25_f64).min((0.78 - l) * 95.)
    } else {
        h
    }
}

/// A colour at OKLCH `l c h`, hue torsion applied, gamut-mapped, in 8 bits.
fn tone(l: f64, c: f64, h: f64) -> Srgb {
    Oklch::new(l, c, torsion(l, h)).to_srgb()
}

fn meets(color: Srgb, against: &[Srgb], target: f64) -> bool {
    against
        .iter()
        .all(|surface| contrast_ratio(color, *surface) >= target)
}

/// The tone at `design` lightness if it meets `target` on every colour in `against`
/// (and `also`), else the one nearest `design` that does, lighter in the dark scheme
/// and darker in the light one. The far end (white or black) is taken to pass.
fn solve(
    dark: bool,
    design: f64,
    (c, h): (f64, f64),
    against: &[Srgb],
    target: f64,
    also: impl Fn(Srgb) -> bool,
) -> Srgb {
    let ok = |l: f64| {
        let color = tone(l, c, h);
        meets(color, against, target) && also(color)
    };
    if ok(design) {
        return tone(design, c, h);
    }
    let (mut lo, mut hi) = if dark { (design, 1.) } else { (0., design) };
    for _ in 0..40 {
        let mid = (lo + hi) / 2.;
        match (dark, ok(mid)) {
            (true, true) | (false, false) => hi = mid,
            (true, false) | (false, true) => lo = mid,
        }
    }
    tone(if dark { hi } else { lo }, c, h)
}

fn anything(_: Srgb) -> bool {
    true
}

/// `color` at the least alpha from `design` up (in steps of 0.005) that `ok` takes.
fn wash(color: Srgb, design: f64, ok: impl Fn(Wash) -> bool) -> Wash {
    let mut alpha = design;
    while alpha < 0.5 {
        let candidate = Wash { color, alpha };
        if ok(candidate) {
            return candidate;
        }
        alpha += 0.005;
    }
    Wash { color, alpha }
}

/// The smallest contrast step between `wash` over each surface and what lies under
/// it there (`under` of the surface).
fn step_on(wash: Wash, surfaces: &[Srgb], under: impl Fn(Srgb) -> Srgb) -> f64 {
    surfaces
        .iter()
        .map(|s| contrast_ratio(wash.over(*s), under(*s)))
        .fold(f64::INFINITY, f64::min)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The label that reads best on `fill` between white and `dark`, white preferred
/// while it reads and is not far behind (Radix's rule).
fn label_on(fill: Srgb, dark: Srgb) -> Srgb {
    let (white, shade) = (
        contrast_ratio(Srgb::WHITE, fill),
        contrast_ratio(dark, fill),
    );
    if white >= target::ON_FILL && white >= shade * 0.8 {
        Srgb::WHITE
    } else {
        dark
    }
}

fn status(dark: bool, hue: f64, warn: bool, ground_l: f64, surfaces: &[Srgb; 5]) -> StatusRoles {
    let [_, ground, layer, _, _] = *surfaces;
    let chroma = if dark { 0.13 } else { 0.15 };
    let dark_label = tone(0.22, 0.03, hue);
    let label_reads = |fill: Srgb| {
        contrast_ratio(Srgb::WHITE, fill).max(contrast_ratio(dark_label, fill)) >= target::ON_FILL
    };
    // Warn stays a bright amber with a dark label in both schemes: an amber darkened
    // for contrast reads brown. It is known by its label, not by an edge.
    let solid = if warn {
        tone(0.80, if dark { 0.15 } else { 0.16 }, hue)
    } else {
        solve(
            dark,
            if dark { 0.72 } else { 0.60 },
            (chroma, hue),
            &[ground, layer],
            target::GRAPHIC,
            label_reads,
        )
    };
    let tint = tone(
        ground_l + if dark { 0.05 } else { -0.03 },
        if dark { 0.045 } else { 0.035 },
        hue,
    );
    let mut against = surfaces.to_vec();
    against.push(tint);
    let text = solve(
        dark,
        if dark { 0.80 } else { 0.48 },
        (chroma, hue),
        &against,
        target::STATUS_TEXT,
        anything,
    );
    let on_solid =
        if warn || contrast_ratio(dark_label, solid) >= contrast_ratio(Srgb::WHITE, solid) {
            dark_label
        } else {
            Srgb::WHITE
        };
    StatusRoles {
        solid,
        on_solid,
        tint,
        text,
    }
}

fn derive(seed: &Seed, scheme: Scheme) -> Roles {
    let dark = scheme == Scheme::Dark;
    let (nh, nc) = (seed.neutral_hue, seed.neutral_chroma);
    let accent = Oklch::from(seed.accent);
    let (al, ac, ah) = (accent.l, accent.c, accent.h);
    let neutral = |l: f64, k: f64| tone(l, nc * k, nh);
    // A light tint of a red-orange neutral reads pink; the light surfaces of a warm
    // neutral (hues 20 to 90) lean toward yellow, where an off-white reads as paper.
    let paper_hue = if (20. ..=90.).contains(&nh) {
        nh + (PAPER_HUE - nh) * 0.75
    } else {
        nh
    };
    let paper = |l: f64, k: f64| tone(l, nc * k, paper_hue);

    // Surfaces: a little more of the neutral hue as they rise.
    // Light: a warm off-white ground (never pure white), the layer a clear step
    // lighter, raised and overlay white; each step far enough apart to tell the
    // surfaces apart without their outlines.
    let ground_l = if dark { 0.185 } else { 0.955 };
    let (sunk, ground, layer, raised, overlay, hover, divider) = if dark {
        (
            neutral(0.155, 1.),
            neutral(ground_l, 1.),
            neutral(0.215, 1.1),
            neutral(0.25, 1.2),
            neutral(0.285, 1.3),
            neutral(0.30, 1.2),
            neutral(0.32, 1.1),
        )
    } else {
        (
            paper(0.925, 0.8),
            paper(ground_l, 0.65),
            paper(0.978, 0.4),
            paper(1., 0.),
            paper(1., 0.),
            paper(0.93, 0.7),
            paper(0.87, 0.7),
        )
    };
    let surfaces = [sunk, ground, layer, raised, overlay];
    let accent_tint = tone(
        ground_l + if dark { 0.06 } else { -0.03 },
        (ac * 0.35).min(0.06),
        ah,
    );
    let ring_grounds = [sunk, ground, layer, raised, overlay, hover];

    // Controls drawn by fill: the design text colour washed over the surface, as
    // little as stands apart on every surface, the hover a step more.
    let text_l = if dark { 0.95 } else { 0.2 };
    let ink = tone(text_l, nc * 0.6, nh);
    let control = wash(ink, if dark { 0.07 } else { 0.06 }, |w| {
        step_on(w, &surfaces, |s| s) >= target::CONTROL_STEP
    });
    let control_hover = wash(ink, control.alpha + 0.04, |w| {
        step_on(w, &surfaces, |s| control.over(s)) >= target::CONTROL_HOVER_STEP
    });
    let rows = [sunk, ground, layer, raised, overlay, hover, accent_tint];
    let fields = [&rows[..], &washed(&surfaces, &[control])].concat();
    let labels = [&rows[..], &washed(&surfaces, &[control, control_hover])].concat();

    // Text. The dark design values sit high enough that the APCA aims hold too.
    let text = solve(
        dark,
        text_l,
        (nc * 0.6, nh),
        &labels,
        target::TEXT,
        anything,
    );
    let muted = solve(
        dark,
        // A step further from the surfaces than a bare 4.5:1 needs, so a unit or
        // hint in a field keeps the APCA aim (Lc 60) on the field's fill.
        if dark { 0.815 } else { 0.475 },
        (nc * 1.2, nh),
        &fields,
        target::MUTED,
        anything,
    );
    // A placeholder sits in a field, on the control fill.
    let faint = solve(
        dark,
        if dark { 0.58 } else { 0.64 },
        (nc * 1.2, nh),
        &[ground, layer, control.over(ground), control.over(layer)],
        target::FAINT,
        anything,
    );
    let border = solve(
        dark,
        if dark { 0.59 } else { 0.68 },
        (nc * 1.2, nh),
        &[ground, layer, raised],
        target::BORDER,
        anything,
    );

    // Accent: the seed stays the fill while a label reads on it and it stands apart
    // from the ground; a button is known by its label, so it needs no 3:1 edge.
    let dark_label = tone(0.2, (ac * 0.3).min(0.04), ah);
    let label_reads = |fill: Srgb| {
        contrast_ratio(Srgb::WHITE, fill).max(contrast_ratio(dark_label, fill)) >= target::ON_FILL
    };
    let apart = distance(seed.accent.oklab(), Oklch::new(ground_l, 0., 0.).oklab()) >= 0.12;
    let accent_fill = if label_reads(seed.accent) && apart {
        seed.accent
    } else {
        solve(
            dark,
            al,
            (ac, ah),
            &[ground, layer],
            target::GRAPHIC,
            label_reads,
        )
    };
    let on_accent = label_on(accent_fill, dark_label);
    let link = solve(
        dark,
        if dark { al.max(0.81) } else { al.min(0.55) },
        (ac, ah),
        &rows,
        target::LINK,
        anything,
    );
    let focus = solve(
        dark,
        if dark { al.max(0.72) } else { al },
        (ac, ah),
        &ring_grounds,
        target::FOCUS,
        anything,
    );

    let status = |hue, warn| status(dark, hue, warn, ground_l, &surfaces);

    // Data. Sequential: chroma peaks mid ramp.
    let sequential = std::array::from_fn(|i| {
        let step = i as f64;
        let l = if dark {
            0.36 + 0.12 * step
        } else {
            0.90 - 0.12 * step
        };
        let peak = step.min(4. - step);
        tone(l, ac.min(0.16) * (0.7 + 0.25 * peak), ah)
    });
    let (end_l, inner_l, mid_l, end_c, inner_c) = if dark {
        (0.74, 0.60, 0.46, 0.13, 0.08)
    } else {
        (0.50, 0.68, 0.88, 0.15, 0.09)
    };
    let diverging = [
        tone(end_l, end_c, DIVERGING_LOW_HUE),
        tone(inner_l, inner_c, DIVERGING_LOW_HUE),
        neutral(mid_l, 1.),
        tone(inner_l, inner_c, DIVERGING_HIGH_HUE),
        tone(end_l, end_c, DIVERGING_HIGH_HUE),
    ];
    let categories = seed
        .categories
        .iter()
        .map(|category| {
            let chroma = if dark { 0.13 } else { 0.15 };
            CategoryRoles {
                role: category.role,
                mark: solve(
                    dark,
                    if dark { 0.72 } else { 0.60 },
                    (chroma, category.hue),
                    &[ground, layer, raised],
                    target::GRAPHIC,
                    anything,
                ),
                text: solve(
                    dark,
                    if dark { 0.80 } else { 0.48 },
                    (chroma, category.hue),
                    &surfaces,
                    target::STATUS_TEXT,
                    anything,
                ),
            }
        })
        .collect();

    Roles {
        scheme,
        sunk,
        ground,
        layer,
        raised,
        overlay,
        hover,
        divider,
        control,
        control_hover,
        text,
        muted,
        faint,
        border,
        focus,
        accent: accent_fill,
        on_accent,
        accent_tint,
        link,
        good: status(GOOD_HUE, false),
        warn: status(WARN_HUE, true),
        bad: status(BAD_HUE, false),
        info: status(INFO_HUE, false),
        sequential,
        diverging,
        categories,
    }
}
