//! Showing data: facts, counted sections, label/value rows, badges.
//!
//! These exist so a view never strings facts together with separators
//! ("AP 2,542 · Rank 63 · Commander"): every fact gets its own place, labelled. The
//! workspace's `cargo xtask tropes` check refuses separator characters in UI strings
//! and points here.

use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, SharedString, Window, div, px};
use crate::tokens;

/// A small pill: a status ("Commander") or a count beside a heading.
pub fn badge(text: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex_none()
        .px(px(8.))
        .py(px(1.))
        .rounded_full()
        .bg(c.muted)
        .text_color(c.muted_foreground)
        .type_xs()
        .medium()
        .child(text.into())
}

/// A section's heading inside a card (`text-xs`, uppercase, muted), with its count in
/// a badge rather than in the title.
pub fn section_header(
    title: impl Into<SharedString>,
    count: Option<SharedString>,
    cx: &App,
) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .type_xs()
                .medium()
                .text_color(c.muted_foreground)
                .child(title.into().to_uppercase()),
        )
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

/// A row of facts, each its label (small, muted) above its value; wraps when narrow.
pub fn facts(items: impl IntoIterator<Item = Fact>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(32.))
        .gap_y(px(8.))
        .children(items.into_iter().map(|fact| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .type_xs()
                        .text_color(c.muted_foreground)
                        .child(fact.label),
                )
                .child(div().type_sm().medium().child(fact.value))
        }))
}

/// A label and its value on one line, the value right-aligned; an optional detail
/// (muted) sits before the value, for a second number that belongs to it.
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
        let c = tokens(cx).color;
        div()
            .flex()
            .items_baseline()
            .gap(px(12.))
            .py(px(4.))
            .type_sm()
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
                    .type_xs()
                    .text_color(c.muted_foreground)
                    .child(detail)
            }))
            .child(div().flex_none().medium().child(self.value))
    }
}
