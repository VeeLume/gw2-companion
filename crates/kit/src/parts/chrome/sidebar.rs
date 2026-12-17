use std::rc::Rc;

use super::title_bar::chrome_button;
use crate::color::with_alpha;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Div, FocusHandle, Pixels, SharedString, Stateful, Window, black, div, px,
};
use crate::icons::{Icon, IconSize};
use crate::keyboard::{
    FocusRing as _, Region, RegionExt as _, focus_visible, note_pointer, part_focus, tooltip_for,
};
use crate::parts::{Handler, NavItem, TypeScale as _, icon};
use crate::{space, tokens};

/// The sidebar's width with labels.
pub const SIDEBAR_WIDTH: Pixels = px(224.);
/// The most destinations a phone's bottom bar shows, its More item included.
pub const BOTTOM_BAR_MAX: usize = 5;

/// The sidebar's width with icons only: one nav item and its inset.
pub fn collapsed_sidebar_width(cx: &App) -> Pixels {
    tokens(cx).metrics.nav_item + space::S8 * 2.
}

/// One row the sidebar draws: an item at its depth, and how it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct NavRow {
    pub item: NavItem,
    /// 0 for a page, 1 for its sub page, and so on.
    pub depth: usize,
    /// This item is the selected one.
    pub selected: bool,
    /// The selected item is one of this item's sub pages, at any depth.
    pub holds_selected: bool,
    /// Its sub pages show: it is selected, holds the selection, or was expanded.
    pub open: bool,
}

impl NavRow {
    pub fn has_sub_pages(&self) -> bool {
        !self.item.sub_pages.is_empty()
    }
}

/// Whether `id` is `item` or one of its sub pages, at any depth.
fn contains(item: &NavItem, id: &str) -> bool {
    item.id.as_ref() == id || item.sub_pages.iter().any(|sub| contains(sub, id))
}

/// The rows a sidebar shows for `items`: each page, then its sub pages (indented by
/// depth) while it is selected, holds the selection, or is in `expanded`.
pub fn nav_rows(
    items: &[NavItem],
    selected: Option<&str>,
    expanded: &[SharedString],
) -> Vec<NavRow> {
    fn walk(
        items: &[NavItem],
        depth: usize,
        selected: Option<&str>,
        expanded: &[SharedString],
        rows: &mut Vec<NavRow>,
    ) {
        for item in items {
            let is_selected = selected == Some(item.id.as_ref());
            let holds = !is_selected
                && selected.is_some_and(|id| item.sub_pages.iter().any(|sub| contains(sub, id)));
            let open =
                !item.sub_pages.is_empty() && (is_selected || holds || expanded.contains(&item.id));
            rows.push(NavRow {
                item: NavItem {
                    sub_pages: item.sub_pages.clone(),
                    ..item.clone()
                },
                depth,
                selected: is_selected,
                holds_selected: holds,
                open,
            });
            if open {
                walk(&item.sub_pages, depth + 1, selected, expanded, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(items, 0, selected, expanded, &mut rows);
    rows
}

/// The items from the top level down to `id`: a page and its sub pages on the way
/// (what a breadcrumb shows for it). Empty when `id` is not among `items`.
pub fn nav_trail<'a>(items: &'a [NavItem], id: &str) -> Vec<&'a NavItem> {
    for item in items {
        if item.id.as_ref() == id {
            return vec![item];
        }
        let below = nav_trail(&item.sub_pages, id);
        if !below.is_empty() {
            let mut trail = vec![item];
            trail.extend(below);
            return trail;
        }
    }
    Vec::new()
}

/// A phone's bottom bar and its More sheet: all destinations (`items`, then the
/// `footer`) on the bar when they are [`BOTTOM_BAR_MAX`] or fewer; else the first
/// four on the bar, a More item, and the rest in the sheet.
pub fn bottom_bar_split(items: &[NavItem], footer: &[NavItem]) -> (Vec<NavItem>, Vec<NavItem>) {
    let all: Vec<NavItem> = items.iter().chain(footer).cloned().collect();
    if all.len() <= BOTTOM_BAR_MAX {
        (all, Vec::new())
    } else {
        let more = all[BOTTOM_BAR_MAX - 1..].to_vec();
        let mut bar = all;
        bar.truncate(BOTTOM_BAR_MAX - 1);
        (bar, more)
    }
}

/// A nav row: icon and label, no pill; the selected one on the accent tint with its
/// icon filled. A Tab stop; Enter or Space selects; keyboard focus shows the ring.
fn nav_row(
    row: &NavRow,
    collapsed: bool,
    on_select: Option<Handler<SharedString>>,
    on_expand: Option<Handler<SharedString>>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let element_id = SharedString::from(format!("nav-{}", row.item.id));
    let focus = part_focus(element_id.clone(), window, cx);
    let ring = focus_visible(&focus, window, cx);
    let t = tokens(cx);
    let r = t.color.role;
    // Collapsed to icons, a page stands for the sub page selected under it.
    let shown_selected = row.selected || (collapsed && row.holds_selected);
    let id = row.item.id.clone();
    let indent = space::S8 + space::S24 * row.depth as f32;
    let chevron = (!collapsed && row.has_sub_pages())
        .then(|| {
            on_expand.map(|f| {
                let id = id.clone();
                div()
                    .id(SharedString::from(format!("nav-expand-{id}")))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(t.metrics.nav_item - space::S8)
                    .rounded(t.radius_control)
                    .text_color(r.muted)
                    .hover(move |s| s.bg(r.hover).text_color(r.text))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        f(&id, window, cx);
                    })
                    .child(
                        icon(if row.open { Icon::Expand } else { Icon::Open }).size(IconSize::Text),
                    )
            })
        })
        .flatten();
    let selector = format!("nav-row-{}", row.item.id);
    div()
        .id(element_id)
        .debug_selector(move || selector)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::S12)
        .h(t.metrics.nav_item)
        .rounded(t.radius_control)
        .border_1()
        .border_color(crate::gpui::transparent_black())
        .type_label()
        .cursor_pointer()
        .track_focus(&focus)
        .tab_index(0)
        .on_mouse_down(crate::gpui::MouseButton::Left, |_, window, cx| {
            note_pointer(window, cx);
        })
        .focus_ring(ring, t.radius_control, cx)
        .map(|el| {
            if collapsed {
                el.w(t.metrics.nav_item).justify_center()
            } else {
                el.w_full().pl(indent - px(1.)).pr(space::S4)
            }
        })
        .map(|el| {
            if shown_selected {
                el.bg(r.accent_tint).text_color(r.text)
            } else {
                el.text_color(if row.holds_selected { r.text } else { r.muted })
                    .hover(move |s| s.bg(r.hover).text_color(r.text))
            }
        })
        .when_some(on_select, move |el, f| {
            el.on_click(move |_, window, cx| f(&id, window, cx))
        })
        // Collapsed to icons, the label (and the page's shortcut) shows on hover.
        .when(collapsed, |el| {
            let label = row.item.label.clone();
            let shortcut = row.item.shortcut.clone();
            el.tooltip(move |window, cx| {
                tooltip_for(
                    label.clone(),
                    shortcut.as_ref().map(|s| s.action()),
                    window,
                    cx,
                )
            })
        })
        .child(
            icon(row.item.icon)
                .size(IconSize::Control)
                .when(shown_selected, |icon| icon.fill()),
        )
        .when(!collapsed, |el| {
            el.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(row.item.label.clone()),
            )
            .children(chevron)
        })
}

/// The app's navigation on a desktop window: its pages with their icons and labels,
/// sub pages nested under their page (indented, shown while it is selected or
/// expanded), and the app's footer group (settings) at the bottom. Collapsed, it shows
/// icons only: on medium windows, or when the user collapses it. A phone uses
/// [`BottomBar`] instead.
///
/// It paints no ground: it sits on the frame's ground or the window's Mica.
#[derive(IntoElement)]
pub struct Sidebar {
    items: Vec<NavItem>,
    footer: Vec<NavItem>,
    selected: Option<SharedString>,
    expanded: Vec<SharedString>,
    collapsed: bool,
    header: Option<AnyElement>,
    on_select: Option<Handler<SharedString>>,
    on_expand: Option<Handler<SharedString>>,
    on_collapse: Option<Handler<bool>>,
}

impl Sidebar {
    pub fn new(items: Vec<NavItem>) -> Self {
        Self {
            items,
            footer: Vec::new(),
            selected: None,
            expanded: Vec::new(),
            collapsed: false,
            header: None,
            on_select: None,
            on_expand: None,
            on_collapse: None,
        }
    }

    /// The group at the bottom, below a divider: settings, the account.
    pub fn footer(mut self, footer: Vec<NavItem>) -> Self {
        self.footer = footer;
        self
    }

    pub fn selected(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Pages whose sub pages show although neither they nor one of their sub pages
    /// is selected.
    pub fn expanded(mut self, ids: Vec<SharedString>) -> Self {
        self.expanded = ids;
        self
    }

    /// Icons only.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Above the items while expanded: an app's wordmark, an account switcher.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// A page's chevron was pressed: expand or collapse it (keep the ids, pass them
    /// back through [`Self::expanded`]).
    pub fn on_expand(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_expand = Some(Rc::new(f));
        self
    }

    /// Show the toggle at the top; it is called with the collapsed state asked for.
    pub fn on_collapse(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_collapse = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Sidebar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let collapsed = self.collapsed;
        let selected = self.selected.as_deref();
        let expanded = if collapsed {
            &[][..]
        } else {
            &self.expanded[..]
        };
        let rows = |items: &[NavItem], window: &mut Window, cx: &mut App| {
            nav_rows(items, selected, expanded)
                .into_iter()
                .filter(|row| !collapsed || row.depth == 0)
                .map(|row| {
                    nav_row(
                        &row,
                        collapsed,
                        self.on_select.clone(),
                        self.on_expand.clone(),
                        window,
                        cx,
                    )
                })
                .collect::<Vec<_>>()
        };
        let items = rows(&self.items, window, cx);
        let footer = rows(&self.footer, window, cx);
        let toggle = self.on_collapse.map(|f| {
            let label: SharedString = if collapsed {
                crate::l10n::kt!(cx, "kit-sidebar-expand").into()
            } else {
                crate::l10n::kt!(cx, "kit-sidebar-collapse").into()
            };
            // The sidebar's own icon, filled while it is open: the toggle shows its state.
            let glyph = crate::parts::icon(Icon::Sidebar);
            let glyph = if collapsed { glyph } else { glyph.fill() };
            chrome_button("sidebar-toggle", glyph, window, cx)
                .debug_selector(move || {
                    format!(
                        "sidebar-toggle-{}",
                        if collapsed { "closed" } else { "open" }
                    )
                })
                .mb(space::S4)
                .tooltip(move |window, cx| tooltip_for(label.clone(), None, window, cx))
                .on_click(move |_, window, cx| f(&!collapsed, window, cx))
        });
        div()
            .id("sidebar")
            .region(Region::Sidebar, window, cx)
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .gap(space::S2)
            .px(space::S8)
            .pb(space::S8)
            .map(|el| {
                if collapsed {
                    el.w(collapsed_sidebar_width(cx)).items_center()
                } else {
                    el.w(SIDEBAR_WIDTH)
                }
            })
            .children(toggle)
            .when_some(self.header.filter(|_| !collapsed), |el, header| {
                el.child(div().mb(space::S8).child(header))
            })
            .child(
                div()
                    .id("sidebar-items")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(space::S2)
                    .overflow_y_scroll()
                    .when(!collapsed, |el| el.w_full())
                    .children(items),
            )
            .when(!footer.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space::S2)
                        .pt(space::S8)
                        .border_t_1()
                        .border_color(t.color.role.divider)
                        .when(!collapsed, |el| el.w_full())
                        .children(footer),
                )
            })
    }
}

/// The More item's id in a [`BottomBar`].
pub const MORE_ID: &str = "more";

/// A phone's navigation: up to [`BOTTOM_BAR_MAX`] destinations across the bottom,
/// icon over label; with more than that, a More item opening a sheet with the rest
/// ([`MoreSheet`]). See [`bottom_bar_split`].
#[derive(IntoElement)]
pub struct BottomBar {
    items: Vec<NavItem>,
    footer: Vec<NavItem>,
    selected: Option<SharedString>,
    more_open: bool,
    on_select: Option<Handler<SharedString>>,
    on_more: Option<Handler<()>>,
}

impl BottomBar {
    pub fn new(items: Vec<NavItem>, footer: Vec<NavItem>) -> Self {
        Self {
            items,
            footer,
            selected: None,
            more_open: false,
            on_select: None,
            on_more: None,
        }
    }

    pub fn selected(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Whether the More sheet is showing (the More item shows selected).
    pub fn more_open(mut self, open: bool) -> Self {
        self.more_open = open;
        self
    }

    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_more(mut self, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_more = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for BottomBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let (bar, more) = bottom_bar_split(&self.items, &self.footer);
        let selected = self.selected.as_deref();
        let in_more = selected.is_some_and(|id| more.iter().any(|item| contains(item, id)));
        // A Tab stop each; Enter or Space selects; keyboard focus shows the ring.
        let cell = |id: SharedString,
                    label: SharedString,
                    glyph: crate::parts::AnyIcon,
                    on: bool,
                    window: &mut Window,
                    cx: &mut App| {
            let element_id = SharedString::from(format!("bottom-{id}"));
            let focus = part_focus(element_id.clone(), window, cx);
            let ring = focus_visible(&focus, window, cx);
            div()
                .id(element_id)
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_center()
                .gap(space::S2)
                .h_full()
                .rounded(t.radius_control)
                .type_caption()
                .cursor_pointer()
                .track_focus(&focus)
                .tab_index(0)
                .on_mouse_down(crate::gpui::MouseButton::Left, |_, window, cx| {
                    note_pointer(window, cx);
                })
                .focus_ring(ring, t.radius_control, cx)
                .map(|el| {
                    if on {
                        el.bg(r.accent_tint).text_color(r.text)
                    } else {
                        el.text_color(r.muted)
                            .hover(move |s| s.bg(r.hover).text_color(r.text))
                    }
                })
                .child(icon(glyph).size(IconSize::Control).when(on, |i| i.fill()))
                .child(div().max_w_full().truncate().child(label))
        };
        let on_select = self.on_select;
        let mut row = div()
            .flex()
            .flex_none()
            .w_full()
            .h(t.metrics.list_row + space::S8)
            .gap(space::S4)
            .px(space::S8)
            .py(space::S4)
            .border_t_1()
            .border_color(r.divider);
        for item in bar {
            let on = !self.more_open && selected.is_some_and(|id| contains(&item, id));
            let id = item.id.clone();
            let on_select = on_select.clone();
            row = row.child(
                cell(item.id, item.label, item.icon, on, window, cx)
                    .when_some(on_select, move |el, f| {
                        el.on_click(move |_, window, cx| f(&id, window, cx))
                    }),
            );
        }
        if !more.is_empty() {
            let on = self.more_open || in_more;
            row = row.child(
                cell(
                    MORE_ID.into(),
                    crate::l10n::kt!(cx, "kit-bottom-bar-more").into(),
                    Icon::More.into(),
                    on,
                    window,
                    cx,
                )
                .debug_selector(|| "bottom-bar-more".into())
                .when_some(self.on_more, |el, f| {
                    el.on_click(move |_, window, cx| f(&(), window, cx))
                }),
            );
        }
        row
    }
}

/// The sheet a phone's More item opens over the frame: the destinations the bottom
/// bar has no room for, as sidebar rows. A press outside it, Esc or a choice closes it.
#[derive(IntoElement)]
pub struct MoreSheet {
    items: Vec<NavItem>,
    selected: Option<SharedString>,
    focus: FocusHandle,
    on_select: Option<Handler<SharedString>>,
    on_close: Option<Handler<()>>,
}

impl MoreSheet {
    /// `items` are what [`bottom_bar_split`] left off the bar; `focus` is focused when
    /// the sheet opens, so Esc reaches it.
    pub fn new(items: Vec<NavItem>, focus: &FocusHandle) -> Self {
        Self {
            items,
            selected: None,
            focus: focus.clone(),
            on_select: None,
            on_close: None,
        }
    }

    pub fn selected(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_close(mut self, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MoreSheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let rows = nav_rows(&self.items, self.selected.as_deref(), &[])
            .into_iter()
            .map(|row| nav_row(&row, false, self.on_select.clone(), None, window, cx))
            .collect::<Vec<_>>();
        let close_scrim = self.on_close.clone();
        let close_key = self.on_close;
        div()
            .id("more-sheet")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .bg(with_alpha(black(), 0.4))
            .occlude()
            .when_some(close_scrim, |el, f| {
                el.on_click(move |_, window, cx| f(&(), window, cx))
            })
            .child(
                div()
                    .id("more-sheet-panel")
                    .debug_selector(|| "more-sheet".into())
                    .track_focus(&self.focus)
                    .flex()
                    .flex_col()
                    .gap(space::S2)
                    .w_full()
                    .max_h(crate::gpui::relative(0.7))
                    .p(space::S8)
                    .pb(space::S16)
                    .rounded_t(t.radius_panel)
                    .bg(r.overlay)
                    .text_color(r.text)
                    .occlude()
                    // A press on the sheet itself is not a press outside it.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .when_some(close_key, |el, f| {
                        el.on_key_down(move |event, window, cx| {
                            if event.keystroke.key == "escape" {
                                cx.stop_propagation();
                                f(&(), window, cx);
                            }
                        })
                    })
                    .children(rows),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, Render};

    fn pages() -> Vec<NavItem> {
        vec![
            NavItem::new("home", "Home", Icon::Home),
            NavItem::new("orders", "Orders", Icon::Folder).sub_pages(vec![
                NavItem::new("open", "Open", Icon::Folder),
                NavItem::new("archive", "Archive", Icon::Folder).sub_pages(vec![NavItem::new(
                    "2025",
                    "2025",
                    Icon::Calendar,
                )]),
            ]),
            NavItem::new("customers", "Customers", Icon::Account),
        ]
    }

    fn shown(rows: &[NavRow]) -> Vec<(&str, usize)> {
        rows.iter()
            .map(|row| (row.item.id.as_ref(), row.depth))
            .collect()
    }

    #[test]
    fn sub_pages_hide_until_their_page_is_selected_or_expanded() {
        let items = pages();
        let rows = nav_rows(&items, Some("home"), &[]);
        assert_eq!(shown(&rows), [("home", 0), ("orders", 0), ("customers", 0)]);
        assert!(rows[0].selected && !rows[1].open);

        let rows = nav_rows(&items, Some("orders"), &[]);
        assert_eq!(
            shown(&rows),
            [
                ("home", 0),
                ("orders", 0),
                ("open", 1),
                ("archive", 1),
                ("customers", 0)
            ]
        );
        assert!(rows[1].selected && rows[1].open && !rows[1].holds_selected);

        let rows = nav_rows(&items, Some("home"), &["orders".into()]);
        assert_eq!(rows.len(), 5, "expanded by the user");
        assert!(!rows[1].selected && rows[1].open);
    }

    #[test]
    fn selecting_a_sub_page_opens_and_marks_every_page_above_it() {
        let items = pages();
        let rows = nav_rows(&items, Some("2025"), &[]);
        assert_eq!(
            shown(&rows),
            [
                ("home", 0),
                ("orders", 0),
                ("open", 1),
                ("archive", 1),
                ("2025", 2),
                ("customers", 0)
            ]
        );
        let flags = |id: &str| {
            let row = rows.iter().find(|r| r.item.id.as_ref() == id).unwrap();
            (row.selected, row.holds_selected)
        };
        assert_eq!(flags("orders"), (false, true));
        assert_eq!(flags("archive"), (false, true));
        assert_eq!(flags("2025"), (true, false));
        assert_eq!(flags("open"), (false, false));
        assert_eq!(flags("home"), (false, false));
    }

    #[test]
    fn the_trail_runs_from_the_page_to_the_sub_page() {
        let items = pages();
        let ids = |id| -> Vec<&str> {
            nav_trail(&items, id)
                .iter()
                .map(|i| i.id.as_ref())
                .collect()
        };
        assert_eq!(ids("2025"), ["orders", "archive", "2025"]);
        assert_eq!(ids("home"), ["home"]);
        assert!(ids("nowhere").is_empty());
    }

    /// A sidebar of three pages, collapsed or not.
    struct SidebarHost {
        collapsed: bool,
    }

    impl Render for SidebarHost {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<'_, Self>) -> impl IntoElement {
            div().size_full().child(
                Sidebar::new(pages())
                    .selected("home")
                    .collapsed(self.collapsed)
                    .on_collapse(|_, _, _| {}),
            )
        }
    }

    /// The toggle shows the sidebar's state: the panel filled while it is open.
    #[gpui::test]
    fn the_toggle_shows_whether_the_sidebar_is_open(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        for (collapsed, shown, hidden) in [
            (false, "sidebar-toggle-open", "sidebar-toggle-closed"),
            (true, "sidebar-toggle-closed", "sidebar-toggle-open"),
        ] {
            let (_, cx) = cx.add_window_view(move |_, _| SidebarHost { collapsed });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert!(cx.debug_bounds(shown).is_some(), "{shown}");
            assert!(cx.debug_bounds(hidden).is_none(), "{hidden}");
        }
    }

    /// The quads drawn after the pointer has rested on the Orders row past the tooltip
    /// delay, less those drawn as it arrived.
    fn quads_added_by_resting(collapsed: bool, cx: &mut gpui::TestAppContext) -> isize {
        cx.update(|cx| {
            crate::init(cx);
            crate::motion::set_enabled(false, cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| SidebarHost { collapsed });
        let count = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                window.draw(cx).clear(cx);
                window.painted_quads().len() as isize
            })
        };
        count(cx);
        let row = cx.debug_bounds("nav-row-orders").expect("the Orders row");
        cx.simulate_mouse_move(row.center(), None, Default::default());
        cx.run_until_parked();
        let arrived = count(cx);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        count(cx) - arrived
    }

    /// Collapsed to icons, a row names its page in a tooltip; with labels it has none.
    #[gpui::test]
    fn a_collapsed_row_shows_its_label_in_a_tooltip(cx: &mut gpui::TestAppContext) {
        assert!(quads_added_by_resting(true, cx) > 0, "the tooltip appeared");
    }

    #[gpui::test]
    fn a_row_with_its_label_has_no_tooltip(cx: &mut gpui::TestAppContext) {
        assert_eq!(quads_added_by_resting(false, cx), 0);
    }

    /// The tooltip's keys come from the registry, for the action the item names.
    #[gpui::test]
    fn a_rows_shortcut_is_read_from_the_registry(cx: &mut gpui::TestAppContext) {
        gpui::actions!(sidebar_test, [GoToOrders]);
        cx.update(|cx| {
            crate::init(cx);
            crate::l10n::set_locale(crate::l10n::Locale::EN, cx);
            crate::keyboard::bind(
                [crate::keyboard::Shortcut::new(
                    GoToOrders,
                    "ctrl-2",
                    "Go to orders",
                )],
                cx,
            );
            let item = NavItem::new("orders", "Orders", Icon::Folder).shortcut(GoToOrders);
            let action = item.shortcut.as_ref().expect("a shortcut").action();
            assert_eq!(
                crate::keyboard::shortcut_text(action, cx).as_deref(),
                Some("Ctrl+2")
            );
            assert_eq!(item.clone(), item, "items still compare");
        });
    }

    #[test]
    fn the_bottom_bar_keeps_five_or_four_and_more() {
        let item = |id: &'static str| NavItem::new(id, id, Icon::Home);
        let five: Vec<_> = ["a", "b", "c", "d"].map(item).into();
        let (bar, more) = bottom_bar_split(&five, &[item("settings")]);
        assert_eq!(bar.len(), 5);
        assert!(more.is_empty());

        let six: Vec<_> = ["a", "b", "c", "d", "e"].map(item).into();
        let (bar, more) = bottom_bar_split(&six, &[item("settings")]);
        let ids = |v: &[NavItem]| v.iter().map(|i| i.id.to_string()).collect::<Vec<_>>();
        assert_eq!(ids(&bar), ["a", "b", "c", "d"]);
        assert_eq!(ids(&more), ["e", "settings"]);
    }
}
