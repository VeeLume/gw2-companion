//! The panes page: a list page (one bar over the list with its search, main action
//! and menu; the record's pane full height beside it, its header with its primary
//! action, its overflow menu and its views as tabs under the title, on the bar's
//! line), a record on a page of its own (Back in its header), and a list page whose
//! foot carries its data's status, its bar a title with its count (for an app whose
//! search is in the title bar).

use chrono::{TimeDelta, Utc};
use veelume_kit::format::{Currency, Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, px};
use veelume_kit::overlay::{Menu, MenuItem};
use veelume_kit::parts::{
    Facets, Fact, Icon, ListDetailState, ListFoot, ListPage, ListRow, Load, LoadState, PaneAction,
    PaneHeader, Problem, RecordView, RecordViews, SearchBar, SearchEvent, Tone, TypeScale as _,
    facts, page, scroll_area, section_header, toned_badge,
};
use veelume_kit::{space, t, tokens};

use crate::Words;

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<PanesPage> {
    window.use_keyed_state("panes-page", cx, PanesPage::new)
}

/// Orders in the demo: number, customer, total in cents, days late (0: on time).
const ORDERS: &[(u32, &str, i64, i64)] = &[
    (1040, "Carla Mendes", 18_400, 0),
    (1041, "Dev Patel", 9_250, 3),
    (1042, "Elif Kaya", 42_000, 0),
    (1043, "Finn Hargreaves", 7_800, 0),
];

/// An order in the demo's search.
type Order = (u32, &'static str, i64, i64);

pub struct PanesPage {
    orders: Entity<ListDetailState>,
    search: Entity<SearchBar<Order>>,
    order_view: SharedString,
    customer_view: SharedString,
    stock: LoadState<Vec<(&'static str, u32)>>,
}

impl PanesPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let search = cx.new(|cx| {
            let facets = Facets::new(
                t!(cx, Words, "panes-search"),
                t!(cx, Words, "panes-order-noun"),
                t!(cx, Words, "panes-orders-noun"),
            )
            .text(|o: &Order| o.0.to_string().into())
            .text(|o: &Order| o.1.into());
            SearchBar::new("panes-search", facets, ORDERS.to_vec(), window, cx).in_list_bar()
        });
        cx.subscribe(&search, |_, _, _: &SearchEvent, cx| cx.notify())
            .detach();
        let orders = cx.new(|cx| {
            let mut state = ListDetailState::new(px(420.));
            state.select(Some("1041".into()), cx);
            state
        });
        cx.observe(&orders, |_, _, cx| cx.notify()).detach();
        let since = Utc::now() - TimeDelta::minutes(40);
        let stock = LoadState::from_load(
            Load::RefreshFailed(
                vec![
                    ("Oak boards", 42),
                    ("Brass hinges", 180),
                    ("Linseed oil", 6),
                    ("Wood screws", 2_400),
                    ("Sandpaper", 35),
                    ("Beeswax", 9),
                ],
                Problem::failed("Could not refresh, the server did not answer"),
                since,
            ),
            Some(since),
        );
        Self {
            orders,
            search,
            order_view: "overview".into(),
            customer_view: "orders".into(),
            stock,
        }
    }

    fn section(title: String, cx: &App) -> impl IntoElement {
        div()
            .pt(space::S8)
            .type_label()
            .text_color(tokens(cx).color.role.muted)
            .child(title)
    }

    /// A list of orders with the selected one's pane beside it.
    fn list_detail(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let format = Format::of(cx);
        let selected = self.orders.read(cx).selected().cloned();
        let shown: Vec<Order> = self.search.read(cx).matching_rows();
        let rows = shown.into_iter().map(|(number, customer, total, _)| {
            let id: SharedString = number.to_string().into();
            let state = self.orders.clone();
            let pick = id.clone();
            ListRow::new(
                SharedString::from(format!("panes-order-{number}")),
                t!(cx, Words, "demo-order", number = number.to_string()),
            )
            .detail(customer)
            .value(format.money(total, &Currency::EUR))
            .selected(selected.as_ref() == Some(&id))
            .on_click(move |_, _, cx| {
                let id = Some(pick.clone());
                state.update(cx, |s, cx| s.select(id, cx));
            })
        });
        let list = scroll_area("panes-orders").children(rows);
        let detail = selected.and_then(|id| {
            let &(number, customer, total, late) =
                ORDERS.iter().find(|o| o.0.to_string() == id.as_ref())?;
            Some(self.order_pane(number, customer, total, late, cx))
        });
        let count = self.search.read(cx).result_count(cx);
        div()
            .h(px(340.))
            .rounded(t.radius_surface)
            .border_1()
            .border_color(t.color.role.divider)
            .overflow_hidden()
            .child(
                ListPage::new("panes-split", list)
                    .search(self.search.clone())
                    .action(
                        PaneAction::new(t!(cx, Words, "panes-new-order"), |_, _| {})
                            .icon(Icon::Add),
                    )
                    .menu(|_, cx| {
                        Menu::new()
                            .item(MenuItem::new(t!(cx, Words, "panes-refresh")))
                            .separator()
                            .item(MenuItem::new(t!(cx, Words, "panes-show-columns")).toggle(true))
                            .item(MenuItem::new(t!(cx, Words, "panes-delete-old")).destructive())
                    })
                    .foot(ListFoot::new(count))
                    .detail(&self.orders, detail),
            )
            .into_any_element()
    }

    fn order_pane(
        &self,
        number: u32,
        customer: &'static str,
        total: i64,
        late: i64,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let format = Format::of(cx);
        let state = self.orders.clone();
        let views = RecordViews::new(
            "panes-order-views",
            vec![
                RecordView::new("overview", t!(cx, Words, "demo-overview")),
                RecordView::new("items", t!(cx, Words, "demo-items")),
                RecordView::new("shipping", t!(cx, Words, "demo-shipping")),
                RecordView::new("notes", t!(cx, Words, "demo-notes")),
            ],
        )
        .selected(self.order_view.clone())
        .on_select(cx.listener(|this, id: &SharedString, _, cx| {
            this.order_view = id.clone();
            cx.notify();
        }));
        let noop = |_: &mut Window, _: &mut App| {};
        let header = PaneHeader::new(
            "panes-order-header",
            t!(cx, Words, "demo-order", number = number.to_string()),
        )
        .badge(toned_badge(t!(cx, Words, "panes-ready"), Tone::Good, cx))
        .primary(
            PaneAction::new(t!(cx, Words, "panes-mark-delivered"), noop)
                .icon(veelume_kit::parts::Icon::Done),
        )
        .action(PaneAction::new(t!(cx, Words, "panes-delete"), noop).destructive())
        .action(PaneAction::new(t!(cx, Words, "panes-open-customer"), noop))
        .action(PaneAction::new(t!(cx, Words, "panes-copy-number"), noop))
        .on_close(move |_, _, cx| state.update(cx, |s, cx| s.select(None, cx)))
        .views(views);
        let due = Utc::now() - TimeDelta::days(late);
        let mut due_text: Formatted = format.weekday_date(&due);
        if late > 0 {
            due_text.tone = Tone::Bad;
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                scroll_area("panes-order-body").child(
                    div()
                        .p(t.metrics.padding)
                        .flex()
                        .flex_col()
                        .gap(t.metrics.gap)
                        .child(facts(
                            [
                                Fact::new(t!(cx, Words, "demo-customer"), customer),
                                Fact::new(t!(cx, Words, "panes-due"), due_text),
                                Fact::new(
                                    t!(cx, Words, "panes-total"),
                                    format.money(total, &Currency::EUR),
                                ),
                            ],
                            cx,
                        ))
                        .child(section_header(
                            t!(cx, Words, "demo-items"),
                            Some("3".into()),
                            cx,
                        )),
                ),
            )
            .into_any_element()
    }

    /// A customer shown alone: Back in its header, its views under its name.
    fn record(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let noop = |_: &mut Window, _: &mut App| {};
        let views = RecordViews::new(
            "panes-customer-views",
            vec![
                RecordView::new("overview", t!(cx, Words, "demo-overview")),
                RecordView::new("orders", t!(cx, Words, "demo-orders")),
                RecordView::new("notes", t!(cx, Words, "demo-notes")),
            ],
        )
        .selected(self.customer_view.clone())
        .on_select(cx.listener(|this, id: &SharedString, _, cx| {
            this.customer_view = id.clone();
            cx.notify();
        }));
        let header = PaneHeader::new("panes-customer-header", "Elif Kaya")
            .on_back(|_, _, _| {})
            .primary(PaneAction::new(t!(cx, Words, "panes-new-order"), noop))
            .action(PaneAction::new(t!(cx, Words, "panes-edit-details"), noop))
            .action(PaneAction::new(t!(cx, Words, "panes-archive"), noop).destructive())
            .views(views);
        div()
            .rounded(t.radius_surface)
            .border_1()
            .border_color(t.color.role.divider)
            .overflow_hidden()
            .child(header)
            .child(div().p(t.metrics.padding).child(facts(
                [
                    Fact::new(t!(cx, Words, "panes-customer-since"), "March 2021"),
                    Fact::new(t!(cx, Words, "panes-open-orders"), "2"),
                ],
                cx,
            )))
            .into_any_element()
    }

    /// A list page whose foot shows its data's failed refresh after the count, Try
    /// again right after the sentence; its bar a title with its count (the search in
    /// the title bar: [`veelume_kit::parts::AppFrame::search`]).
    fn page_status(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let format = Format::of(cx);
        let parts = self
            .stock
            .view("panes-stock")
            .fill()
            .on_retry(|_, _, _| {})
            .data(|stock| {
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .children(stock.iter().map(|&(name, count)| {
                        ListRow::new(SharedString::from(format!("panes-stock-{name}")), name)
                            .value(format.count(count as usize))
                    }))
            })
            .render_parts(cx);
        let count = self
            .stock
            .data()
            .map(|stock| format.count(stock.len()).text);
        div()
            .h(px(260.))
            .rounded(t.radius_surface)
            .border_1()
            .border_color(t.color.role.divider)
            .overflow_hidden()
            .child(
                ListPage::new("panes-stock-page", parts.body)
                    .title(t!(cx, Words, "panes-stock"), count.clone())
                    .foot(
                        ListFoot::new(count.map(|n| t!(cx, Words, "panes-stock-count", count = n)))
                            .status(parts.status),
                    ),
            )
            .into_any_element()
    }
}

impl Render for PanesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let list_detail = self.list_detail(cx);
        let record = self.record(cx);
        let status = self.page_status(cx);
        scroll_area("panes-scroll").child(
            page(cx)
                .max_w(px(960.))
                .child(div().type_title(cx).child(t!(cx, Words, "panes-title")))
                .child(Self::section(t!(cx, Words, "panes-list-detail"), cx))
                .child(list_detail)
                .child(Self::section(t!(cx, Words, "panes-record"), cx))
                .child(record)
                .child(Self::section(t!(cx, Words, "panes-page-status"), cx))
                .child(status),
        )
    }
}
