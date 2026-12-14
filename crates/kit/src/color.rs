//! Colour helpers GPUI does not ship.

use gpui_kit::{Hsla, Rgba};

/// The colour with its alpha replaced: CSS `oklch(... / 12%)`, `ring/40`.
pub fn with_alpha(color: Hsla, alpha: f32) -> Hsla {
    Hsla {
        a: alpha.clamp(0., 1.),
        ..color
    }
}

/// `color-mix(in srgb, b t, a)`.
///
/// `Hsla::blend` looks similar but layers one colour over another by alpha, which is
/// a different operation.
pub fn mix_srgb(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0., 1.);
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    }
    .into()
}
