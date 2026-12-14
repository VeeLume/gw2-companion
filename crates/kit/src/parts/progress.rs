//! Showing that something is on its way, without saying "Loading…".
//!
//! - [`Spinner`]: an action is running (in a button via `Button::loading`, or alone).
//! - [`loading`]: a pane waits and its shape is unknown.
//! - [`skeleton_facts`], [`skeleton_rows`]: content waits and its shape is known; the
//!   skeleton has the same layout as the parts that replace it, so nothing jumps.
//!
//! Animations stop when the system asks for reduced motion (GPUI's `reduce_motion`).

use std::time::Duration;

use crate::gpui::assets::IconName;
use crate::gpui::component::skeleton::Skeleton;
use crate::gpui::prelude::*;
use crate::gpui::{
    Animation, AnimationExt as _, App, Div, Hsla, Pixels, Transformation, Window, div, ease_in_out,
    percentage, px, svg,
};
use crate::tokens;

/// A turning loader icon, 16 px in the current text colour unless set.
#[derive(IntoElement)]
pub struct Spinner {
    size: Pixels,
    color: Option<Hsla>,
}

pub fn spinner() -> Spinner {
    Spinner {
        size: px(16.),
        color: None,
    }
}

impl Spinner {
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        svg()
            .path(IconName::LoaderCircle.path())
            .size(self.size)
            .flex_none()
            .text_color(color)
            .with_animation(
                "spinner",
                Animation::new(Duration::from_millis(900))
                    .repeat()
                    .with_easing(ease_in_out),
                |svg, delta| {
                    svg.with_transformation(Transformation::rotate(percentage(delta.clamp(0., 1.))))
                },
            )
    }
}

/// A pane that waits for something of unknown shape: a spinner, centred.
pub fn loading(cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .child(spinner().size(px(20.)).color(c.muted_foreground))
}

/// One skeleton bar, `width` wide and `height` tall.
pub fn skeleton(width: Pixels, height: Pixels) -> Skeleton {
    Skeleton::new().w(width).h(height).rounded(px(4.))
}

/// The shape of [`super::facts`] while it loads: `count` label-over-value pairs.
pub fn skeleton_facts(count: usize) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(32.))
        .gap_y(px(8.))
        .children((0..count).map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .py(px(2.))
                .child(skeleton(px(72.), px(10.)))
                .child(skeleton(px(48.), px(14.)))
        }))
}

/// The shape of a column of [`super::DataRow`]s while it loads.
pub fn skeleton_rows(count: usize) -> Div {
    div().flex().flex_col().children((0..count).map(|i| {
        // Varied label widths, so the column reads as text rather than as stripes.
        let label = [140., 104., 168., 120.][i % 4];
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(28.))
            .child(skeleton(px(label), px(12.)))
            .child(skeleton(px(48.), px(12.)))
    }))
}
