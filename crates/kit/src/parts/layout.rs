//! Page layout: bars, page columns by kind, cards and sections.
//!
//! # One surface layer
//!
//! A page's content sits on its ground: the window's, or the layer the app frame
//! gives the page. On it go headings, facts, lists and tables directly, grouped into
//! sections ([`section`]) that are told apart by space and a heading, never by a box.
//! A [`card`] is the one surface above the ground: it groups one unit the user takes
//! in as a whole (a dashboard widget, a figure with its chart, a group of settings)
//! and is drawn one step up (the raised role) with a quiet outline. Cards never
//! nest: inside a card, group with space and section headers. A table or a list
//! inside a section or a card has no frame of its own; its header row and dividers
//! are enough. Overlays (menus, popovers, dialogs) float above everything on the
//! overlay role with a shadow.
//!
//! # Headers
//!
//! Every bar (the title bar, a page's header with its actions, a toolbar, the header
//! over a list or a detail) takes its height, inset and gap from one set,
//! [`crate::metrics::Header`] (`tokens(cx).metrics.header`), so bars stacked at the
//! top of a page keep one rhythm; section headers take theirs from the same set.
//!
//! A list page has no header row of its own: its name is the breadcrumb's last
//! crumb, and one bar over the list holds the search, the main action and a menu,
//! the record's pane beside it ([`super::ListPage`]). A page header with a toolbar
//! under it is for the other pages.
//!
//! # Page width by kind
//!
//! [`PageWidth`]: data pages fill the width; form and reading pages keep a readable
//! width at the start edge, next to the navigation, as Windows Settings does; only a
//! single small thing (an empty or failed page) is centred. The side padding is the
//! density's, never a share of the width.

use super::TypeScale as _;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Div, ElementId, Pixels, SharedString, Stateful, Window, div, px,
};
use crate::tokens;

/// A header row: the density's bar height ([`crate::metrics::Header::bar`]), its
/// content inset by the page padding, a control centred with even space above and
/// below, a divider under it. A page's header (its title and actions), the header
/// over a list and a detail's header are bars, so nothing shifts on navigation.
///
/// The divider comes on top of the bar's height: a control keeps whole, even pixels
/// above and below it (a divider inside the height would leave an odd room, and the
/// control half a pixel off, which rounds to one more pixel below than above).
/// How far a bar's end moves into its inset when it ends in a ghost icon button
/// (More, Close): the glyph, not the button's empty box, sits on the inset line, as
/// the text at the bar's start does. Half the room between the control and its glyph.
pub fn end_icon_pull(cx: &App) -> crate::gpui::Pixels {
    let t = tokens(cx);
    (t.metrics.control - crate::icons::IconSize::Control.px(t.density)) / 2.
}

pub fn bar(cx: &App) -> Div {
    let t = tokens(cx);
    let h = t.metrics.header;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(h.gap)
        .h(h.bar + px(1.))
        .px(h.inset)
        .border_b_1()
        .border_color(t.color.role.divider)
}

/// A toolbar under a page's header: the same bar ([`bar`]), for a search field, its
/// filters and the sort; a second header row keeps the first one's rhythm. On a
/// narrow window what it holds may wrap: it then grows, keeping the bar's room
/// above and below.
pub fn toolbar(cx: &App) -> Div {
    let t = tokens(cx);
    let h = t.metrics.header;
    bar(cx)
        .h_auto()
        .min_h(h.bar + px(1.))
        .py(((h.bar - t.metrics.control) / 2.).max(px(0.)))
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

/// How wide a page's column is, by what the page holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PageWidth {
    /// Tables, lists with a detail, dashboards: the whole width, the dashboard adding
    /// columns as it grows.
    Fill,
    /// Forms, settings, a profile, long text: at most [`READABLE_WIDTH`], at the start
    /// edge next to the navigation.
    #[default]
    Readable,
    /// A single small thing, an empty or a failed page: at most [`CENTRED_WIDTH`],
    /// centred.
    Centred,
}

/// The widest a form or reading page's column gets.
pub const READABLE_WIDTH: Pixels = px(768.);
/// The widest a centred page's column gets.
pub const CENTRED_WIDTH: Pixels = px(480.);

impl PageWidth {
    /// The most the column takes, if anything holds it back.
    pub fn max(self) -> Option<Pixels> {
        match self {
            Self::Fill => None,
            Self::Readable => Some(READABLE_WIDTH),
            Self::Centred => Some(CENTRED_WIDTH),
        }
    }

    /// Whether the column sits in the middle (else at the start edge).
    pub fn centred(self) -> bool {
        self == Self::Centred
    }
}

/// A page column of `width`'s kind: the density's padding on every side, the
/// density's gap between blocks.
pub fn page_of(width: PageWidth, cx: &App) -> Div {
    let m = tokens(cx).metrics;
    div()
        .w_full()
        .when_some(width.max(), |el, max| el.max_w(max))
        .when(width.centred(), |el| el.mx_auto())
        .p(m.padding)
        .flex()
        .flex_col()
        .gap(m.gap)
}

/// A form or reading page's column ([`PageWidth::Readable`]): at the start edge, at
/// most 768 px wide. A data page takes [`page_of`] with [`PageWidth::Fill`].
pub fn page(cx: &App) -> Div {
    page_of(PageWidth::Readable, cx)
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

/// A card: the one surface above a page's ground (the raised role), rounded like a
/// surface, a quiet outline, density padding. It groups one unit; cards never nest
/// (see the module's rule).
pub fn card(cx: &App) -> Div {
    let t = tokens(cx);
    let role = t.color.role;
    div()
        .rounded(t.radius_surface)
        .border_1()
        .border_color(role.divider)
        .bg(role.raised)
        .text_color(role.text)
        .p(t.metrics.padding)
}

/// A section of a page or a card: its header ([`super::section_header`], or any
/// header row), then its content; the space before it parts it from what came
/// before ([`crate::metrics::Header::section_space`], counting the column's gap), the
/// header sits close to its content ([`crate::metrics::Header::section_gap`]). Its
/// content takes no frame: a table or a list in it is drawn on the ground.
pub fn section(header: impl IntoElement, cx: &App) -> Div {
    let m = tokens(cx).metrics;
    let h = m.header;
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(h.section_gap)
        .pt((h.section_space - m.gap).max(px(0.)))
        .child(header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, TestAppContext};

    #[test]
    fn data_pages_fill_and_reading_pages_keep_their_width_at_the_start() {
        assert_eq!(PageWidth::Fill.max(), None);
        assert_eq!(PageWidth::Readable.max(), Some(READABLE_WIDTH));
        assert!(!PageWidth::Readable.centred(), "at the start edge");
        assert!(!PageWidth::Fill.centred());
        assert!(PageWidth::Centred.centred());
        assert!(CENTRED_WIDTH < READABLE_WIDTH);
        assert_eq!(PageWidth::default(), PageWidth::Readable);
    }

    /// A page drawn in a wide window: a data page fills it, a reading page keeps its
    /// width at the start edge, a centred one sits in the middle; each with the
    /// density's padding.
    #[gpui::test]
    fn page_width_by_kind(cx: &mut TestAppContext) {
        struct Pages(PageWidth);
        impl Render for Pages {
            fn render(
                &mut self,
                _: &mut Window,
                cx: &mut gpui::Context<'_, Self>,
            ) -> impl IntoElement {
                div().size_full().child(
                    page_of(self.0, cx)
                        .debug_selector(|| "page".into())
                        .child(div().h(px(20.))),
                )
            }
        }
        cx.update(crate::init);
        for (kind, left, width) in [
            (PageWidth::Fill, 0., 1600.),
            (PageWidth::Readable, 0., 768.),
            (PageWidth::Centred, 560., 480.),
        ] {
            let (_, vcx) = cx.add_window_view(move |_, _| Pages(kind));
            vcx.simulate_resize(gpui::size(px(1600.), px(600.)));
            vcx.update(|window, cx| window.draw(cx).clear(cx));
            let bounds = vcx.debug_bounds("page").expect("drawn");
            assert_eq!(f32::from(bounds.left()), left, "{kind:?}");
            assert_eq!(f32::from(bounds.size.width), width, "{kind:?}");
        }
    }

    /// An icon button in a bar sits exactly in the middle: whole, equal pixels above
    /// and below it (the divider under the bar comes on top), at either density; and
    /// the bar's content starts at the page padding.
    #[gpui::test]
    fn a_control_in_a_bar_is_centred_exactly(cx: &mut TestAppContext) {
        use crate::parts::{Button, icon};
        use crate::{Appearance, Density};
        struct InBar;
        impl Render for InBar {
            fn render(
                &mut self,
                _: &mut Window,
                cx: &mut gpui::Context<'_, Self>,
            ) -> impl IntoElement {
                div().size_full().child(
                    bar(cx)
                        .debug_selector(|| "bar".into())
                        .child(div().type_heading().child("Order 1050"))
                        .child(div().flex_1())
                        .child(
                            div().debug_selector(|| "button".into()).child(
                                Button::icon_only("close", icon(crate::icons::Icon::Close))
                                    .on_click(|_, _, _| {}),
                            ),
                        ),
                )
            }
        }
        cx.update(crate::init);
        for density in [Density::Compact, Density::Comfortable] {
            cx.update(|cx| {
                let appearance = Appearance {
                    density,
                    ..Appearance::default()
                };
                crate::theme::apply(appearance, None, cx);
            });
            let (_, vcx) = cx.add_window_view(|_, _| InBar);
            vcx.simulate_resize(gpui::size(px(800.), px(300.)));
            vcx.update(|window, cx| window.draw(cx).clear(cx));
            let (bar, button) = (
                vcx.debug_bounds("bar").expect("drawn"),
                vcx.debug_bounds("button").expect("drawn"),
            );
            let m = vcx.update(|_, cx| tokens(cx).metrics);
            let above = button.top() - bar.top();
            let below = bar.bottom() - px(1.) - button.bottom();
            assert_eq!(above, below, "{density:?}: {bar:?} {button:?}");
            assert_eq!(f32::from(above).fract(), 0., "whole pixels");
            assert_eq!(bar.size.height, m.header.bar + px(1.));
            assert_eq!(bar.right() - button.right(), m.header.inset);
        }
    }
}
