//! Showing that something is on its way, without saying "Loading…".
//!
//! - [`Spinner`]: an action is running (in a button via `Button::loading`, or alone).
//! - [`loading`]: a pane waits and its shape is unknown.
//! - [`skeleton_facts`], [`skeleton_rows`]: content waits and its shape is known; the
//!   skeleton has the same layout as the parts that replace it, so nothing jumps. Each
//!   data part has its own (`ListRow::skeleton`, `AlignedRows::loading`, a loading
//!   `Table`, `Tile::skeleton`), built from [`skeleton_text`] and [`skeleton_caption`]:
//!   a bar inside a line box of the text it stands for, so a line keeps its height.
//!
//! Animations stop when Windows' Animation effects are off: the kit sets GPUI's
//! `reduce_motion` from it (see [`crate::motion`]).

use std::time::Duration;

use super::TypeScale as _;
use crate::gpui::component::skeleton::Skeleton;
use crate::gpui::prelude::*;
use crate::gpui::{
    Animation, AnimationExt as _, App, Div, Hsla, Pixels, Transformation, Window, div, ease_in_out,
    percentage, px, rems, svg,
};
use crate::icons::{Icon, IconSize, IconWeight};
use crate::{radius, space, tokens};

/// A turning loader icon ([`Icon::Loading`]), 16 px in the current text colour unless
/// set.
#[derive(IntoElement)]
pub struct Spinner {
    size: IconSize,
    color: Option<Hsla>,
}

pub fn spinner() -> Spinner {
    Spinner {
        size: IconSize::Text,
        color: None,
    }
}

impl Spinner {
    /// An [`IconSize`], or exact pixels.
    pub fn size(mut self, size: impl Into<IconSize>) -> Self {
        self.size = size.into();
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        svg()
            .path(Icon::Loading.path(IconWeight::Regular))
            .size(self.size.px(tokens(cx).density))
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
        .p(space::S24)
        .child(spinner().size(px(20.)).color(c.muted_foreground))
}

/// One skeleton bar, `width` wide and `height` tall.
pub fn skeleton(width: Pixels, height: Pixels) -> Skeleton {
    Skeleton::new().w(width).h(height).rounded(radius::CONTROL)
}

/// A line of body text while it loads: a bar `width` wide in a body line box, as tall
/// as the text's capitals and figures, so the line keeps the height of the text that
/// replaces it.
pub fn skeleton_text(width: Pixels) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .type_body()
        .child("\u{200b}")
        .child(
            Skeleton::new()
                .w(width)
                .h(rems(0.72))
                .rounded(radius::CONTROL),
        )
}

/// A caption line while it loads: [`skeleton_text`] in a caption line box.
pub fn skeleton_caption(width: Pixels) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .type_caption()
        .child("\u{200b}")
        .child(
            Skeleton::new()
                .w(width)
                .h(rems(0.6))
                .rounded(radius::CONTROL),
        )
}

/// The shape of [`super::facts`] while it loads: `count` label-over-value pairs.
pub fn skeleton_facts(count: usize) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::S32)
        .gap_y(space::S8)
        .children((0..count).map(|_| {
            div()
                .flex()
                .flex_col()
                .child(skeleton_caption(px(72.)))
                .child(skeleton_text(px(48.)))
        }))
}

/// The shape of a column of [`super::DataRow`]s while it loads: rows of the same
/// (density's table row) height.
pub fn skeleton_rows(count: usize) -> impl IntoElement {
    SkeletonRows(count)
}

#[derive(IntoElement)]
struct SkeletonRows(usize);

impl RenderOnce for SkeletonRows {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let row = tokens(cx).metrics.table_row;
        div().flex().flex_col().children((0..self.0).map(|i| {
            // Varied label widths, so the column reads as text rather than as stripes.
            let label = [140., 104., 168., 120.][i % 4];
            div()
                .flex()
                .items_center()
                .justify_between()
                .h(row)
                .child(skeleton_text(px(label)))
                .child(skeleton_text(px(48.)))
        }))
    }
}
