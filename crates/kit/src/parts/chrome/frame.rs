use std::rc::Rc;

use super::{
    Backdrop, BottomBar, Breadcrumb, MoreSheet, RecordViews, Sidebar, TitleBar, bottom_bar_split,
};
use crate::Breakpoint;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, SharedString, Window, div, px,
};
use crate::keyboard::{Region, RegionExt as _};
use crate::parts::{Handler, NavItem, TypeScale as _};
use crate::tokens;

/// How a frame arranges its navigation at a breakpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavLayout {
    /// The sidebar, with labels unless collapsed.
    Sidebar { collapsed: bool },
    /// A phone's bottom bar.
    BottomBar,
}

impl NavLayout {
    /// Expanded windows show the sidebar as the user left it, medium ones collapse
    /// it to icons, phones have the bottom bar.
    pub fn at(breakpoint: Breakpoint, user_collapsed: bool) -> Self {
        match breakpoint {
            Breakpoint::Compact => Self::BottomBar,
            Breakpoint::Medium => Self::Sidebar { collapsed: true },
            Breakpoint::Expanded => Self::Sidebar {
                collapsed: user_collapsed,
            },
        }
    }
}

/// What the frame keeps between frames: the More sheet.
struct FrameState {
    more_open: bool,
    more_focus: FocusHandle,
}

/// A window's whole chrome around a page: the title bar (the app's title or a
/// breadcrumb, actions, the window controls), the sidebar (collapsed to icons on
/// medium windows) or on a phone the bottom bar with its More sheet, and the page on
/// a layer with a rounded corner. A record's views belong in its pane's header
/// ([`super::PaneHeader::views`]), never in the title bar.
///
/// The ground behind the title bar and sidebar is the palette's, or Mica (see
/// [`Backdrop`]). The layout follows the window's [`Breakpoint`] unless one is given.
#[derive(IntoElement)]
pub struct AppFrame {
    id: ElementId,
    breakpoint: Option<Breakpoint>,
    backdrop: Backdrop,
    live: bool,
    title: Option<AnyElement>,
    breadcrumb: Option<Breadcrumb>,
    search: Option<AnyElement>,
    views: Option<RecordViews>,
    trailing: Option<AnyElement>,
    bell: Option<AnyElement>,
    on_back: Option<Handler<ClickEvent>>,
    items: Vec<NavItem>,
    footer: Vec<NavItem>,
    selected: Option<SharedString>,
    expanded: Vec<SharedString>,
    collapsed: bool,
    on_select: Option<Handler<SharedString>>,
    on_expand: Option<Handler<SharedString>>,
    on_collapse: Option<Handler<bool>>,
    content: Option<AnyElement>,
}

impl AppFrame {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            breakpoint: None,
            backdrop: Backdrop::Ground,
            live: true,
            title: None,
            breadcrumb: None,
            search: None,
            views: None,
            trailing: None,
            bell: None,
            on_back: None,
            items: Vec::new(),
            footer: Vec::new(),
            selected: None,
            expanded: Vec::new(),
            collapsed: false,
            on_select: None,
            on_expand: None,
            on_collapse: None,
            content: None,
        }
    }

    /// Lay out for this breakpoint instead of the window's (a frame drawn inside
    /// another window, as in the gallery).
    pub fn breakpoint(mut self, breakpoint: Breakpoint) -> Self {
        self.breakpoint = Some(breakpoint);
        self
    }

    /// What shows behind the title bar and sidebar; the window must have been opened
    /// with the same ([`super::window_options`]).
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    /// Whether the title bar is the window's own (the default); see [`TitleBar::live`].
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    /// The title bar's leading slot when there is no breadcrumb: [`super::app_title`].
    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    /// Where you are; on a phone only its last crumb shows, still switching the record.
    pub fn breadcrumb(mut self, breadcrumb: Breadcrumb) -> Self {
        self.breadcrumb = Some(breadcrumb);
        self
    }

    /// A global search in the title bar's centre (across record kinds and commands),
    /// for an app that has one: its list pages then show their title and count in
    /// their bar instead of a search ([`super::ListPage::title`]). Not the default: a
    /// list page's search sits in the list's bar.
    pub fn search(mut self, search: impl IntoElement) -> Self {
        self.search = Some(search.into_any_element());
        self
    }

    /// The record's views in a row under the title bar, for a page that has no pane
    /// header to put them in. Prefer [`super::PaneHeader::views`]: under the record's
    /// title, in the pane they switch.
    pub fn views(mut self, views: RecordViews) -> Self {
        self.views = Some(views);
        self
    }

    /// Actions at the right of the title bar.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// The notification bell, before the window controls ([`TitleBar::bell`]).
    pub fn bell(mut self, bell: impl IntoElement) -> Self {
        self.bell = Some(bell.into_any_element());
        self
    }

    /// A Back button in the title bar: a detail shown alone
    /// ([`super::ListDetailState::detail_alone`]).
    pub fn on_back(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_back = Some(Rc::new(f));
        self
    }

    /// The app's pages ([`NavItem::sub_pages`] nest) and its footer group.
    pub fn nav(mut self, items: Vec<NavItem>, footer: Vec<NavItem>) -> Self {
        self.items = items;
        self.footer = footer;
        self
    }

    pub fn selected(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// See [`Sidebar::expanded`].
    pub fn expanded(mut self, ids: Vec<SharedString>) -> Self {
        self.expanded = ids;
        self
    }

    /// The user collapsed the sidebar (on expanded windows; medium ones always are).
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_expand(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_expand = Some(Rc::new(f));
        self
    }

    /// Lets the user collapse the sidebar on expanded windows (a toggle at its top).
    pub fn on_collapse(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_collapse = Some(Rc::new(f));
        self
    }

    /// The page.
    pub fn child(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
}

impl RenderOnce for AppFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let breakpoint = self.breakpoint.unwrap_or_else(|| Breakpoint::of(window));
        let layout = NavLayout::at(breakpoint, self.collapsed);
        let compact = layout == NavLayout::BottomBar;
        let state = window.with_element_namespace(self.id.clone(), |window| {
            window.use_keyed_state("frame", cx, |_, cx| FrameState {
                more_open: false,
                more_focus: cx.focus_handle(),
            })
        });
        let (more_open, more_focus) = {
            let s = state.read(cx);
            (s.more_open && compact, s.more_focus.clone())
        };

        let leading = match self.breadcrumb {
            Some(breadcrumb) => Some(breadcrumb.last_only(compact).into_any_element()),
            None => self.title,
        };
        let title_bar = TitleBar::new()
            .live(self.live)
            .when_some(leading, TitleBar::leading)
            .when_some(self.search, TitleBar::center)
            .when_some(self.trailing, TitleBar::trailing)
            .when_some(self.bell, TitleBar::bell)
            .when_some(self.on_back, |bar, f| {
                bar.on_back(move |e, w, cx| f(e, w, cx))
            });

        // Never in the title bar: a row under it, the page's own.
        let toolbar = self.views.map(|views| {
            let h = t.metrics.header;
            // A bar ([`crate::parts::bar`]): its height with the divider on top, the
            // first tab's label at the bar's inset.
            div()
                .id("frame-toolbar")
                .debug_selector(|| "frame-toolbar".into())
                .flex()
                .flex_none()
                .items_center()
                .gap(h.gap)
                .h(h.bar + px(1.))
                .pl(h.inset - super::views::TAB_INSET)
                .pr(h.inset)
                .border_b_1()
                .border_color(r.divider)
                .overflow_x_scroll()
                .child(views)
        });
        let page = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(r.layer)
            .border_t_1()
            .border_color(r.divider)
            .overflow_hidden()
            .when(!compact, |el| el.border_l_1().rounded_tl(t.radius_panel))
            .children(toolbar)
            .child(
                window
                    .with_element_namespace(self.id.clone(), |window| {
                        div()
                            .id("frame-main")
                            .region(Region::Main, window, cx)
                            .flex_1()
                            .min_h_0()
                    })
                    .children(self.content),
            );

        let shows_through = self.backdrop.shows_through(window, cx);
        // The page draws after the frame: its search registers itself again.
        crate::parts::search::forget_shown(window, cx);
        let root = div()
            .id(self.id)
            // Ctrl+F from the sidebar or the title bar: into the page's search.
            .on_action(|_: &crate::parts::search::FocusSearch, window, cx| {
                crate::parts::search::focus_shown(window, cx)
            })
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .type_root(cx)
            .text_color(r.text)
            .when(!shows_through, |el| el.bg(r.ground))
            .child(title_bar);

        match layout {
            NavLayout::Sidebar { collapsed } => {
                let sidebar = Sidebar::new(self.items)
                    .footer(self.footer)
                    .collapsed(collapsed)
                    .expanded(self.expanded)
                    .when_some(self.selected, Sidebar::selected)
                    .when_some(self.on_select, |s, f| {
                        s.on_select(move |id, w, cx| f(id, w, cx))
                    })
                    .when_some(self.on_expand, |s, f| {
                        s.on_expand(move |id, w, cx| f(id, w, cx))
                    })
                    .when_some(
                        self.on_collapse
                            .filter(|_| breakpoint == Breakpoint::Expanded),
                        |s, f| s.on_collapse(move |c, w, cx| f(c, w, cx)),
                    );
                root.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .child(
                            div()
                                .debug_selector(|| "frame-sidebar".into())
                                .h_full()
                                .child(sidebar),
                        )
                        .child(page),
                )
            }
            NavLayout::BottomBar => {
                let (_, more_items) = bottom_bar_split(&self.items, &self.footer);
                let open_more = {
                    let state = state.clone();
                    let focus = more_focus.clone();
                    move |_: &(), window: &mut Window, cx: &mut App| {
                        let open = !state.read(cx).more_open;
                        state.update(cx, |s, cx| {
                            s.more_open = open;
                            cx.notify();
                        });
                        if open {
                            focus.focus(window, cx);
                        }
                    }
                };
                let close_more = {
                    let state = state.clone();
                    move |_: &(), _: &mut Window, cx: &mut App| {
                        state.update(cx, |s, cx| {
                            s.more_open = false;
                            cx.notify();
                        });
                    }
                };
                let select_in_more = {
                    let state = state.clone();
                    let on_select = self.on_select.clone();
                    move |id: &SharedString, window: &mut Window, cx: &mut App| {
                        state.update(cx, |s, cx| {
                            s.more_open = false;
                            cx.notify();
                        });
                        if let Some(f) = &on_select {
                            f(id, window, cx);
                        }
                    }
                };
                let bar = BottomBar::new(self.items, self.footer)
                    .more_open(more_open)
                    .when_some(self.selected.clone(), BottomBar::selected)
                    .when_some(self.on_select, |b, f| {
                        b.on_select(move |id, w, cx| f(id, w, cx))
                    })
                    .on_more(open_more);
                root.child(page)
                    .child(
                        div()
                            .debug_selector(|| "frame-bottom-bar".into())
                            .child(bar),
                    )
                    .when(more_open, |el| {
                        el.child(
                            MoreSheet::new(more_items, &more_focus)
                                .when_some(self.selected, MoreSheet::selected)
                                .on_select(select_in_more)
                                .on_close(close_more),
                        )
                    })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, Context, Render, TestAppContext, VisualTestContext, px, size};
    use crate::icons::Icon;
    use crate::parts::{Crumb, CrumbItem, RecordView};

    #[test]
    fn the_nav_follows_the_breakpoint() {
        assert_eq!(
            NavLayout::at(Breakpoint::Compact, false),
            NavLayout::BottomBar
        );
        assert_eq!(
            NavLayout::at(Breakpoint::Medium, false),
            NavLayout::Sidebar { collapsed: true }
        );
        assert_eq!(
            NavLayout::at(Breakpoint::Expanded, false),
            NavLayout::Sidebar { collapsed: false }
        );
        assert_eq!(
            NavLayout::at(Breakpoint::Expanded, true),
            NavLayout::Sidebar { collapsed: true }
        );
    }

    struct Shell {
        views: Vec<RecordView>,
        selected: SharedString,
    }

    impl Render for Shell {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let orders: Vec<_> = (1040..1046)
                .map(|n| CrumbItem::new(format!("o-{n}"), format!("Order {n}")))
                .collect();
            AppFrame::new("frame")
                .live(false)
                .breadcrumb(Breadcrumb::new(
                    "crumbs",
                    vec![
                        Crumb::new("orders", "Orders"),
                        Crumb::new("o-1042", "Order 1042").siblings(orders),
                    ],
                ))
                .views(RecordViews::new("views", self.views.clone()).selected("overview"))
                .nav(
                    vec![
                        NavItem::new("home", "Home", Icon::Home),
                        NavItem::new("orders", "Orders", Icon::Folder),
                        NavItem::new("customers", "Customers", Icon::Account),
                        NavItem::new("products", "Products", Icon::Star),
                        NavItem::new("reports", "Reports", Icon::Dashboard),
                    ],
                    vec![NavItem::new("settings", "Settings", Icon::Settings)],
                )
                .selected(self.selected.clone())
                .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                    this.selected = id.clone();
                    cx.notify();
                }))
                .child(div().size_full())
        }
    }

    fn open(views: Vec<RecordView>, width: f32, cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Shell {
            views,
            selected: "orders".into(),
        });
        cx.simulate_resize(size(px(width), px(600.)));
        // The first frame measures the title bar's centre, the next one uses it.
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        cx
    }

    fn views(labels: &[&str]) -> Vec<RecordView> {
        labels
            .iter()
            .map(|l| RecordView::new(l.to_lowercase(), *l))
            .collect()
    }

    #[gpui::test]
    fn a_wide_frame_has_the_sidebar_and_its_views_under_the_title_bar(cx: &mut TestAppContext) {
        let cx = open(views(&["Overview", "Orders", "Notes"]), 1200., cx);
        assert!(cx.debug_bounds("frame-sidebar").is_some());
        assert!(cx.debug_bounds("frame-bottom-bar").is_none());
        let toolbar = cx
            .debug_bounds("frame-toolbar")
            .expect("views in a row under the title bar, even when they would fit it");
        let bar = tokens_title_bar(cx);
        assert!(toolbar.top() >= bar, "never in the title bar");
    }

    fn tokens_title_bar(cx: &mut VisualTestContext) -> gpui::Pixels {
        cx.update(|_, cx| crate::tokens(cx).metrics.title_bar)
    }

    #[gpui::test]
    fn a_phone_has_the_bottom_bar(cx: &mut TestAppContext) {
        let cx = open(views(&["Overview", "Orders"]), 380., cx);
        assert!(cx.debug_bounds("frame-bottom-bar").is_some());
        assert!(cx.debug_bounds("frame-sidebar").is_none());
    }

    #[gpui::test]
    fn more_opens_a_sheet_that_esc_and_a_choice_close(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton};

        let cx = open(views(&["Overview"]), 380., cx);
        let click = |cx: &mut VisualTestContext, selector: &'static str| {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        };
        assert!(cx.debug_bounds("more-sheet").is_none());
        click(cx, "bottom-bar-more");
        assert!(
            cx.debug_bounds("more-sheet").is_some(),
            "More opens the sheet"
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("more-sheet").is_none(), "Esc closes it");

        click(cx, "bottom-bar-more");
        let sheet = cx.debug_bounds("more-sheet").unwrap();
        // The last row in the sheet is Settings (the footer comes after the pages).
        let at = gpui::point(sheet.center().x, sheet.bottom() - px(30.));
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("more-sheet").is_none(),
            "a choice closes it"
        );
        let selected = cx.update(|window, cx| {
            window
                .root::<Shell>()
                .flatten()
                .map(|shell| shell.read(cx).selected.clone())
        });
        assert_eq!(selected.as_deref(), Some("settings"));
    }
}
