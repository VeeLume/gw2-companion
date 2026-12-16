//! Orders: a table of the orders on a sub page (open, ready, delivered; Orders itself
//! is all of them) under its search and filters, with the open order in a detail pane
//! beside it, where its status moves on and it can be deleted (with Undo while the
//! backend keeps it). Each sub page keeps its own search, filters and sort.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use veelume_kit::format::{Currency, Format, Formatted, Locale};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, Global, SharedString, Subscription, Task,
    WeakEntity, Window, div, px,
};
use veelume_kit::overlay::{Guard, Menu, MenuButton, MenuItem, Removal, Toast, context_menu};
use veelume_kit::parts::search::Choice as FacetChoice;
use veelume_kit::parts::{
    Button, ButtonVariant, Column, DataRow, EmptyState, Facet, FacetState, Facets, Fact,
    FailedPage, Icon, ListDetail, ListDetailState, LoadState, SearchBar, SearchEvent, Shown,
    SortKey, SortOption, SortValue, SortWords, Table, TableEvent, Tone, Total, TypeScale as _,
    ViewState, Width, bar, detail_header, empty_state, facts, icon, scroll_area, section_header,
    skeleton, skeleton_facts, skeleton_rows, status_text,
};
use veelume_kit::{space, tokens};

use super::{load, local, money, open_settings};
use crate::app::navigate;
use crate::backend::{OrderDetail, OrderFilter, OrderRow, Revision, backend, changed};
use crate::keys::{DeleteOrder, NewOrder};
use crate::model::{OrderNumber, OrderStatus};
use crate::route::{CustomerView, Route};

/// Skeleton rows while the list loads.
const LOADING_ROWS: usize = 12;

/// The key context of the page: N starts an order here (not while typing).
pub const CONTEXT: &str = "OrdersPage";
/// The key context of the table: Delete deletes the selected order.
pub const TABLE_CONTEXT: &str = "OrdersTable";

/// A status as its badge shows it.
pub fn status_tone(status: OrderStatus) -> Tone {
    match status {
        OrderStatus::Draft => Tone::Muted,
        OrderStatus::Confirmed => Tone::Info,
        OrderStatus::InProgress => Tone::Warn,
        OrderStatus::Ready => Tone::Good,
        OrderStatus::Delivered => Tone::Muted,
    }
}

/// What the page is called on each sub page.
fn heading(filter: OrderFilter) -> &'static str {
    match filter {
        OrderFilter::All => "All orders",
        OrderFilter::Open => "Open orders",
        OrderFilter::Ready => "Ready to deliver",
        OrderFilter::Delivered => "Delivered orders",
    }
}

/// When an order is due, as the Due filter bands it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueBand {
    Earlier,
    ThisWeek,
    NextWeek,
    Later,
}

impl DueBand {
    const ALL: [DueBand; 4] = [
        DueBand::Earlier,
        DueBand::ThisWeek,
        DueBand::NextWeek,
        DueBand::Later,
    ];

    fn label(self) -> &'static str {
        match self {
            DueBand::Earlier => "Earlier",
            DueBand::ThisWeek => "This week",
            DueBand::NextWeek => "Next week",
            DueBand::Later => "Later",
        }
    }

    /// Days from now, from and to.
    fn days(self) -> (Option<f64>, Option<f64>) {
        match self {
            DueBand::Earlier => (None, Some(0.)),
            DueBand::ThisWeek => (Some(0.), Some(7.)),
            DueBand::NextWeek => (Some(7.), Some(14.)),
            DueBand::Later => (Some(14.), None),
        }
    }
}

/// The facets' places in [`facets`].
const STATUS_FACET: usize = 0;
const DUE_FACET: usize = 1;
const LATE_FACET: usize = 3;

/// Whole euros: the total bands' edges are round amounts.
const WHOLE_EUROS: Currency = Currency::new("\u{20ac}", 0);

/// The orders' scope on a sub page: words search the number and the customer; the
/// facets are the statuses the sub page holds, when it is due (days from `now`), the
/// total and whether it is late.
pub fn facets(filter: OrderFilter, now: DateTime<Utc>) -> Facets<OrderRow> {
    let f = Format::new(Locale::En);
    let euros = |n: i64| f.money(n, &WHOLE_EUROS);
    let statuses = OrderStatus::ALL
        .into_iter()
        .filter(|s| filter.admits(*s))
        .map(OrderStatus::label);
    Facets::new("Search orders by number or customer", "order", "orders")
        .text(|r: &OrderRow| r.number.to_string().into())
        .text(|r: &OrderRow| r.customer.clone().into())
        .facet(
            Facet::any("status", "Status", |r: &OrderRow| r.status.label().into()).values(statuses),
        )
        .facet(
            DueBand::ALL
                .into_iter()
                .fold(
                    Facet::range("due", "Due", |r: &OrderRow| Some(r.due_in_days)),
                    |facet, band| {
                        let (from, to) = band.days();
                        facet.band(band.label(), from, to)
                    },
                )
                .format(move |days, f| {
                    f.date(&local(
                        &(now + chrono::Duration::seconds((days * 86_400.) as i64)),
                    ))
                }),
        )
        .facet(
            Facet::range("total", "Total", |r: &OrderRow| Some(r.total as f64 / 100.))
                .band(format!("Under {}", euros(500)), None, Some(500.))
                .band(
                    f.range_of(&euros(500), &euros(2_000)).text,
                    Some(500.),
                    Some(2_000.),
                )
                .band(format!("Over {}", euros(2_000)), Some(2_000.), None)
                .format(|v, f| f.money(v.round() as i64, &WHOLE_EUROS)),
        )
        .facet(Facet::yes_no("late", "Late", |r: &OrderRow| r.late).words("Late", "On time"))
        .sort(SortOption::new(
            SortKey::descending("number"),
            "Number",
            SortWords::Past,
            |r: &OrderRow| SortValue::Number(f64::from(r.number)),
        ))
        .sort(SortOption::new(
            SortKey::ascending("number"),
            "Number",
            SortWords::Past,
            |r: &OrderRow| SortValue::Number(f64::from(r.number)),
        ))
        .sort_both("due", "Due date", SortWords::Upcoming, |r: &OrderRow| {
            SortValue::Number(r.due.timestamp() as f64)
        })
        .sort(SortOption::new(
            SortKey::descending("total"),
            "Total",
            SortWords::Amount,
            |r: &OrderRow| SortValue::Number(r.total as f64),
        ))
        .sort(SortOption::new(
            SortKey::ascending("total"),
            "Total",
            SortWords::Amount,
            |r: &OrderRow| SortValue::Number(r.total as f64),
        ))
}

/// A search a sub page takes up when it shows next (the overview's "Show them").
struct PendingSearch(Option<(OrderFilter, FacetState)>);

impl Global for PendingSearch {}

/// Open the orders of `filter` due in `band`.
pub fn show_due(filter: OrderFilter, band: DueBand, cx: &mut App) {
    let mut state = FacetState::default();
    facets(filter, backend(cx).now()).toggle(
        &mut state,
        DUE_FACET,
        &FacetChoice::Band(band as usize),
    );
    show_search(filter, state, cx);
}

/// Open every late order.
pub fn show_late(cx: &mut App) {
    let filter = OrderFilter::All;
    let mut state = FacetState::default();
    facets(filter, backend(cx).now()).toggle(&mut state, LATE_FACET, &FacetChoice::Flag(true));
    show_search(filter, state, cx);
}

fn show_search(filter: OrderFilter, state: FacetState, cx: &mut App) {
    cx.set_global(PendingSearch(Some((filter, state))));
    navigate(Route::Orders { filter, open: None }, cx);
    cx.refresh_windows();
}

/// When an order is due, red while it is late.
fn due_column() -> Column<OrderRow> {
    Column::formatted("due", "Due", |r: &OrderRow, f| Some(f.date(&local(&r.due))))
        .tone(|r: &OrderRow| if r.late { Tone::Bad } else { Tone::Normal })
        .detail(|r: &OrderRow, f| {
            r.late.then(|| {
                let mut late = f.plural(r.days_late, "day late", "days late");
                late.tone = Tone::Bad;
                late
            })
        })
        .sort_by(|r: &OrderRow| SortValue::Number(r.due.timestamp() as f64))
        .note("When the order is promised. Red once it is late and not yet delivered.")
        .width(Width::Fit)
        .priority(70)
}

fn columns() -> Vec<Column<OrderRow>> {
    vec![
        Column::text("number", "Order", |r: &OrderRow| {
            Some(r.number.to_string().into())
        })
        .sort_by(|r: &OrderRow| SortValue::Number(f64::from(r.number)))
        .numeric(true)
        .width(Width::px(80.))
        .priority(100),
        Column::text("customer", "Customer", |r: &OrderRow| {
            Some(r.customer.clone().into())
        })
        .width(Width::fr_min(2., 140.))
        .priority(90),
        Column::text("status", "Status", |r: &OrderRow| {
            Some(r.status.label().into())
        })
        .tone(|r: &OrderRow| status_tone(r.status))
        .badge()
        .sort_by(|r: &OrderRow| SortValue::Number(r.status as u8 as f64))
        .width(Width::Fit)
        .priority(60),
        due_column(),
        Column::number(
            "total",
            "Total",
            |r: &OrderRow| Some(r.total as f64),
            |v, f| money(f, v.round() as i64),
        )
        .total(Total::Sum)
        .width(Width::Fit)
        .priority(80),
        Column::formatted("updated", "Last change", |r: &OrderRow, f| {
            Some(f.age(&local(&r.updated)).text)
        })
        .sort_by(|r: &OrderRow| SortValue::Number(r.updated.timestamp() as f64))
        .width(Width::Fit)
        .hidden()
        .priority(20),
    ]
}

pub struct OrdersPage {
    filter: OrderFilter,
    open: Option<OrderNumber>,
    list: LoadState<Vec<OrderRow>>,
    /// Each sub page's search, filters and sort, as the user left them.
    searches: HashMap<OrderFilter, Entity<SearchBar<OrderRow>>>,
    table: Entity<Table<OrderRow>>,
    split: Entity<ListDetailState>,
    /// Each sub page's columns, as the user left them.
    views: HashMap<OrderFilter, ViewState>,
    /// Deleted and waiting out the undo window: hidden from the table meanwhile.
    hidden: Vec<OrderNumber>,
    detail: Option<LoadState<OrderDetail>>,
    /// A status change is on its way.
    busy: bool,
    /// The outcome of the last action, for the status line.
    message: Option<(Tone, String)>,
    _list: Task<()>,
    _detail: Task<()>,
    _stale: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl OrdersPage {
    pub fn new(filter: OrderFilter, open: Option<OrderNumber>, cx: &mut Context<'_, Self>) -> Self {
        let table = cx.new(|cx| {
            let mut table = Table::new("orders", columns(), Vec::new(), cx)
                .totals(true)
                .label("Orders");
            table.set_loading(Some(LOADING_ROWS), cx);
            table
        });
        let split = cx.new(|_| ListDetailState::new(px(420.)));
        let subscriptions = vec![
            cx.subscribe(&table, |this, _, event: &TableEvent, cx| {
                this.on_table(event, cx)
            }),
            cx.observe(&split, |_, _, cx| cx.notify()),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        ];
        let mut page = Self {
            filter,
            open,
            list: LoadState::new(),
            searches: HashMap::new(),
            table,
            split,
            views: HashMap::new(),
            hidden: Vec::new(),
            detail: None,
            busy: false,
            message: None,
            _list: Task::ready(()),
            _detail: Task::ready(()),
            _stale: Task::ready(()),
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    /// Follow the route: another sub page or another order.
    pub fn show(
        &mut self,
        filter: OrderFilter,
        open: Option<OrderNumber>,
        cx: &mut Context<'_, Self>,
    ) {
        if filter != self.filter {
            let view = self.table.read(cx).current_view().clone();
            self.views.insert(self.filter, view);
            let view = self.views.get(&filter).cloned().unwrap_or_default();
            self.table.update(cx, |t, cx| t.set_view_state(view, cx));
            self.filter = filter;
            // Another sub page's orders: nothing of this one's stays.
            self.list = LoadState::new();
            self.load_list(cx);
        }
        if open != self.open {
            self.open = open;
            self.load_detail(cx);
        }
        self.sync_selection(cx);
        cx.notify();
    }

    /// The table's selection and the detail pane follow the open order.
    fn sync_selection(&mut self, cx: &mut Context<'_, Self>) {
        let open = self.open;
        self.table.update(cx, |t, cx| {
            let at = open.and_then(|n| t.rows().iter().position(|r| r.number == n));
            if t.selected() != at {
                t.select(at, cx);
            }
        });
        self.split.update(cx, |s, cx| {
            s.select(open.map(|n| SharedString::from(n.to_string())), cx)
        });
    }

    fn on_table(&mut self, event: &TableEvent, cx: &mut Context<'_, Self>) {
        let (TableEvent::Selected(Some(row)) | TableEvent::Activated(row)) = event else {
            return;
        };
        let number = self.table.read(cx).rows().get(*row).map(|r| r.number);
        if number.is_some() && number != self.open {
            navigate(self.route(number), cx);
        }
    }

    /// The orders the breadcrumb switches between: those in the table.
    pub fn crumb_orders(&self, cx: &App) -> Vec<OrderNumber> {
        self.table
            .read(cx)
            .rows()
            .iter()
            .map(|r| r.number)
            .collect()
    }

    /// The order selected in the table.
    #[cfg(test)]
    pub fn selected(&self, cx: &App) -> Option<OrderNumber> {
        self.table.read(cx).selected_row().map(|r| r.number)
    }

    /// The orders in the table, in its order.
    #[cfg(test)]
    pub fn rows(&self, cx: &App) -> Vec<OrderRow> {
        self.table.read(cx).rows().to_vec()
    }

    /// The search of the sub page showing, once drawn.
    #[cfg(test)]
    pub fn search(&self) -> Option<Entity<SearchBar<OrderRow>>> {
        self.searches.get(&self.filter).cloned()
    }

    /// Turn on a few filters and open the Filters panel (`--open filters`).
    pub fn show_filters(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let search = self.search_bar(window, cx);
        let mut state = FacetState::default();
        let facets = facets(self.filter, backend(cx).now());
        for status in [OrderStatus::Confirmed, OrderStatus::InProgress] {
            facets.toggle(
                &mut state,
                STATUS_FACET,
                &FacetChoice::Value(status.label().into()),
            );
        }
        facets.toggle(&mut state, 2, &FacetChoice::Band(1));
        search.update(cx, |s, cx| {
            s.set_state(state, window, cx);
            s.open_panel(window, cx);
        });
        self.apply_search(cx);
    }

    /// The order shows alone (a narrow window): the title bar has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.load_list(cx);
        self.load_detail(cx);
    }

    fn load_list(&mut self, cx: &mut Context<'_, Self>) {
        if self.list.data().is_none() {
            self.table
                .update(cx, |t, cx| t.set_loading(Some(LOADING_ROWS), cx));
            if let Some(search) = self.searches.get(&self.filter) {
                search.update(cx, |s, cx| s.set_loading(true, cx));
            }
        }
        let request = backend(cx).orders(self.filter);
        self._list = load(self, |p| &mut p.list, request, Self::apply_rows, cx);
    }

    /// Give the sub page's search the list, less the orders waiting out their undo
    /// window, and the table what the search leaves, in its sort.
    fn apply_rows(&mut self, cx: &mut Context<'_, Self>) {
        let Some(rows) = self.list.data() else {
            return;
        };
        let rows: Vec<OrderRow> = rows
            .iter()
            .filter(|r| !self.hidden.contains(&r.number))
            .cloned()
            .collect();
        if let Some(search) = self.searches.get(&self.filter).cloned() {
            search.update(cx, |s, cx| s.set_rows(rows, cx));
            self.apply_search(cx);
        }
    }

    /// The table shows what the search leaves, sorted as the search says.
    fn apply_search(&mut self, cx: &mut Context<'_, Self>) {
        let Some(search) = self.searches.get(&self.filter).cloned() else {
            return;
        };
        let (rows, sort) = {
            let search = search.read(cx);
            let sort = search
                .facets()
                .current_sort(search.state())
                .map(|o| o.key.clone());
            (search.matching_rows(), sort)
        };
        let loaded = self.list.data().is_some();
        self.table.update(cx, |t, cx| {
            let mut view = t.current_view().clone();
            view.sort = sort.into_iter().collect();
            t.set_view_state(view, cx);
            t.set_rows(rows, cx);
            if loaded {
                t.set_loading(None, cx);
            }
        });
        self.sync_selection(cx);
        cx.notify();
    }

    /// The sub page's search, made the first time it shows, and the search the
    /// overview asked for, if it is for this sub page.
    fn search_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SearchBar<OrderRow>> {
        let filter = self.filter;
        let search = match self.searches.get(&filter) {
            Some(search) => search.clone(),
            None => {
                let now = backend(cx).now();
                let search = cx.new(|cx| {
                    let mut bar = SearchBar::new(
                        format!("orders-search-{}", filter.label()),
                        facets(filter, now),
                        Vec::new(),
                        window,
                        cx,
                    );
                    bar.set_loading(true, cx);
                    bar
                });
                self._subscriptions
                    .push(cx.subscribe(&search, |this, _, _: &SearchEvent, cx| {
                        this.apply_search(cx)
                    }));
                self.searches.insert(filter, search.clone());
                self.apply_rows(cx);
                search
            }
        };
        let pending = cx
            .try_global::<PendingSearch>()
            .and_then(|p| p.0.clone())
            .filter(|(f, _)| *f == filter);
        if let Some((_, state)) = pending {
            cx.set_global(PendingSearch(None));
            search.update(cx, |s, cx| s.set_state(state, window, cx));
            self.apply_search(cx);
        }
        search
    }

    fn load_detail(&mut self, cx: &mut Context<'_, Self>) {
        let Some(number) = self.open else {
            self.detail = None;
            self._detail = Task::ready(());
            return;
        };
        let same = self
            .detail
            .as_ref()
            .and_then(LoadState::data)
            .is_some_and(|d| d.order.number == number);
        if !same {
            self.detail = Some(LoadState::new());
        }
        let request = backend(cx).order(number);
        self._detail = load(
            self,
            |p| p.detail.get_or_insert_with(LoadState::new),
            request,
            |_, _| {},
            cx,
        );
    }

    fn route(&self, open: Option<OrderNumber>) -> Route {
        Route::Orders {
            filter: self.filter,
            open,
        }
    }

    fn set_status(&mut self, number: OrderNumber, status: OrderStatus, cx: &mut Context<'_, Self>) {
        self.busy = true;
        self.message = None;
        let request = backend(cx).set_status(number, status);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                this.message = Some(match result {
                    Ok(_) => (
                        Tone::Good,
                        format!("Order {number} is now {}.", status.label().to_lowercase()),
                    ),
                    Err(error) => (Tone::Bad, error.to_string()),
                });
                changed(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Delete an order at once, with Undo in a toast while the backend keeps it.
    pub fn delete(&mut self, number: OrderNumber, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (remove, restore) = (cx.entity().downgrade(), cx.entity().downgrade());
        Removal::new(
            format!("Delete order {number}"),
            format!("Order {number} deleted"),
        )
        .on_remove(move |_, cx| {
            remove.update(cx, |this, cx| this.remove(number, cx)).ok();
        })
        .on_restore(move |_, cx| {
            restore.update(cx, |this, cx| this.restore(number, cx)).ok();
        })
        // Nothing to commit: the backend forgets a deleted order when its undo window
        // closes.
        .run(Guard::Undo, window, cx);
    }

    /// Delete the open order, or the first in the table: `--open delete-toast`.
    pub fn delete_open_or_first(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let number = self
            .open
            .or_else(|| self.table.read(cx).rows().first().map(|r| r.number));
        if let Some(number) = number {
            self.delete(number, window, cx);
        }
    }

    /// Delete the order selected in the table (the Delete key).
    fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let selected = self.table.read(cx).selected_row().map(|r| r.number);
        if let Some(number) = selected {
            self.delete(number, window, cx);
        }
    }

    fn remove(&mut self, number: OrderNumber, cx: &mut Context<'_, Self>) {
        self.hidden.push(number);
        self.message = None;
        self.apply_rows(cx);
        if self.open == Some(number) {
            navigate(self.route(None), cx);
        }
        let request = backend(cx).delete_order(number);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update(cx, |this, cx| match result {
                Ok(_) => changed(cx),
                Err(error) => {
                    this.hidden.retain(|n| *n != number);
                    this.message = Some((Tone::Bad, error.to_string()));
                    this.apply_rows(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn restore(&mut self, number: OrderNumber, cx: &mut Context<'_, Self>) {
        let request = backend(cx).undo_delete(number);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update(cx, |this, cx| {
                this.hidden.retain(|n| *n != number);
                match result {
                    Ok(order) => navigate(this.route(Some(order.number)), cx),
                    Err(error) => this.message = Some((Tone::Bad, error.to_string())),
                }
                changed(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Delete every delivered order older than a year, after a dialog naming how many.
    pub fn delete_stale(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.message = None;
        let request = backend(cx).stale_delivered();
        self._stale = cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(numbers) if numbers.is_empty() => {
                    Toast::new("No delivered orders are older than a year").show(window, cx)
                }
                Ok(numbers) => this.confirm_stale(numbers, window, cx),
                Err(error) => {
                    this.message = Some((Tone::Bad, error.to_string()));
                    cx.notify();
                }
            })
            .ok();
        });
    }

    fn confirm_stale(
        &mut self,
        numbers: Vec<OrderNumber>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let f = Format::of(cx);
        let orders = f.plural(numbers.len(), "delivered order", "delivered orders");
        let page = cx.entity().downgrade();
        Removal::new(format!("Delete {orders}"), format!("{orders} deleted"))
            .consequence(
                "Each was delivered more than a year ago. They go for good, with their \
                 lines, and stop counting in their customers' totals.",
            )
            .keep("Keep them")
            .on_commit(move |_, cx| {
                let numbers = numbers.clone();
                page.update(cx, |this, cx| this.delete_many(numbers, cx))
                    .ok();
            })
            .run(Guard::Confirm, window, cx);
    }

    fn delete_many(&mut self, numbers: Vec<OrderNumber>, cx: &mut Context<'_, Self>) {
        let request = backend(cx).delete_orders(numbers);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update(cx, |this, cx| {
                let f = Format::of(cx);
                this.message = Some(match result {
                    Ok(n) => (
                        Tone::Good,
                        format!(
                            "{} deleted.",
                            f.plural(n, "delivered order", "delivered orders")
                        ),
                    ),
                    Err(error) => (Tone::Bad, error.to_string()),
                });
                changed(cx);
            })
            .ok();
        })
        .detach();
    }

    fn header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        bar(cx)
            .child(div().truncate().type_heading().child(heading(self.filter)))
            .child(div().flex_1())
            .child(
                Button::new("orders-new", "New order")
                    .icon(icon(Icon::Add))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(NewOrder), cx)),
            )
            .child(self.actions_menu(cx))
            .child(self.view_menu(cx))
            .into_any_element()
    }

    /// The Orders menu: what acts on many orders.
    fn actions_menu(&self, cx: &mut Context<'_, Self>) -> MenuButton {
        let page = cx.entity().downgrade();
        MenuButton::new("orders-actions", "Orders", move |_, cx| {
            let (refresh, stale) = (page.clone(), page.clone());
            Menu::new()
                .item(
                    MenuItem::new("New order")
                        .shortcut_for(&NewOrder, cx)
                        .on_select(|window, cx| window.dispatch_action(Box::new(NewOrder), cx)),
                )
                .item(MenuItem::new("Refresh").on_select(move |_, cx| {
                    refresh.update(cx, |this, cx| this.load(cx)).ok();
                }))
                .separator()
                .item(
                    MenuItem::new("Delete all delivered orders older than a year")
                        .destructive()
                        .on_select(move |window, cx| {
                            stale
                                .update(cx, |this, cx| this.delete_stale(window, cx))
                                .ok();
                        }),
                )
        })
    }

    /// The View menu: the columns of this sub page (the sort is the search's).
    fn view_menu(&self, _cx: &mut Context<'_, Self>) -> MenuButton {
        let table = self.table.downgrade();
        MenuButton::new("orders-view", "View", move |_, cx| {
            let Some(table) = table.upgrade() else {
                return Menu::new();
            };
            let view = table.read(cx).current_view().clone();
            let updated_shown = table
                .read(cx)
                .columns()
                .iter()
                .find(|c| c.key().as_ref() == "updated")
                .is_some_and(|c| view.is_visible(c));
            let (show, reset) = (table.clone(), table.clone());
            Menu::new()
                .item(
                    MenuItem::new("Show last change")
                        .toggle(updated_shown)
                        .on_select(move |_, cx| {
                            show.update(cx, |t, cx| {
                                let mut view = t.current_view().clone();
                                if let Some(c) =
                                    t.columns().iter().find(|c| c.key().as_ref() == "updated")
                                {
                                    view.set_visible(c, !updated_shown);
                                }
                                t.set_view_state(view, cx);
                            });
                        }),
                )
                .item(
                    MenuItem::new("Reset columns")
                        .disabled(view.columns_are_default())
                        .on_select(move |_, cx| {
                            reset.update(cx, |t, cx| {
                                let mut view = t.current_view().clone();
                                view.reset_columns();
                                t.set_view_state(view, cx);
                            });
                        }),
                )
        })
    }

    /// The context menu of the selected row (a right click selects the row first).
    fn row_menu(&self, page: WeakEntity<Self>, cx: &App) -> Menu {
        let Some(row) = self.table.read(cx).selected_row().cloned() else {
            return Menu::new();
        };
        let number = row.number;
        let route = self.route(Some(number));
        let (ready, delete) = (page.clone(), page);
        Menu::new()
            .item(
                MenuItem::new("Open")
                    .shortcut("Enter")
                    .on_select(move |_, cx| navigate(route.clone(), cx)),
            )
            .item(
                MenuItem::new("Mark as ready")
                    .disabled(!row.status.is_open())
                    .on_select(move |_, cx| {
                        ready
                            .update(cx, |this, cx| {
                                this.set_status(number, OrderStatus::Ready, cx)
                            })
                            .ok();
                    }),
            )
            .item(MenuItem::new("Copy number").on_select(move |window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(number.to_string()));
                Toast::new(format!("Order number {number} copied")).show(window, cx);
            }))
            .item(
                MenuItem::new("Delete")
                    .shortcut_for(&DeleteOrder, cx)
                    .destructive()
                    .on_select(move |window, cx| {
                        delete
                            .update(cx, |this, cx| this.delete(number, window, cx))
                            .ok();
                    }),
            )
    }

    /// The table, with its rows' context menu and Delete for the selected row.
    fn table_view(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let page = cx.entity().downgrade();
        let element = div()
            .id("orders-table")
            .key_context(TABLE_CONTEXT)
            .flex()
            .flex_col()
            .size_full()
            .on_action(
                cx.listener(|this, _: &DeleteOrder, window, cx| this.delete_selected(window, cx)),
            )
            .child(self.table.clone());
        context_menu(element, window, move |_, cx| {
            let Some(entity) = page.upgrade() else {
                return Menu::new();
            };
            entity.read(cx).row_menu(page.clone(), cx)
        })
    }

    /// What the list shows once loaded: the table, or why it is empty.
    fn list_body(
        &self,
        search: &Entity<SearchBar<OrderRow>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let (matches, all, narrowed) = {
            let s = search.read(cx);
            (s.matches().len(), s.rows().len(), s.state().is_narrowed())
        };
        let padding = tokens(cx).metrics.padding;
        if matches > 0 || self.list.data().is_none() {
            return self.table_view(window, cx);
        }
        let empty = if narrowed {
            let search = search.clone();
            EmptyState::no_matches("orders-none", "No orders match these filters")
                .body(format!(
                    "Clear them to see all {}.",
                    f.plural(all, "order", "orders").text
                ))
                .on_clear(move |_, window, cx| search.update(cx, |s, cx| s.clear(window, cx)))
        } else {
            let (title, body) = match self.filter {
                OrderFilter::Ready => (
                    "No orders are ready",
                    "Orders show up here once they are made, ready to deliver.",
                ),
                OrderFilter::Delivered => (
                    "No orders delivered yet",
                    "Orders show up here once they are handed over.",
                ),
                _ => (
                    "No orders yet",
                    "Orders you take show up here, the newest first.",
                ),
            };
            EmptyState::nothing_yet("orders-none", title)
                .icon(Icon::Document)
                .body(body)
                .action("New order", |_, window, cx| {
                    window.dispatch_action(Box::new(NewOrder), cx)
                })
        };
        div().p(padding).child(empty).into_any_element()
    }

    fn detail_pane(&self, number: OrderNumber, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let detail = self.detail.as_ref();
        let actions = detail.and_then(LoadState::data).map(|d| {
            let status = d.order.status;
            div()
                .flex()
                .gap(space::S8)
                .children(status.next().map(|next| {
                    Button::new(
                        "order-advance",
                        format!("Mark {}", next.label().to_lowercase()),
                    )
                    .icon(icon(Icon::Done))
                    .loading(self.busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_status(number, next, cx)))
                }))
                .child(
                    Button::icon_only("order-delete", icon(Icon::Delete))
                        .disabled(self.busy)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.delete(number, window, cx)),
                        ),
                )
                .child(
                    Button::icon_only("order-close", icon(Icon::Close))
                        .on_click(cx.listener(|this, _, _, cx| navigate(this.route(None), cx))),
                )
                .into_any_element()
        });
        let page = cx.entity().downgrade();
        let now = backend(cx).now();
        let body = match detail {
            None => skeleton_detail().into_any_element(),
            Some(state) => state
                .view("order")
                .skeleton(skeleton_detail)
                .on_retry(move |_, _, cx| {
                    page.update(cx, |this, cx| this.load_detail(cx)).ok();
                })
                .on_settings(open_settings)
                .data(|d| order_detail(d, now, &f, cx))
                .render(cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(detail_header(format!("Order {number}"), actions, cx))
            .child(
                scroll_area("order-detail").child(
                    div()
                        .p(tokens(cx).metrics.padding)
                        .flex()
                        .flex_col()
                        .gap(space::S16)
                        .child(body),
                ),
            )
            .into_any_element()
    }
}

/// An order's detail while it loads: its facts, its lines.
fn skeleton_detail() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(space::S16)
        .child(skeleton_facts(4))
        .child(skeleton(px(120.), px(14.)))
        .child(skeleton_rows(3))
}

fn order_detail(d: &OrderDetail, now: DateTime<Utc>, f: &Format, cx: &App) -> AnyElement {
    let order = &d.order;
    let customer = d.customer.id;
    let mut due: Formatted = f.date(&local(&order.due));
    if order.is_late(now) {
        due.tone = Tone::Bad;
    }
    let mut status = Formatted::from(order.status.label());
    status.tone = status_tone(order.status);
    div()
        .flex()
        .flex_col()
        .gap(space::S16)
        .child(facts(
            [
                Fact::new("Customer", d.customer.name.clone()),
                Fact::new("Status", status),
                Fact::new("Due", due),
                Fact::new("Total", money(f, order.total())),
            ],
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .child(section_header(
                    "Lines",
                    Some(f.count(d.lines.len()).text.into()),
                    cx,
                ))
                .children(d.lines.iter().map(|l| {
                    DataRow::new(l.product.clone(), money(f, l.total)).detail(format!(
                        "{} at {}",
                        f.count(l.quantity),
                        money(f, l.unit_price)
                    ))
                }))
                .child(DataRow::new("Total", money(f, order.total()))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(section_header("History", None, cx))
                .child(DataRow::new("Taken", f.date_time(&local(&order.created))))
                .child(DataRow::new(
                    "Last change",
                    f.age(&local(&order.updated)).text,
                )),
        )
        .child(
            div().flex().child(
                Button::new("order-customer", "Open customer")
                    .icon(icon(Icon::Person))
                    .variant(ButtonVariant::Outline)
                    .on_click(move |_, _, cx| {
                        navigate(
                            Route::Customers(Some((customer, CustomerView::Overview))),
                            cx,
                        )
                    }),
            ),
        )
        .into_any_element()
}

impl Render for OrdersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let search = self.search_bar(window, cx);
        if let Shown::Failed(problem) = self.list.shown(cx) {
            let page = cx.entity().downgrade();
            return div()
                .size_full()
                .child(
                    FailedPage::new("orders-failed", heading(self.filter), problem.clone())
                        .on_retry(move |_, _, cx| {
                            page.update(cx, |this, cx| this.load_list(cx)).ok();
                        })
                        .on_settings(open_settings),
                )
                .into_any_element();
        }
        let header = self.header(cx);
        let message = self.message.as_ref().map(|(tone, text)| {
            div()
                .px(space::S12)
                .py(space::S4)
                .border_b_1()
                .border_color(tokens(cx).color.role.divider)
                .child(status_text(*tone, text.clone(), cx))
        });
        let body = self.list_body(&search, window, cx);
        let table = self.table.clone();
        let list = self
            .list
            .view("orders-list")
            .skeleton(move || div().size_full().child(table))
            .data(move |_| body)
            .render(cx);
        let detail = self.open.map(|number| self.detail_pane(number, cx));
        let t = tokens(cx);
        let page = div()
            .key_context(CONTEXT)
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .children(message)
            .child(
                div()
                    .px(t.metrics.padding)
                    .py(space::S8)
                    .border_b_1()
                    .border_color(t.color.role.divider)
                    .child(search.clone()),
            )
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("orders-split", &self.split, list)
                        .detail(detail)
                        .empty(div().p(t.metrics.padding).child(empty_state(
                            "No order open",
                            "Pick an order to see its lines and history here.",
                            cx,
                        ))),
                ),
            );
        SearchBar::scope(&search, page).into_any_element()
    }
}
