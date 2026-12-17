//! sRGB, OKLab and OKLCH (Björn Ottosson's matrices), and CSS Color 4 gamut mapping:
//! a colour outside sRGB loses chroma at constant lightness and hue until it fits.

use std::fmt;

use gpui_kit::{Hsla, Rgba};

/// An 8-bit sRGB colour: what the screen shows, and what contrast is measured on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Srgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Srgb {
    pub const WHITE: Self = Self::hex(0xffffff);
    pub const BLACK: Self = Self::hex(0x000000);

    /// `Srgb::hex(0xe9a23b)` is `#e9a23b`.
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        }
    }

    /// The channels in linear light, 0 to 1.
    pub fn linear(self) -> [f64; 3] {
        [self.r, self.g, self.b].map(|v| srgb_to_linear(f64::from(v) / 255.))
    }

    /// The colour in OKLab: `[L, a, b]`.
    pub fn oklab(self) -> [f64; 3] {
        linear_to_oklab(self.linear())
    }

    /// From linear light, clamped into the cube and rounded to 8 bits.
    pub fn from_linear(rgb: [f64; 3]) -> Self {
        let byte = |v: f64| (linear_to_srgb(v.clamp(0., 1.)).clamp(0., 1.) * 255.).round() as u8;
        Self {
            r: byte(rgb[0]),
            g: byte(rgb[1]),
            b: byte(rgb[2]),
        }
    }

    /// The colour for GPUI, opaque.
    pub fn to_hsla(self) -> Hsla {
        Rgba {
            r: f32::from(self.r) / 255.,
            g: f32::from(self.g) / 255.,
            b: f32::from(self.b) / 255.,
            a: 1.,
        }
        .into()
    }
}

impl From<Srgb> for Hsla {
    fn from(color: Srgb) -> Self {
        color.to_hsla()
    }
}

impl fmt::Display for Srgb {
    /// `#rrggbb`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// A colour in OKLCH: lightness 0 to 1, chroma (0 is grey, sRGB tops out near 0.32),
/// hue in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

impl Oklch {
    pub const fn new(l: f64, c: f64, h: f64) -> Self {
        Self { l, c, h }
    }

    /// `[L, a, b]`.
    pub fn oklab(self) -> [f64; 3] {
        let (sin, cos) = self.h.to_radians().sin_cos();
        [self.l, self.c * cos, self.c * sin]
    }

    /// The colour in sRGB, mapped into gamut first (see [`gamut_map`]).
    pub fn to_srgb(self) -> Srgb {
        Srgb::from_linear(gamut_map(self))
    }
}

impl From<Srgb> for Oklch {
    fn from(color: Srgb) -> Self {
        let [l, a, b] = color.oklab();
        Self {
            l,
            c: a.hypot(b),
            h: b.atan2(a).to_degrees().rem_euclid(360.),
        }
    }
}

pub(crate) fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    }
}

#[allow(clippy::excessive_precision)]
pub(crate) fn oklab_to_linear([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let (l, m, s) = (l_.powi(3), m_.powi(3), s_.powi(3));
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

#[allow(clippy::excessive_precision)]
pub(crate) fn linear_to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
    let (l_, m_, s_) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_255_3 * l_ + 0.793_617_785_0 * m_ - 0.004_072_046_8 * s_,
        1.977_998_495_1 * l_ - 2.428_592_205_0 * m_ + 0.450_593_709_9 * s_,
        0.025_904_037_1 * l_ + 0.782_771_766_2 * m_ - 0.808_675_766_0 * s_,
    ]
}

fn in_gamut(rgb: [f64; 3]) -> bool {
    const EPS: f64 = 1e-6;
    rgb.iter().all(|v| (-EPS..=1. + EPS).contains(v))
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// CSS Color 4 gamut mapping into sRGB, in linear light: lightness at or past the ends
/// is white or black; otherwise chroma drops (bisection, hue and lightness kept) until
/// the colour fits, or until clipping it moves it less than a just-noticeable 0.02 in
/// OKLab.
pub fn gamut_map(color: Oklch) -> [f64; 3] {
    if color.l >= 1. {
        return [1.; 3];
    }
    if color.l <= 0. {
        return [0.; 3];
    }
    let at = |c: f64| oklab_to_linear(Oklch { c, ..color }.oklab());
    let rgb = at(color.c);
    if in_gamut(rgb) {
        return rgb;
    }
    let (mut lo, mut hi) = (0., color.c);
    while hi - lo > 1e-4 {
        let mid = (lo + hi) / 2.;
        let candidate = at(mid);
        if in_gamut(candidate) {
            lo = mid;
        } else {
            let clipped = candidate.map(|v| v.clamp(0., 1.));
            if distance(linear_to_oklab(candidate), linear_to_oklab(clipped)) < 0.02 {
                return clipped;
            }
            hi = mid;
        }
    }
    at(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_round_trips_through_oklch() {
        for hex in [
            0x000000, 0xffffff, 0x141110, 0xe9a23b, 0x006c52, 0xa996ff, 0x0000ff,
        ] {
            let color = Srgb::hex(hex);
            assert_eq!(Oklch::from(color).to_srgb(), color, "{color}");
        }
    }

    #[test]
    fn known_oklch_values() {
        // White is L 1; pure sRGB blue is L 0.452, C 0.313, h 264.05 (Ottosson).
        let white = Oklch::from(Srgb::WHITE);
        assert!((white.l - 1.).abs() < 1e-4 && white.c < 1e-4, "{white:?}");
        let blue = Oklch::from(Srgb::hex(0x0000ff));
        assert!((blue.l - 0.452).abs() < 1e-3, "{blue:?}");
        assert!((blue.c - 0.313).abs() < 1e-3, "{blue:?}");
        assert!((blue.h - 264.05).abs() < 0.1, "{blue:?}");
    }

    #[test]
    fn gamut_mapping_stays_in_srgb_at_constant_lightness() {
        for li in 0..=40 {
            for ci in 0..=8 {
                for hi in 0..36 {
                    let wanted = Oklch::new(
                        f64::from(li) / 40.,
                        f64::from(ci) * 0.05,
                        f64::from(hi) * 10.,
                    );
                    let rgb = gamut_map(wanted);
                    assert!(
                        rgb.iter().all(|v| (-1e-6..=1. + 1e-6).contains(v)),
                        "{wanted:?} -> {rgb:?}"
                    );
                    if wanted.l <= 0. || wanted.l >= 1. {
                        continue;
                    }
                    // Within a just-noticeable difference of the wanted lightness and
                    // hue at some chroma no higher than wanted: the clip shortcut may
                    // turn the hue of a near-black, never visibly.
                    let [l, a, b] = linear_to_oklab(rgb);
                    let (sin, cos) = wanted.h.to_radians().sin_cos();
                    let along = (a * cos + b * sin).max(0.);
                    let off = ((l - wanted.l).powi(2)
                        + (a - along * cos).powi(2)
                        + (b - along * sin).powi(2))
                    .sqrt();
                    assert!(off < 0.021, "{wanted:?} -> {l} {a} {b}, {off} off");
                    assert!(along <= wanted.c + 1e-3, "{wanted:?} -> C {along}");
                }
            }
        }
    }

    #[test]
    fn display_is_css_hex() {
        assert_eq!(Srgb::hex(0x0a0b0c).to_string(), "#0a0b0c");
    }
}
