//! Contrast as WCAG 2.2 measures it, on the final 8-bit colours.
//!
//! APCA (the WCAG 3 draft's measure) reads dark pairs better, but its licence is not
//! cleared for shipping: it exists here only under `cfg(test)`, where the tests use it
//! to check the palette's design aims. The generator itself solves with WCAG alone.

use super::oklch::Srgb;

/// WCAG 2.2 relative luminance, 0 (black) to 1 (white).
pub fn relative_luminance(color: Srgb) -> f64 {
    let [r, g, b] = color.linear();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The WCAG 2.2 contrast ratio, 1 to 21, symmetric in its arguments.
pub fn contrast_ratio(a: Srgb, b: Srgb) -> f64 {
    let (ya, yb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if ya >= yb { (ya, yb) } else { (yb, ya) };
    (hi + 0.05) / (lo + 0.05)
}

/// APCA 0.0.98G-4g lightness contrast `Lc` of `text` on `background`: positive for dark
/// text on a light background, negative for light on dark. Tests only (see the module).
#[cfg(test)]
pub(crate) fn apca(text: Srgb, background: Srgb) -> f64 {
    fn y(color: Srgb) -> f64 {
        let channel = |v: u8| (f64::from(v) / 255.).powf(2.4);
        let y = 0.212_672_9 * channel(color.r)
            + 0.715_152_2 * channel(color.g)
            + 0.072_175 * channel(color.b);
        if y < 0.022 {
            y + (0.022 - y).powf(1.414)
        } else {
            y
        }
    }
    let (yt, yb) = (y(text), y(background));
    if (yb - yt).abs() < 0.0005 {
        return 0.;
    }
    let out = if yb > yt {
        let s = (yb.powf(0.56) - yt.powf(0.57)) * 1.14;
        if s < 0.1 { 0. } else { s - 0.027 }
    } else {
        let s = (yb.powf(0.65) - yt.powf(0.62)) * 1.14;
        if s > -0.1 { 0. } else { s + 0.027 }
    };
    out * 100.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wcag_known_values() {
        assert!((contrast_ratio(Srgb::WHITE, Srgb::BLACK) - 21.).abs() < 1e-9);
        assert!((contrast_ratio(Srgb::BLACK, Srgb::BLACK) - 1.).abs() < 1e-9);
        // Grey on near-black: passes WCAG's 4.5, though it reads weakly (APCA below).
        let ratio = contrast_ratio(Srgb::hex(0x888888), Srgb::hex(0x121212));
        assert_eq!(format!("{ratio:.2}"), "5.28");
        assert_eq!(
            ratio,
            contrast_ratio(Srgb::hex(0x121212), Srgb::hex(0x888888))
        );
    }

    #[test]
    fn apca_known_values() {
        // The APCA reference values for 0.0.98G-4g.
        let grey_on_white = apca(Srgb::hex(0x888888), Srgb::WHITE);
        assert!((grey_on_white - 63.056).abs() < 0.01, "{grey_on_white}");
        let white_on_grey = apca(Srgb::WHITE, Srgb::hex(0x888888));
        assert!((white_on_grey + 68.541).abs() < 0.01, "{white_on_grey}");
        // The pair WCAG overrates: 5.28:1 but only about Lc 38.
        let dark = apca(Srgb::hex(0x888888), Srgb::hex(0x121212));
        assert!((-40.0..-36.).contains(&dark), "{dark}");
    }
}
