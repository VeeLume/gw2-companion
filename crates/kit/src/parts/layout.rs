use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, Div, ElementId, SharedString, Stateful, Window, div, px};
use crate::{space, tokens};

/// The Svelte kit's `Bar`: the density's title bar height (34 px compact, 40 px
/// comfortable), bottom border, 12 px inset. Lists and detail pages both sit under one,
/// so nothing shifts on navigation.
pub fn bar(cx: &App) -> Div {
    let t = tokens(cx);
    let c = t.color;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::S8)
        .h(t.metrics.title_bar)
        .px(space::S12)
        .border_b_1()
        .border_color(c.border)
        .bg(c.background)
}

/// `DetailHeader` on a desktop list-detail screen: the title at the bar's inset (no
/// room is kept for a Back button that is not there), then the actions. A record's
/// pane wants [`super::PaneHeader`], with its primary action, overflow menu and views.
pub fn detail_header(title: impl Into<SharedString>, actions: Option<AnyElement>, cx: &App) -> Div {
    bar(cx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .type_heading()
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
        .gap(m.gap)
}

/// The page title, in the title role (the app's display face, if it set one).
pub fn page_heading(title: impl Into<SharedString>) -> impl IntoElement {
    PageHeading(title.into())
}

#[derive(IntoElement)]
struct PageHeading(SharedString);

impl RenderOnce for PageHeading {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        div().type_title(cx).child(self.0)
    }
}

/// A card: rounded like a surface, bordered, density padding.
pub fn card(cx: &App) -> Div {
    let t = tokens(cx);
    div()
        .rounded(t.radius_surface)
        .border_1()
        .border_color(t.color.border)
        .bg(t.color.card)
        .text_color(t.color.card_foreground)
        .p(t.metrics.padding)
}
