use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, SharedString, div, px};
use crate::{space, tokens};

/// What a status line means: its colour is the message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Muted,
    Success,
    Warning,
    Destructive,
}

/// One line of status text (body, toned).
pub fn status_text(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    let color = match tone {
        Tone::Muted => c.muted_foreground,
        Tone::Success => c.success,
        Tone::Warning => c.warning,
        Tone::Destructive => c.destructive,
    };
    div().type_body().text_color(color).child(text.into())
}

/// Nothing here yet, said to the user: an invitation, not an error. (The Svelte
/// `Placeholder`.) For a spot in a screen that is not built yet, see [`placeholder`].
pub fn empty_state(title: impl Into<SharedString>, body: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(space::S4)
        .p(space::S48)
        .child(
            div()
                .type_heading()
                .text_color(c.foreground)
                .child(title.into()),
        )
        .child(
            div()
                .type_body()
                .text_color(c.muted_foreground)
                .child(body.into()),
        )
}

/// Development only: marks where a part of a screen will go, and what it will be.
/// Dashed and tinted, so it is never mistaken for finished UI; size it like the part it
/// stands in for. It does not exist in release builds, so a release with one left in
/// does not compile.
#[cfg(debug_assertions)]
pub fn placeholder(what: impl Into<SharedString>, cx: &App) -> Div {
    let t = tokens(cx);
    let c = t.color;
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(space::S2)
        .min_h(px(64.))
        .p(space::S12)
        .rounded(t.radius_surface)
        .border_1()
        .border_dashed()
        .border_color(c.warning)
        .bg(crate::color::with_alpha(c.warning, 0.08))
        .child(
            div()
                .type_caption()
                .medium()
                .text_color(c.warning)
                .child("PLACEHOLDER"),
        )
        .child(
            div()
                .type_body()
                .text_color(c.muted_foreground)
                .child(what.into()),
        )
}
