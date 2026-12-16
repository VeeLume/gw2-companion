//! Showing data: facts, counted sections, label/value rows, badges.
//!
//! These exist so a view never strings facts together with separators
//! ("AP 2,542 · Rank 63 · Commander"): every fact gets its own place, labelled. The
//! workspace's `cargo xtask tropes` check refuses separator characters in UI strings
//! and points here.

use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, SharedString, Window, div};
use crate::{space, tokens};

/// A small pill: a status ("Commander") or a count beside a heading.
pub fn badge(text: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex_none()
        .px(space::S8)
        .py(space::S2)
        .rounded_full()
        .bg(c.muted)
        .text_color(c.muted_foreground)
        .type_caption()
        .medium()
        .child(text.into())
}

/// A section's heading inside a card (the label role, in sentence case), with its
/// count in a badge rather than in the title.
pub fn section_header(
    title: impl Into<SharedString>,
    count: Option<SharedString>,
    cx: &App,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(space::S8)
        .child(div().type_label().child(title.into()))
        .children(count.map(|count| badge(count, cx)))
}

/// One labelled value for [`facts`].
#[derive(Clone, Debug)]
pub struct Fact {
    pub label: SharedString,
    pub value: SharedString,
}

impl Fact {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

/// A row of facts, each its label (a caption, muted) above its value (tabular
/// figures); wraps when narrow.
pub fn facts(items: impl IntoIterator<Item = Fact>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::S32)
        .gap_y(space::S8)
        .children(items.into_iter().map(|fact| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .type_caption()
                        .text_color(c.muted_foreground)
                        .child(fact.label),
                )
                .child(div().type_figure().medium().child(fact.value))
        }))
}

/// A label and its value on one line, a table row high, the value right-aligned in
/// tabular figures; an optional detail (muted) sits before the value, for a second
/// number that belongs to it.
#[derive(IntoElement)]
pub struct DataRow {
    label: SharedString,
    value: SharedString,
    detail: Option<SharedString>,
}

impl DataRow {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl RenderOnce for DataRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let row = div()
            .flex()
            .flex_1()
            .items_baseline()
            .gap(space::S12)
            .type_body()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(c.muted_foreground)
                    .child(self.label),
            )
            .children(self.detail.map(|detail| {
                div()
                    .flex_none()
                    .type_caption()
                    .font_features(super::tabular_figures())
                    .text_color(c.muted_foreground)
                    .child(detail)
            }))
            .child(div().flex_none().type_figure().medium().child(self.value));
        // Centred in the row's height, the label and value keep a shared baseline.
        div()
            .flex()
            .items_center()
            .h(t.metrics.table_row)
            .child(row)
    }
}
