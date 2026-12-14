use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, Div, ElementId, SharedString, Stateful, div, px};
use crate::tokens;

/// The Svelte kit's `Bar`: 56 px, bottom border, 12 px inset. Lists and detail pages
/// both sit under one, so nothing shifts on navigation.
pub fn bar(cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(56.))
        .px(px(12.))
        .border_b_1()
        .border_color(c.border)
        .bg(c.background)
}

/// `DetailHeader` on a desktop list-detail screen: the 36 px leading spacer (where a
/// back button sits at narrow widths), the title, then the actions.
pub fn detail_header(title: impl Into<SharedString>, actions: Option<AnyElement>, cx: &App) -> Div {
    bar(cx)
        .child(div().size(px(36.)).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .type_base()
                .semibold()
                .child(title.into()),
        )
        .children(actions)
}

/// A scrolling column that fills its parent.
pub fn scroll_area(id: impl Into<ElementId>) -> Stateful<Div> {
    div().id(id).size_full().min_h_0().overflow_y_scroll()
}

/// A page column: centred, `max-w-3xl`, density padding, density gap between blocks.
pub fn page(cx: &App) -> Div {
    let m = tokens(cx).metrics;
    div()
        .w_full()
        .max_w(px(768.))
        .mx_auto()
        .p(m.padding)
        .flex()
        .flex_col()
        .gap(px(16.))
}

/// The page title (`text-2xl font-semibold`).
pub fn page_heading(title: impl Into<SharedString>) -> Div {
    div().type_2xl().semibold().child(title.into())
}

/// A card: `rounded-lg border bg-card`, density padding.
pub fn card(cx: &App) -> Div {
    let t = tokens(cx);
    div()
        .rounded(t.radius_lg)
        .border_1()
        .border_color(t.color.border)
        .bg(t.color.card)
        .text_color(t.color.card_foreground)
        .p(t.metrics.padding)
}
