//! A list page: one bar over the list, the open record's pane full height beside it
//! ([`ListPage`]), and the list's foot ([`ListFoot`]).

use std::rc::Rc;

use super::{ListDetail, ListDetailState, PaneAction, label_width, text_width};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, FontWeight, Pixels, SharedString, Window,
    canvas, div, px,
};
use crate::icons::Icon;
use crate::l10n::kt;
use crate::overlay::{Menu, MenuButton};
use crate::parts::{Button, ButtonVariant, TypeScale as _, badge, bar, icon, skeleton_text};
use crate::parts::{search::LIST_BAR_MIN_WIDTH, tabular_figures};
use crate::{space, tokens};

/// What builds the overflow menu each time it opens.
type BuildMenu = Rc<dyn Fn(&mut Window, &mut App) -> Menu>;

/// What starts the list's bar.
enum Lead {
    /// The scope's search ([`crate::parts::SearchBar::in_list_bar`]): it takes the
    /// free width.
    Search(AnyElement),
    /// The list's title with its count: for an app whose search sits in the title
    /// bar ([`super::AppFrame::search`]).
    Title(SharedString, Option<SharedString>),
}

/// The heading role's size, in rems.
const HEADING_REMS: f32 = 16. / 14.;
/// What a count's badge beside a title is taken to need.
const BADGE_ALLOWANCE: f32 = 40.;

/// A list page: two rows of controls, the window's title bar and one bar for the
/// list. The page's name is the breadcrumb's last crumb, never a header row of its
/// own.
///
/// - The list's bar: the search, taking the free width (or, for an app whose search
///   is in the title bar, the list's title with its count: [`Self::title`]), then
///   any tools ([`Self::tool`]: a view switch), the page's main action as the
///   primary button ([`Self::action`]) and one overflow menu for the rest
///   ([`Self::menu`]: what acts on many records and on the view, grouped with
///   separators, destructive last).
/// - The list under it, then its foot: the count and the refresh state
///   ([`ListFoot`]). A table takes the foot into its totals row instead
///   ([`crate::parts::Table::set_foot`]): leave [`Self::foot`] out then.
/// - An open record's pane ([`Self::detail`], a [`super::PaneHeader`] over its body)
///   runs the full height beside the list, its header on the bar's line, as high:
///   one line runs under both. With no record open the list and its bar take the
///   whole width. Too narrow for the pane beside the list (a phone), the record shows
///   alone, with Back ([`ListDetailState::detail_alone`]).
///
/// As the bar narrows its controls fold in a fixed order: the search's Sort menu to
/// its icon, then its Filters ([`crate::parts::search::Fold`]), then the main action
/// to its icon; the search's field gives way last.
///
/// ```ignore
/// ListPage::new("orders", table_view)
///     .search(search.clone())
///     .action(PaneAction::new("New order", new_order).icon(Icon::Add))
///     .menu(|_, cx| Menu::new().item(refresh).separator().item(show_column).item(delete_old))
///     .detail(&split, open.then(|| order_pane))
/// ```
#[derive(IntoElement)]
pub struct ListPage {
    id: ElementId,
    lead: Option<Lead>,
    tools: Vec<AnyElement>,
    action: Option<PaneAction>,
    menu: Option<BuildMenu>,
    menu_focus: Option<FocusHandle>,
    list: AnyElement,
    foot: Option<AnyElement>,
    split: Option<Entity<ListDetailState>>,
    detail: Option<AnyElement>,
    dismiss_outside: bool,
}

impl ListPage {
    /// `list` is the list, a table or tiles: it fills the room under the bar.
    pub fn new(id: impl Into<ElementId>, list: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            lead: None,
            tools: Vec::new(),
            action: None,
            menu: None,
            menu_focus: None,
            list: list.into_any_element(),
            foot: None,
            split: None,
            detail: None,
            dismiss_outside: false,
        }
    }

    /// The scope's search, first in the bar and taking its free width: a
    /// [`crate::parts::SearchBar`] made [`crate::parts::SearchBar::in_list_bar`].
    pub fn search(mut self, search: impl IntoElement) -> Self {
        self.lead = Some(Lead::Search(search.into_any_element()));
        self
    }

    /// The list's title and its count instead of a search: for an app whose search is
    /// global, in the title bar's centre ([`super::AppFrame::search`]). Not the
    /// default: a list page's name is its breadcrumb's last crumb.
    pub fn title(
        mut self,
        title: impl Into<SharedString>,
        count: Option<impl Into<SharedString>>,
    ) -> Self {
        self.lead = Some(Lead::Title(title.into(), count.map(Into::into)));
        self
    }

    /// A control after the search, before the main action: a view switch.
    pub fn tool(mut self, tool: impl IntoElement) -> Self {
        self.tools.push(tool.into_any_element());
        self
    }

    /// The page's main action ("New order"), as the primary button; its icon alone
    /// when the bar is narrow. A destructive action belongs in the menu instead.
    pub fn action(mut self, action: PaneAction) -> Self {
        self.action = (!action.is_destructive()).then_some(action);
        self
    }

    /// The overflow menu, built each time it opens: what were the page's menus, in
    /// groups ([`Menu::separator`]); destructive items go last on their own.
    pub fn menu(mut self, build: impl Fn(&mut Window, &mut App) -> Menu + 'static) -> Self {
        self.menu = Some(Rc::new(build));
        self
    }

    /// Give the overflow menu's button this focus handle, to open it from the keyboard.
    pub fn track_menu_focus(mut self, focus: &FocusHandle) -> Self {
        self.menu_focus = Some(focus.clone());
        self
    }

    /// The list's foot under the list, at the bottom of the page: a [`ListFoot`].
    /// Leave it out when the list is a table holding it ([`crate::parts::Table::set_foot`]).
    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }

    /// The open record's pane beside the list (pass none while nothing is open), with
    /// the split's state: its width, and whether it stacks on a narrow window.
    pub fn detail(
        mut self,
        split: &Entity<ListDetailState>,
        detail: Option<impl IntoElement>,
    ) -> Self {
        self.split = Some(split.clone());
        self.detail = detail.map(IntoElement::into_any_element);
        self
    }

    /// See [`ListDetail::dismiss_on_outside_click`].
    pub fn dismiss_on_outside_click(mut self, dismiss: bool) -> Self {
        self.dismiss_outside = dismiss;
        self
    }

    /// Whether the main action keeps its words in a bar `width` wide: while the
    /// search's least width (its Sort and Filters folded) still fits beside it.
    fn action_fits(&self, width: Pixels, window: &Window, cx: &App) -> bool {
        let Some(action) = &self.action else {
            return true;
        };
        if width <= px(0.) {
            return true;
        }
        let t = tokens(cx);
        let h = t.metrics.header;
        let lead = match &self.lead {
            Some(Lead::Search(_)) => px(LIST_BAR_MIN_WIDTH),
            Some(Lead::Title(title, count)) => {
                text_width(title, HEADING_REMS, FontWeight::SEMIBOLD, window, cx)
                    + count
                        .as_ref()
                        .map_or(px(0.), |_| px(BADGE_ALLOWANCE) + h.gap)
            }
            None => px(0.),
        };
        let button = label_width(&action.label, window, cx)
            + space::S12 * 2.
            + action.icon.map_or(px(0.), |_| px(16.) + space::S6);
        let menu = self
            .menu
            .as_ref()
            .map_or(px(0.), |_| h.gap + t.metrics.control);
        h.inset + lead + h.gap + button + menu + h.inset <= width
    }
}

impl RenderOnce for ListPage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let h = t.metrics.header;
        // The bar's width in the last frame: a narrow bar folds the main action.
        let room = window.use_keyed_state(
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "room".into()),
            cx,
            |_, _| px(0.),
        );
        let width = *room.read(cx);
        let folded = !self.action_fits(width, window, cx);
        let measure = canvas(
            move |bounds, window, cx| {
                let width = bounds.size.width;
                let changed = room.update(cx, |w, _| {
                    let changed = (*w - width).abs() >= px(0.5);
                    *w = width;
                    changed
                });
                if changed {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let id = self.id.clone();
        let child_id = |name: &'static str| {
            ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into())
        };

        let has_lead = self.lead.is_some();
        // A list with nothing to search, switch or do has no bar: it starts the page.
        let has_bar =
            has_lead || !self.tools.is_empty() || self.action.is_some() || self.menu.is_some();
        let ends_in_icon = self.menu.is_some();
        let lead = self.lead.map(|lead| match lead {
            Lead::Search(search) => div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .debug_selector(|| "list-search".into())
                .child(search)
                .into_any_element(),
            Lead::Title(title, count) => div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(h.gap)
                .debug_selector(|| "list-title".into())
                .child(div().min_w_0().truncate().type_heading().child(title))
                .children(count.map(|count| div().flex_none().child(badge(count, cx))))
                .into_any_element(),
        });
        let action = self.action.map(|action| {
            let f = action.on_select.clone();
            let button = if folded {
                Button::icon_only(child_id("action"), icon(action.icon.unwrap_or(Icon::Add)))
                    .variant(ButtonVariant::Primary)
                    .tooltip(action.label)
            } else {
                Button::new(child_id("action"), action.label)
                    .variant(ButtonVariant::Primary)
                    .when_some(action.icon, |b, glyph| b.icon(icon(glyph)))
            };
            div()
                .flex_none()
                .debug_selector(|| "list-action".into())
                .child(
                    button
                        .disabled(action.disabled)
                        .loading(action.loading)
                        .on_click(move |_, window, cx| f(window, cx)),
                )
        });
        let menu_focus = self.menu_focus;
        let more = self.menu.map(|build| {
            div()
                .flex_none()
                .debug_selector(|| "list-more".into())
                .child(
                    MenuButton::new(
                        child_id("more"),
                        kt!(cx, "kit-pane-more-actions"),
                        move |window, cx| build(window, cx),
                    )
                    .icon(Icon::More)
                    .when_some(menu_focus, |b, focus| b.track_focus(&focus)),
                )
        });
        let list_bar = bar(cx)
            .when(ends_in_icon, |el| {
                el.pr(h.inset - crate::parts::layout::end_icon_pull(cx))
            })
            .relative()
            .debug_selector(|| "list-bar".into())
            .child(measure)
            .children(lead)
            .children(
                self.tools
                    .into_iter()
                    .map(|tool| div().flex_none().child(tool)),
            )
            // Without a search or title the tools start the bar, the actions keep its
            // end.
            .when(!has_lead, |el| el.child(div().flex_1()))
            .children(action)
            .children(more);
        let foot = self.foot.map(|foot| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(t.metrics.table_row)
                .px(h.inset)
                .border_t_1()
                .border_color(role.border)
                .debug_selector(|| "list-foot".into())
                .child(div().flex().flex_1().min_w_0().items_center().child(foot))
        });
        let column = div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .when(has_bar, |el| el.child(list_bar))
            .child(div().flex_1().min_h_0().child(self.list))
            .children(foot);
        match self.split {
            Some(split) => ListDetail::new(self.id, &split, column)
                .detail(self.detail)
                .dismiss_on_outside_click(self.dismiss_outside)
                .into_any_element(),
            None => div()
                .id(self.id)
                .size_full()
                .child(column)
                .into_any_element(),
        }
    }
}

/// The foot of a list: how many records it shows, in the scope's noun ("38 orders",
/// a skeleton while they load), then what the list's state says (refreshing, the
/// data's age, a failed refresh with Try again right after it: [`crate::parts::LoadParts::status`]).
/// On a list page, under the list ([`ListPage::foot`]) or in a table's totals row
/// ([`crate::parts::Table::set_foot`]).
#[derive(IntoElement)]
pub struct ListFoot {
    count: Option<SharedString>,
    status: Option<AnyElement>,
}

impl ListFoot {
    /// `count` in the scope's noun ([`crate::parts::SearchBar::result_count`]), or
    /// none while the records load.
    pub fn new(count: Option<impl Into<SharedString>>) -> Self {
        Self {
            count: count.map(Into::into),
            status: None,
        }
    }

    /// What the list's state says, after the count.
    pub fn status(mut self, status: Option<AnyElement>) -> Self {
        self.status = status;
        self
    }
}

impl RenderOnce for ListFoot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let role = tokens(cx).color.role;
        let count = match self.count {
            Some(count) => div()
                .flex_none()
                .debug_selector(|| "list-count".into())
                .type_body()
                .font_features(tabular_figures())
                .text_color(role.muted)
                .child(count)
                .into_any_element(),
            None => skeleton_text(px(64.)).into_any_element(),
        };
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(space::S12)
            .child(count)
            .children(self.status.map(|status| {
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .debug_selector(|| "list-status".into())
                    .child(status)
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::component::Root;
    use crate::gpui::{self, Context, Render, TestAppContext, VisualTestContext, size};
    use crate::parts::search::{Fold, SortWords};
    use crate::parts::{Facet, Facets, PaneHeader, SearchBar, SortValue};

    #[derive(Clone)]
    struct Row(&'static str, f64);

    fn facets() -> Facets<Row> {
        Facets::new("Search orders by number", "order", "orders")
            .text(|r: &Row| r.0.into())
            .facet(Facet::yes_no("big", "Big", |r: &Row| r.1 > 100.))
            .sort_both("total", "Total", SortWords::Amount, |r: &Row| {
                SortValue::Number(r.1)
            })
    }

    struct Page {
        search: Entity<SearchBar<Row>>,
        split: Entity<ListDetailState>,
        open: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let detail = self.open.then(|| {
                div().size_full().child(
                    PaneHeader::new("pane", "Order 1042")
                        .primary(PaneAction::new("Mark as ready", |_, _| {}).icon(Icon::Done))
                        .action(PaneAction::new("Delete", |_, _| {}).destructive())
                        .on_close(|_, _, _| {}),
                )
            });
            let count = self.search.read(cx).result_count(cx);
            div().size_full().child(
                ListPage::new("page", div().size_full().child("List"))
                    .search(self.search.clone())
                    .action(PaneAction::new("New order", |_, _| {}).icon(Icon::Add))
                    .menu(|_, _| Menu::new())
                    .foot(ListFoot::new(count))
                    .detail(&self.split, detail),
            )
        }
    }

    fn open(
        open: bool,
        width: f32,
        cx: &mut TestAppContext,
    ) -> (Entity<Page>, &mut VisualTestContext) {
        cx.update(|cx| {
            crate::init(cx);
            crate::format::set_locale(crate::format::Locale::EN, cx);
        });
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let keep = slot.clone();
        let (_, vcx) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|cx| Page {
                search: cx.new(|cx| {
                    SearchBar::new(
                        "orders",
                        facets(),
                        vec![Row("1042", 80.), Row("1043", 120.)],
                        window,
                        cx,
                    )
                    .in_list_bar()
                }),
                split: cx.new(|_| ListDetailState::new(px(360.))),
                open,
            });
            *keep.borrow_mut() = Some(page.clone());
            Root::new(page, window, cx)
        });
        vcx.simulate_resize(size(px(width), px(600.)));
        let page = slot.borrow().clone().expect("built");
        if open {
            page.update(vcx, |p, cx| {
                p.split
                    .update(cx, |s, cx| s.select(Some("1042".into()), cx))
            });
        }
        for _ in 0..4 {
            vcx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            vcx.run_until_parked();
        }
        (page, vcx)
    }

    #[gpui::test]
    fn the_pane_header_sits_on_the_bars_line(cx: &mut TestAppContext) {
        let (_, cx) = open(true, 1200., cx);
        let bar = cx.debug_bounds("list-bar").expect("the list's bar");
        let header = cx.debug_bounds("pane-header").expect("the pane's header");
        assert_eq!(bar.top(), header.top(), "the same top");
        assert_eq!(bar.size.height, header.size.height, "the same height");
        assert_eq!(bar.top(), px(0.), "no row above them");
        assert!(
            bar.right() <= header.left(),
            "the bar beside the pane, not over it"
        );
        let h = cx.update(|_, cx| tokens(cx).metrics.header);
        assert_eq!(bar.size.height, h.bar + px(1.));
    }

    #[gpui::test]
    fn with_no_record_open_the_bar_runs_the_full_width(cx: &mut TestAppContext) {
        let (_, cx) = open(false, 1200., cx);
        let bar = cx.debug_bounds("list-bar").expect("the list's bar");
        assert_eq!(bar.left(), px(0.));
        assert_eq!(bar.size.width, px(1200.));
        assert!(cx.debug_bounds("pane-header").is_none());
        let count = cx
            .debug_bounds("list-count")
            .expect("the count in the foot");
        let foot = cx.debug_bounds("list-foot").expect("the foot");
        assert!(count.top() >= foot.top() && count.bottom() <= foot.bottom());
        assert_eq!(foot.bottom(), px(600.), "on the page's bottom edge");
        assert!(count.top() > bar.bottom(), "never in the bar");
    }

    #[gpui::test]
    fn a_wide_bar_folds_nothing(cx: &mut TestAppContext) {
        let (page, cx) = open(false, 1200., cx);
        let fold = page.update_in(cx, |p, window, cx| p.search.read(cx).fold(window, cx));
        assert_eq!(fold, Fold::None);
        let action = cx.debug_bounds("list-action").unwrap();
        let control = cx.update(|_, cx| tokens(cx).metrics.control);
        assert!(action.size.width > control, "the action keeps its words");
    }

    #[gpui::test]
    fn a_narrow_bar_folds_sort_then_filters_then_the_action(cx: &mut TestAppContext) {
        let control = |cx: &mut VisualTestContext| cx.update(|_, cx| tokens(cx).metrics.control);
        // Sort folds first, the action keeps its words.
        let (page, cx) = open(false, 700., cx);
        let fold = page.update_in(cx, |p, window, cx| p.search.read(cx).fold(window, cx));
        assert_eq!(fold, Fold::Sort);
        assert!(cx.debug_bounds("list-action").unwrap().size.width > control(cx));
        // Narrower: Filters too, then the action is its icon.
        cx.simulate_resize(size(px(380.), px(600.)));
        for _ in 0..4 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
        }
        let fold = page.update_in(cx, |p, window, cx| p.search.read(cx).fold(window, cx));
        assert_eq!(fold, Fold::SortAndFilters);
        assert_eq!(
            cx.debug_bounds("list-action").unwrap().size.width,
            control(cx)
        );
        let bar = cx.debug_bounds("list-bar").unwrap();
        let h = cx.update(|_, cx| tokens(cx).metrics.header);
        assert_eq!(bar.size.height, h.bar + px(1.), "still one line");
    }
}
