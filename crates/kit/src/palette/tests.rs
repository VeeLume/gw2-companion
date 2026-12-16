//! The generator against the five seeds of its prototype: every role pair passes its
//! WCAG gate in both schemes, and the APCA design aims hold.

use super::contrast::apca;
use super::generate::target;
use super::*;
use crate::gpui;

fn neutral_of(hex: u32) -> f64 {
    Oklch::from(Srgb::hex(hex)).h
}

const CATEGORIES: &[Category] = &[
    Category {
        role: "income",
        hue: 85.,
    },
    Category {
        role: "spending",
        hue: 310.,
    },
    Category {
        role: "savings",
        hue: 220.,
    },
];

/// The prototype's seeds: warm charcoal with amber, cool violet, near-grey with
/// orange, green-grey with a deep green, pure grey with a black accent.
fn seeds() -> Vec<Seed> {
    vec![
        Seed {
            categories: CATEGORIES,
            ..warm_seed()
        },
        Seed::new("starlume", neutral_of(0x141319), 0.014, Srgb::hex(0xa996ff)),
        Seed::new("hearth", neutral_of(0x131316), 0.006, Srgb::hex(0xe8915a)),
        Seed::new("connect", 160., 0.008, Srgb::hex(0x006c52)),
        Seed::new("stibu", 0., 0., Srgb::hex(0x171717)),
    ]
}

fn each_scheme(mut check: impl FnMut(&Seed, &Roles, &str)) {
    for seed in seeds() {
        for scheme in [Scheme::Dark, Scheme::Light] {
            let roles = seed.roles(scheme);
            check(&seed, &roles, &format!("{} {scheme:?}", seed.name));
        }
    }
}

/// The lowest ratio of `color` on `grounds`, with the surface that gives it.
fn worst(color: Srgb, grounds: &[Srgb]) -> (f64, Srgb) {
    grounds
        .iter()
        .map(|g| (contrast_ratio(color, *g), *g))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("grounds")
}

fn gate(
    failures: &mut Vec<String>,
    at: &str,
    role: &str,
    color: Srgb,
    grounds: &[Srgb],
    need: f64,
) {
    let (ratio, on) = worst(color, grounds);
    if ratio < need {
        failures.push(format!(
            "{at}: {role} {color} on {on} is {ratio:.2}, needs {need}"
        ));
    }
}

#[test]
fn every_role_pair_passes_its_wcag_gate() {
    let mut failures = Vec::new();
    each_scheme(|_, r, at| {
        let f = &mut failures;
        let surfaces = r.surfaces();
        let rows = r.text_grounds();
        let rings = [r.sunk, r.ground, r.layer, r.raised, r.overlay, r.hover];
        gate(f, at, "text", r.text, &rows, target::TEXT);
        gate(f, at, "label", r.text, &r.label_grounds(), target::TEXT);
        gate(f, at, "muted", r.muted, &rows, target::MUTED);
        gate(
            f,
            at,
            "muted in a field",
            r.muted,
            &r.field_grounds(),
            target::MUTED,
        );
        gate(f, at, "link", r.link, &rows, target::LINK);
        let fields = [
            r.ground,
            r.layer,
            r.control.over(r.ground),
            r.control.over(r.layer),
        ];
        gate(f, at, "faint", r.faint, &fields, target::FAINT);
        let controls = [r.ground, r.layer, r.raised];
        gate(f, at, "border", r.border, &controls, target::BORDER);
        gate(f, at, "focus", r.focus, &rings, target::FOCUS);
        // Controls drawn by fill stand apart from every surface, and hovered from
        // their rest.
        for s in surfaces {
            let rest = r.control.over(s);
            let step = contrast_ratio(rest, s);
            if step < target::CONTROL_STEP {
                f.push(format!(
                    "{at}: control on {s} steps {step:.3}, needs {}",
                    target::CONTROL_STEP
                ));
            }
            let step = contrast_ratio(r.control_hover.over(s), rest);
            if step < target::CONTROL_HOVER_STEP {
                f.push(format!(
                    "{at}: control hover on {s} steps {step:.3}, needs {}",
                    target::CONTROL_HOVER_STEP
                ));
            }
        }
        gate(
            f,
            at,
            "on accent",
            r.on_accent,
            &[r.accent],
            target::ON_FILL,
        );
        for (name, s) in [
            ("good", r.good),
            ("warn", r.warn),
            ("bad", r.bad),
            ("info", r.info),
        ] {
            gate(
                f,
                at,
                &format!("{name} on solid"),
                s.on_solid,
                &[s.solid],
                target::ON_FILL,
            );
            let mut grounds = surfaces.to_vec();
            grounds.push(s.tint);
            gate(
                f,
                at,
                &format!("{name} text"),
                s.text,
                &grounds,
                target::STATUS_TEXT,
            );
            if name != "warn" {
                let edge = [r.ground, r.layer];
                gate(
                    f,
                    at,
                    &format!("{name} solid"),
                    s.solid,
                    &edge,
                    target::GRAPHIC,
                );
            }
        }
        for c in &r.categories {
            gate(
                f,
                at,
                &format!("{} mark", c.role),
                c.mark,
                &controls,
                target::GRAPHIC,
            );
            gate(
                f,
                at,
                &format!("{} text", c.role),
                c.text,
                &surfaces,
                target::STATUS_TEXT,
            );
        }
        for (i, end) in [(0, r.diverging[0]), (4, r.diverging[4])] {
            gate(
                f,
                at,
                &format!("diverging {i}"),
                end,
                &[r.ground, r.layer],
                target::GRAPHIC,
            );
        }
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// APCA's design aims, measured on the worst ground. Test-only: APCA is not licensed
/// for shipping, so the generator never computes it.
#[test]
fn apca_design_aims_hold() {
    let mut failures = Vec::new();
    each_scheme(|_, r, at| {
        let rows = r.text_grounds();
        let labels = r.label_grounds();
        let fields = r.field_grounds();
        let rings = [r.sunk, r.ground, r.layer, r.raised, r.overlay, r.hover];
        let controls = [r.ground, r.layer, r.raised];
        for (role, color, grounds, aim) in [
            // Body text aims at Lc 90; 88 is within the measure's own rounding.
            ("text", r.text, &rows[..], 88.),
            // A control's label and a field's value are a few words, not a text to
            // read: APCA's minimum for body text, Lc 75.
            ("label", r.text, &labels[..], 75.),
            ("muted in a field", r.muted, &fields[..], 60.),
            ("muted", r.muted, &rows[..], 60.),
            ("link", r.link, &rows[..], 60.),
            ("border", r.border, &controls[..], 30.),
            ("focus", r.focus, &rings[..], 45.),
        ] {
            let lc = grounds
                .iter()
                .map(|g| apca(color, *g).abs())
                .fold(f64::INFINITY, f64::min);
            if lc < aim {
                failures.push(format!(
                    "{at}: {role} {color} reaches Lc {lc:.1}, aims at {aim}"
                ));
            }
        }
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn warn_solid_stays_a_bright_amber() {
    each_scheme(|_, r, at| {
        let warn = Oklch::from(r.warn.solid);
        assert!(
            warn.l >= 0.78,
            "{at}: warn solid {} is dark: {warn:?}",
            r.warn.solid
        );
        assert!(
            warn.c >= 0.12,
            "{at}: warn solid {} is dull: {warn:?}",
            r.warn.solid
        );
        assert!(
            (60. ..=90.).contains(&warn.h),
            "{at}: warn solid {} is not amber: {warn:?}",
            r.warn.solid
        );
        // A dark label on it, never white.
        assert!(
            Oklch::from(r.warn.on_solid).l < 0.4,
            "{at}: warn label {}",
            r.warn.on_solid
        );
    });
}

#[test]
fn dark_ambers_turn_toward_orange() {
    assert_eq!(torsion(0.9, 75.), 75.);
    assert_eq!(torsion(0.5, 200.), 200.);
    assert!((torsion(0.7, 75.) - (75. - 7.6)).abs() < 1e-9);
    assert_eq!(torsion(0.3, 75.), 50.);
    // Warn text in light is darkened for contrast, so it is turned: burnt orange.
    let warn_text = Oklch::from(warm_seed().roles(Scheme::Light).warn.text);
    assert!(warn_text.h < 65., "{warn_text:?}");
}

#[test]
fn a_readable_seed_stays_the_accent_fill() {
    let seed = warm_seed();
    for scheme in [Scheme::Dark, Scheme::Light] {
        assert_eq!(seed.roles(scheme).accent, seed.accent, "{scheme:?}");
    }
    // Black cannot stand on a dark ground: it is solved lighter, its label still reads.
    let stibu = Seed::new("stibu", 0., 0., Srgb::hex(0x171717));
    let dark = stibu.roles(Scheme::Dark);
    assert_ne!(dark.accent, stibu.accent);
    assert!(contrast_ratio(dark.accent, dark.ground) >= target::GRAPHIC);
    assert_eq!(stibu.roles(Scheme::Light).accent, stibu.accent);
}

#[test]
fn the_sequential_ramp_rises_toward_more() {
    each_scheme(|_, r, at| {
        let y = r.sequential.map(relative_luminance);
        let rising = y.windows(2).all(|w| w[1] > w[0]);
        let falling = y.windows(2).all(|w| w[1] < w[0]);
        match r.scheme {
            Scheme::Dark => assert!(rising, "{at}: {y:?}"),
            Scheme::Light => assert!(falling, "{at}: {y:?}"),
        }
    });
}

#[test]
fn surfaces_rise_by_lightness_in_dark() {
    let r = warm_seed().roles(Scheme::Dark);
    let y = r.surfaces().map(relative_luminance);
    assert!(y.windows(2).all(|w| w[1] > w[0]), "{y:?}");
    assert_ne!(r.sunk, Srgb::BLACK);
    let light = warm_seed().roles(Scheme::Light);
    assert_eq!(light.raised, Srgb::WHITE);
}

/// Light is not paper white: the ground is a warm off-white (the seed's neutral),
/// and sunk, ground, layer and raised step apart enough to be told apart without
/// their outlines, while every text role still passes on all of them (the WCAG gate
/// above checks every surface).
#[test]
fn the_light_ground_is_warm_and_its_layers_part() {
    for seed in seeds() {
        let r = seed.roles(Scheme::Light);
        let ground = Oklch::from(r.ground);
        assert_ne!(r.ground, Srgb::WHITE, "{}", seed.name);
        assert!(ground.l < 0.97, "{}: off-white, L {}", seed.name, ground.l);
        if seed.neutral_chroma >= 0.01 {
            assert!(ground.c >= 0.006, "{}: tinted, C {}", seed.name, ground.c);
            // The neutral's hue, or, for a warm one, leaning toward paper.
            let toward = if (20. ..=90.).contains(&seed.neutral_hue) {
                70.
            } else {
                seed.neutral_hue
            };
            let (low, high) = (
                seed.neutral_hue.min(toward) - 10.,
                seed.neutral_hue.max(toward) + 10.,
            );
            assert!(
                (low..=high).contains(&ground.h),
                "{}: hue {}",
                seed.name,
                ground.h
            );
        }
        let [sunk, ground, layer, raised, _] = r.surfaces();
        for (low, high) in [(sunk, ground), (ground, layer), (layer, raised)] {
            let step = contrast_ratio(low, high);
            assert!(
                step >= 1.04,
                "{}: {low:?} to {high:?} is {step:.3}",
                seed.name
            );
        }
        assert!(contrast_ratio(r.text, r.sunk) >= 7.0);
    }
}

#[test]
fn palettes_follow_the_roles_and_ships() {
    let seed = warm_seed();
    let palettes = Palettes::from_seed(&seed);
    let dark = seed.roles(Scheme::Dark);
    assert_eq!(palettes.name, seed.name);
    assert_eq!(palettes.dark.background, dark.ground.to_hsla());
    assert_eq!(palettes.dark.primary, dark.accent.to_hsla());
    assert_eq!(palettes.dark.ring, dark.focus.to_hsla());
    // The outline rule: gpui-component's fields take the divider as their edge at
    // rest; the 3:1 border stays a role of its own, and the control fill is a wash.
    assert_eq!(palettes.dark.input, dark.divider.to_hsla());
    assert_eq!(palettes.dark.role.border, dark.border.to_hsla());
    let fill = palettes.dark.role.control;
    assert!(fill.a > 0. && fill.a < 0.3, "{fill:?}");
    assert!(palettes.dark.role.control_hover.a > fill.a);
    assert_eq!(
        palettes.light.background,
        seed.roles(Scheme::Light).ground.to_hsla()
    );

    let dark_only = Palettes::from_seed(&Seed {
        ships: Ships::Dark,
        ..seed
    });
    assert_eq!(dark_only.light, dark_only.dark);
    assert_eq!(dark_only.dark, palettes.dark);
}

/// Seeded palettes install like `warm()`: tokens and the gpui-component theme.
#[gpui::test]
fn seeded_palettes_apply(cx: &mut gpui::TestAppContext) {
    use gpui_kit::component::ActiveTheme as _;

    use crate::{Appearance, ColorScheme};

    cx.update(|cx| {
        crate::init(cx);
        let palettes = crate::theme::warm();
        for (scheme, palette) in [
            (ColorScheme::Dark, palettes.dark),
            (ColorScheme::Light, palettes.light),
        ] {
            let appearance = Appearance {
                palettes,
                scheme,
                ..Appearance::default()
            };
            crate::theme::apply(appearance, None, cx);
            assert_eq!(crate::tokens(cx).color, palette);
            let bg = cx.theme().background.to_rgb();
            let want = palette.background.to_rgb();
            assert!(
                (bg.r - want.r).abs() < 0.01 && (bg.g - want.g).abs() < 0.01,
                "{scheme:?}"
            );
        }
    });
}
