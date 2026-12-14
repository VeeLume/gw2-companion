use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, SharedString, div, px};
use crate::tokens;

/// What a status line means: its colour is the message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Muted,
    Success,
    Warning,
    Destructive,
}

/// One line of status text (`text-sm`, toned).
pub fn status_text(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    let color = match tone {
        Tone::Muted => c.muted_foreground,
        Tone::Success => c.success,
        Tone::Warning => c.warning,
        Tone::Destructive => c.destructive,
    };
    div().type_sm().text_color(color).child(text.into())
}

/// The pane-sized wait: a label in muted text, centred. (The Svelte `Loading`.)
pub fn loading(label: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(24.))
        .type_sm()
        .text_color(c.muted_foreground)
        .child(super::icon(crate::gpui::assets::IconName::LoaderCircle).size(px(16.)))
        .child(label.into())
}

/// Nothing chosen or built yet: an invitation, not an error. (The Svelte `Placeholder`.)
pub fn placeholder(title: impl Into<SharedString>, body: impl Into<SharedString>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .p(px(48.))
        .child(
            div()
                .type_base()
                .semibold()
                .text_color(c.foreground)
                .child(title.into()),
        )
        .child(
            div()
                .type_sm()
                .text_color(c.muted_foreground)
                .child(body.into()),
        )
}
