use std::rc::Rc;

use super::{AnyIcon, Handler, TypeScale as _, icon};
use crate::gpui::prelude::*;
use crate::gpui::{Action, AnyElement, App, SharedString, Window, div, px};
use crate::icons::IconSize;
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer, part_focus};
use crate::{space, tokens};

/// One destination: an id the app routes on, a label and an icon (a kit
/// [`crate::icons::Icon`] or a Lucide `IconName`); the selected item draws its fill twin.
/// A page can have sub pages, which [`super::Sidebar`] nests under it (the old
/// [`NavRail`] draws top-level items only).
#[derive(Clone, Debug, PartialEq)]
pub struct NavItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: AnyIcon,
    pub sub_pages: Vec<NavItem>,
    /// The action whose shortcut goes to this page, for its tooltip.
    pub shortcut: Option<NavShortcut>,
}

/// The action an app binds to go to a page ([`NavItem::shortcut`]): the sidebar names
/// its keys (from the registry) in the item's tooltip. The app binds and handles it.
pub struct NavShortcut(Box<dyn Action>);

impl NavShortcut {
    pub fn action(&self) -> &dyn Action {
        self.0.as_ref()
    }
}

impl Clone for NavShortcut {
    fn clone(&self) -> Self {
        Self(self.0.boxed_clone())
    }
}

impl PartialEq for NavShortcut {
    fn eq(&self, other: &Self) -> bool {
        self.0.partial_eq(other.0.as_ref())
    }
}

impl std::fmt::Debug for NavShortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NavShortcut").field(&self.0.name()).finish()
    }
}

impl NavItem {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: impl Into<AnyIcon>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            sub_pages: Vec::new(),
            shortcut: None,
        }
    }

    /// The pages under this one.
    pub fn sub_pages(mut self, sub_pages: Vec<NavItem>) -> Self {
        self.sub_pages = sub_pages;
        self
    }

    /// The action whose shortcut goes to this page (the app binds it and navigates):
    /// the collapsed sidebar's tooltip shows its keys.
    pub fn shortcut(mut self, action: impl Action) -> Self {
        self.shortcut = Some(NavShortcut(Box::new(action)));
        self
    }
}

/// The Svelte kit's `NavRail`: icons only at 80 px, labels at 224 px; the app's
/// destinations on top, its footer block (settings, account) at the bottom below a
/// divider. Settled, not configurable: both donors arrived at that arrangement.
#[derive(IntoElement)]
pub struct NavRail {
    items: Vec<NavItem>,
    footer: Vec<NavItem>,
    active: Option<SharedString>,
    show_labels: bool,
    header: Option<AnyElement>,
    on_select: Option<Handler<SharedString>>,
}

impl NavRail {
    pub fn new(items: Vec<NavItem>) -> Self {
        Self {
            items,
            footer: Vec::new(),
            active: None,
            show_labels: false,
            header: None,
            on_select: None,
        }
    }
    pub fn footer(mut self, footer: Vec<NavItem>) -> Self {
        self.footer = footer;
        self
    }
    pub fn active(mut self, id: impl Into<SharedString>) -> Self {
        self.active = Some(id.into());
        self
    }
    pub fn show_labels(mut self, show: bool) -> Self {
        self.show_labels = show;
        self
    }
    /// The brand row above the items (an app's wordmark, say). Only drawn with labels.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }
    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

/// One of the rail's rows: a Tab stop, Enter or Space selects it, keyboard focus shows
/// the kit's focus ring.
fn rail_row(
    item: NavItem,
    active: bool,
    labels: bool,
    on_select: Option<Handler<SharedString>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let element_id = SharedString::from(format!("nav-{}", item.id));
    let focus = part_focus(element_id.clone(), window, cx);
    let ring = focus_visible(&focus, window, cx);
    let t = tokens(cx);
    let c = t.color;
    let id = item.id.clone();
    div()
        .id(element_id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::S12)
        .h(t.metrics.nav_item)
        .px(space::S12)
        .rounded(t.radius_control)
        .type_label()
        .cursor_pointer()
        .track_focus(&focus)
        .tab_index(0)
        .on_mouse_down(crate::gpui::MouseButton::Left, |_, window, cx| {
            note_pointer(window, cx);
        })
        .focus_ring(ring, t.radius_control, cx)
        .when(labels, |el| el.w_full())
        .when(!labels, |el| el.justify_center())
        .when(active, |el| el.bg(c.accent).text_color(c.accent_foreground))
        .when(!active, |el| {
            el.text_color(c.muted_foreground)
                .hover(move |s| s.bg(c.accent))
        })
        .when_some(on_select, move |el, f| {
            el.on_click(move |_, window, cx| f(&id, window, cx))
        })
        .child(
            icon(item.icon)
                .size(IconSize::Control)
                .when(active, |icon| icon.fill()),
        )
        .when(labels, |el| el.child(div().truncate().child(item.label)))
        .into_any_element()
}

impl RenderOnce for NavRail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let labels = self.show_labels;
        let active = self.active.clone();
        let on_select = self.on_select;
        let rows = |items: Vec<NavItem>, window: &mut Window, cx: &mut App| {
            let mut rows = Vec::new();
            for item in items {
                let is_active = active.as_ref() == Some(&item.id);
                rows.push(rail_row(
                    item,
                    is_active,
                    labels,
                    on_select.clone(),
                    window,
                    cx,
                ));
            }
            rows
        };
        let footer = rows(self.footer, window, cx);
        let items = rows(self.items, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .py(space::S12)
            .border_r_1()
            .border_color(c.border)
            .bg(c.background)
            .map(|el| {
                if labels {
                    el.w(px(224.)).px(space::S12)
                } else {
                    el.w(px(80.)).px(space::S8).items_center()
                }
            })
            .when_some(self.header.filter(|_| labels), |el, header| {
                el.child(
                    div()
                        .mb(space::S8)
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(space::S4)
                        .child(header),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(space::S4)
                    .when(labels, |el| el.w_full())
                    .when(!labels, |el| el.items_center())
                    .children(items),
            )
            .when(!footer.is_empty(), |el| {
                el.child(
                    div()
                        .mt(space::S8)
                        .pt(space::S8)
                        .border_t_1()
                        .border_color(c.border)
                        .flex()
                        .flex_col()
                        .gap(space::S4)
                        .when(labels, |el| el.w_full())
                        .when(!labels, |el| el.items_center().w(px(44.)))
                        .children(footer),
                )
            })
    }
}
