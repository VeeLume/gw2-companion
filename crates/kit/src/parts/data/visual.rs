//! Inline visuals: small charts that sit in a cell or a row beside the numbers they
//! show. Tones come from the roles ([`Tone::solid`] for marks, the sequential ramp for
//! heat); each fills the width it is given.

use crate::color::mix_srgb;
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, Hsla, PathBuilder, Pixels, canvas, div, point, px, relative};
use crate::{Tone, radius, tokens};

use super::Segment;

/// The height of a bar's track.
const BAR: Pixels = px(4.);
/// The height of a stacked bar.
const STACKED: Pixels = px(8.);
/// The height of a sparkline.
const SPARK: Pixels = px(16.);

/// A value against a maximum: a thin bar filling the width it is given, in `tone`'s
/// fill over a quiet track. Values past the maximum fill the track; nothing is drawn
/// for a maximum of zero or less.
pub fn value_bar(value: f64, max: f64, tone: Tone, cx: &App) -> Div {
    let c = tokens(cx).color;
    let fraction = if max > 0. && value.is_finite() {
        (value / max).clamp(0., 1.) as f32
    } else {
        0.
    };
    div()
        .w_full()
        .h(BAR)
        .flex_none()
        .rounded(radius::CONTROL)
        .bg(c.muted)
        .overflow_hidden()
        .child(div().h_full().w(relative(fraction)).bg(tone.solid(&c)))
}

/// Parts of a whole side by side, each as wide as its share, in its tone's fill and
/// split by a hairline of the surface. Parts of zero or less are left out.
pub fn stacked_bar(segments: &[Segment], cx: &App) -> Div {
    let c = tokens(cx).color;
    let total: f64 = segments.iter().map(|s| s.value.max(0.)).sum();
    div()
        .w_full()
        .h(STACKED)
        .flex_none()
        .flex()
        .gap(px(1.))
        .rounded(radius::CONTROL)
        .overflow_hidden()
        .bg(c.muted)
        .when(total > 0., |el| {
            el.children(segments.iter().filter(|s| s.value > 0.).map(|s| {
                div()
                    .h_full()
                    .flex_grow(1.)
                    .flex_basis(relative((s.value / total) as f32))
                    .bg(s.tone.solid(&c))
            }))
        })
}

/// A small line of recent values, oldest first, filling the width it is given; the
/// last value is marked with a dot. Fewer than two values draw nothing but the
/// baseline's room.
pub fn sparkline(values: Vec<f64>, tone: Tone, cx: &App) -> impl IntoElement {
    let color = tone.solid(&tokens(cx).color);
    let values: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if values.len() < 2 {
                return;
            }
            let (lo, hi) = values
                .iter()
                .fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            let span = if hi > lo { hi - lo } else { 1. };
            // Room for the stroke and the dot at the edges.
            let inset = px(2.);
            let width = bounds.size.width - inset * 2.;
            let height = bounds.size.height - inset * 2.;
            let at = |i: usize, v: f64| {
                let x = bounds.origin.x + inset + width * (i as f32 / (values.len() - 1) as f32);
                let y = bounds.origin.y + inset + height * (1. - ((v - lo) / span) as f32);
                point(x, y)
            };
            let mut line = PathBuilder::stroke(px(1.5));
            for (i, &v) in values.iter().enumerate() {
                if i == 0 {
                    line.move_to(at(i, v));
                } else {
                    line.line_to(at(i, v));
                }
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, color);
            }
            let last = at(values.len() - 1, values[values.len() - 1]);
            let mut dot = PathBuilder::fill();
            let r = px(2.);
            dot.move_to(point(last.x - r, last.y));
            dot.arc_to(point(r, r), px(0.), false, true, point(last.x + r, last.y));
            dot.arc_to(point(r, r), px(0.), false, true, point(last.x - r, last.y));
            dot.close();
            if let Ok(path) = dot.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w_full()
    .h(SPARK)
    .flex_none()
}

/// The background of a heat cell: the surface tinted toward the far end of the
/// sequential ramp by where `value` lies between `min` and `max`, light enough that
/// the cell's text stays readable.
pub fn heat(value: f64, min: f64, max: f64, cx: &App) -> Hsla {
    let c = tokens(cx).color;
    let t = if max > min && value.is_finite() {
        ((value - min) / (max - min)).clamp(0., 1.) as f32
    } else {
        0.
    };
    let ramp = c.role.sequential;
    // The ramp's step for the value, mixed into the surface: the hue says "more", the
    // mix keeps text on it readable.
    let step = ramp[((t * 4.).round() as usize).min(4)];
    mix_srgb(c.card, step, 0.15 + 0.35 * t)
}
