//! Orders: a table of the orders on a sub page (open, ready, delivered; Orders itself
//! is all of them) under its search and filters, with the open order in a pane beside
//! it: its header moves its status on (the primary action), the rest is in its menu
//! (Open customer, Copy number, Delete last, with Undo while the backend keeps it).
//! The page's header says when the list is refreshing, how old it is, or that its
//! refresh failed, with Try again right after. Each sub page keeps its own search,
//! filters and sort.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use veelume_kit::format::{Currency, Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FocusHandle, Global, SharedString,
    Subscription, Task, WeakEntity, Window, div, px,
};
use veelume_kit::keyboard::keystroke_text;
use veelume_kit::l10n::{self, Texts};
use veelume_kit::overlay::{Guard, Menu, MenuButton, MenuItem, Removal, Toast, context_menu};
use veelume_kit::parts::search::{Choice as FacetChoice, Pick};
use veelume_kit::parts::{
    Button, Column, DataRow, EmptyState, Facet, FacetState, Facets, Fact, FailedPage, Icon,
    ListDetail, ListDetailState, LoadState, PaneAction, PaneHeader, SearchBar, SearchEvent, Shown,
    SortKey, SortOption, SortValue, SortWords, Table, TableEvent, Tone, Total, TypeScale as _,
    ViewState, Width, bar, empty_state, facts, icon, scroll_area, section, section_header,
    skeleton, skeleton_facts, skeleton_rows, toned_badge, toolbar,
};
use veelume_kit::{Breakpoint, space, tokens};

use super::{count_of, load, local, money, open_settings, order_name};
use crate::app::navigate;
use crate::backend::{OrderDetail, OrderFilter, OrderRow, Revision, backend, changed};
use crate::keys::{DeleteOrder, NewOrder};
use crate::model::{OrderNumber, OrderStatus};
use crate::route::{CustomerView, Route};

/// Skeleton rows while the list loads.
const LOADING_ROWS: usize = 12;

/// Past this, the page's header says how old the list is.
const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(15 * 60);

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
fn heading(filter: OrderFilter, t: Texts) -> String {
    tr!(t, "orders-heading", filter = filter.id())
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

    fn label(self, t: Texts) -> String {
        match self {
            DueBand::Earlier => tr!(t, "due-earlier"),
            DueBand::ThisWeek => tr!(t, "due-this-week"),
            DueBand::NextWeek => tr!(t, "due-next-week"),
            DueBand::Later => tr!(t, "due-later"),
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

/// The orders' scope on a sub page, in `f`'s language: words search the number and
/// the customer; the facets are the statuses the sub page holds, when it is due (days
/// from `now`), the total and whether it is late.
pub fn facets(filter: OrderFilter, now: DateTime<Utc>, f: &Format) -> Facets<OrderRow> {
    let t = f.texts();
    let euros = |n: i64| f.money(n, &WHOLE_EUROS);
    let statuses: Vec<String> = OrderStatus::ALL
        .into_iter()
        .filter(|s| filter.admits(*s))
        .map(|s| s.label(t))
        .collect();
    Facets::new(
        tr!(t, "orders-search"),
        tr!(t, "noun-order"),
        tr!(t, "noun-orders"),
    )
    .text(|r: &OrderRow| r.number.to_string().into())
    .text(|r: &OrderRow| r.customer.clone().into())
    .facet(
        Facet::any("status", tr!(t, "orders-status"), move |r: &OrderRow| {
            r.status.label(t).into()
        })
        .values(statuses),
    )
    .facet(
        DueBand::ALL
            .into_iter()
            .fold(
                Facet::range("due", tr!(t, "orders-due"), |r: &OrderRow| {
                    Some(r.due_in_days)
                }),
                |facet, band| {
                    let (from, to) = band.days();
                    facet.band(band.label(t), from, to)
                },
            )
            .format(move |days, f| {
                f.date(&local(
                    &(now + chrono::Duration::seconds((days * 86_400.) as i64)),
                ))
            }),
    )
    .facet(
        Facet::range("total", tr!(t, "order-total"), |r: &OrderRow| {
            Some(r.total as f64 / 100.)
        })
        .band(
            tr!(t, "orders-total-under", amount = euros(500)),
            None,
            Some(500.),
        )
        .band(
            f.range_of(&euros(500), &euros(2_000)).text,
            Some(500.),
            Some(2_000.),
        )
        .band(
            tr!(t, "orders-total-over", amount = euros(2_000)),
            Some(2_000.),
            None,
        )
        .format(|v, f| f.money(v.round() as i64, &WHOLE_EUROS)),
    )
    .facet(
        Facet::yes_no("late", tr!(t, "orders-late"), |r: &OrderRow| r.late)
            .words(tr!(t, "orders-late"), tr!(t, "orders-on-time")),
    )
    .sort(SortOption::new(
        SortKey::descending("number"),
        tr!(t, "orders-number"),
        SortWords::Past,
        |r: &OrderRow| SortValue::Number(f64::from(r.number)),
    ))
    .sort(SortOption::new(
        SortKey::ascending("number"),
        tr!(t, "orders-number"),
        SortWords::Past,
        |r: &OrderRow| SortValue::Number(f64::from(r.number)),
    ))
    .sort_both(
        "due",
        tr!(t, "orders-due-date"),
        SortWords::Upcoming,
        |r: &OrderRow| SortValue::Number(r.due.timestamp() as f64),
    )
    .sort(SortOption::new(
        SortKey::descending("total"),
        tr!(t, "order-total"),
        SortWords::Amount,
        |r: &OrderRow| SortValue::Number(r.total as f64),
    ))
    .sort(SortOption::new(
        SortKey::ascending("total"),
        tr!(t, "order-total"),
        SortWords::Amount,
        |r: &OrderRow| SortValue::Number(r.total as f64),
    ))
}

/// A search state's picked statuses, said in `to`'s words instead of `from`'s.
fn restate(mut state: FacetState, from: Texts, to: Texts) -> FacetState {
    for filter in &mut state.filters {
        if let (true, Pick::Values(values)) = (filter.facet == "status", &mut filter.pick) {
            for value in values.iter_mut() {
                if let Some(status) = OrderStatus::ALL
                    .into_iter()
                    .find(|s| s.label(from) == *value)
                {
                    *value = status.label(to);
                }
            }
        }
    }
    state
}

/// A search a sub page takes up when it shows next (the overview's "Show them").
struct PendingSearch(Option<(OrderFilter, FacetState)>);

impl Global for PendingSearch {}

/// Open the orders of `filter` due in `band`.
pub fn show_due(filter: OrderFilter, band: DueBand, cx: &mut App) {
    let mut state = FacetState::default();
    facets(filter, backend(cx).now(), &Format::of(cx)).toggle(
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
    facets(filter, backend(cx).now(), &Format::of(cx)).toggle(
        &mut state,
        LATE_FACET,
        &FacetChoice::Flag(true),
    );
    show_search(filter, state, cx);
}

fn show_search(filter: OrderFilter, state: FacetState, cx: &mut App) {
    cx.set_global(PendingSearch(Some((filter, state))));
    navigate(Route::Orders { filter, open: None }, cx);
    cx.refresh_windows();
}

/// When an order is due, red while it is late.
fn due_column(t: Texts) -> Column<OrderRow> {
    Column::formatted("due", tr!(t, "orders-due"), |r: &OrderRow, f| {
        Some(f.date(&local(&r.due)))
    })
    .tone(|r: &OrderRow| if r.late { Tone::Bad } else { Tone::Normal })
    .detail(|r: &OrderRow, f| {
        r.late.then(|| {
            let mut late = Formatted::from(tr!(f, "orders-days-late", count = r.days_late));
            late.tone = Tone::Bad;
            late
        })
    })
    .sort_by(|r: &OrderRow| SortValue::Number(r.due.timestamp() as f64))
    .note(tr!(t, "orders-due-note"))
    .width(Width::Fit)
    .priority(70)
}

fn columns(t: Texts) -> Vec<Column<OrderRow>> {
    vec![
        Column::text("number", tr!(t, "orders-order"), |r: &OrderRow| {
            Some(r.number.to_string().into())
        })
        .sort_by(|r: &OrderRow| SortValue::Number(f64::from(r.number)))
        .numeric(true)
        .width(Width::px(80.))
        .priority(100),
        Column::text("customer", tr!(t, "new-order-customer"), |r: &OrderRow| {
            Some(r.customer.clone().into())
        })
        .width(Width::fr_min(2., 140.))
        .priority(90),
        Column::text("status", tr!(t, "orders-status"), move |r: &OrderRow| {
            Some(r.status.label(t).into())
        })
        .tone(|r: &OrderRow| status_tone(r.status))
        .badge()
        .sort_by(|r: &OrderRow| SortValue::Number(r.status as u8 as f64))
        .width(Width::Fit)
        .priority(60),
        due_column(t),
        Column::number(
            "total",
            tr!(t, "order-total"),
            |r: &OrderRow| Some(r.total as f64),
            |v, f| money(f, v.round() as i64),
        )
        .total(Total::Sum)
        .width(Width::Fit)
        .priority(80),
        Column::formatted(
            "updated",
            tr!(t, "orders-last-change"),
            |r: &OrderRow, f| Some(f.age(&local(&r.updated)).text),
        )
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
    /// The open order's More actions button, to open it from the keyboard.
    menu: FocusHandle,
    /// The language the words were built in, to say picked filters in the next one.
    words: Texts,
    _list: Task<()>,
    _detail: Task<()>,
    _stale: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl OrdersPage {
    pub fn new(filter: OrderFilter, open: Option<OrderNumber>, cx: &mut Context<'_, Self>) -> Self {
        let t = Texts::of(cx);
        let table = cx.new(|cx| {
            let mut table = Table::new("orders", columns(t), Vec::new(), cx)
                .totals(true)
                .label(tr!(t, "nav-orders"));
            table.set_loading(Some(LOADING_ROWS), cx);
            table
        });
        let split = cx.new(|_| ListDetailState::new(px(460.)));
        let subscriptions = vec![
            cx.subscribe(&table, |this, _, event: &TableEvent, cx| {
                this.on_table(event, cx)
            }),
            cx.observe(&split, |_, _, cx| cx.notify()),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
            l10n::observe(cx, |_: &mut Self, cx| cx.notify()),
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
            menu: cx.focus_handle(),
            words: t,
            _list: Task::ready(()),
            _detail: Task::ready(()),
            _stale: Task::ready(()),
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    /// The language changed (drawn next, with the window at hand): the columns, the
    /// table's name and each search's scope in the new words, picked statuses said
    /// in them too.
    fn reword(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (from, to) = (self.words, Texts::of(cx));
        if from.locale() == to.locale() {
            return;
        }
        self.words = to;
        self.table.update(cx, |table, cx| {
            table.set_columns(columns(to), cx);
            table.set_label(tr!(to, "nav-orders"), cx);
        });
        let now = backend(cx).now();
        let f = Format::of(cx);
        for (filter, search) in self.searches.clone() {
            let facets = facets(filter, now, &f);
            search.update(cx, |s, cx| {
                let state = restate(s.state().clone(), from, to);
                s.set_facets(facets, window, cx);
                s.set_state(state, window, cx);
            });
        }
        self.apply_rows(cx);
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

    /// The table's column names, in its order (tests).
    #[cfg(test)]
    pub fn column_labels(&self, cx: &App) -> Vec<String> {
        self.table
            .read(cx)
            .columns()
            .iter()
            .map(|c| c.label().to_string())
            .collect()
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
        let t = Texts::of(cx);
        let facets = facets(self.filter, backend(cx).now(), &Format::of(cx));
        for status in [OrderStatus::Confirmed, OrderStatus::InProgress] {
            facets.toggle(
                &mut state,
                STATUS_FACET,
                &FacetChoice::Value(status.label(t).into()),
            );
        }
        facets.toggle(&mut state, 2, &FacetChoice::Band(1));
        search.update(cx, |s, cx| {
            s.set_state(state, window, cx);
            s.open_panel(window, cx);
        });
        self.apply_search(cx);
    }

    /// Open the open order's More actions, as the keyboard does (`--open order-menu`).
    pub fn open_menu(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.menu.focus(window, cx);
        window.defer(cx, |window, cx| crate::app::press(window, cx, "enter"));
    }

    /// The order shows alone (a narrow window): its pane has Back.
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
                let f = Format::of(cx);
                let search = cx.new(|cx| {
                    let mut bar = SearchBar::new(
                        format!("orders-search-{}", filter.id()),
                        facets(filter, now, &f),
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

    /// Move an order on; a toast says how it went (feedback on what the user did).
    fn set_status(
        &mut self,
        number: OrderNumber,
        status: OrderStatus,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = true;
        let request = backend(cx).set_status(number, status);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                let t = Texts::of(cx);
                let text = match result {
                    Ok(_) => crate::model::Event::OrderMoved { number, status }.text(t),
                    Err(error) => error.message(t),
                };
                Toast::new(text).show(window, cx);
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
        let t = Texts::of(cx);
        let (remove, restore) = (cx.entity().downgrade(), cx.entity().downgrade());
        let name = order_name(number, t);
        Removal::new(
            tr!(t, "orders-delete-one", order = name.as_str()),
            tr!(t, "orders-deleted-one", order = name.as_str()),
        )
        .on_remove(move |window, cx| {
            remove
                .update(cx, |this, cx| this.remove(number, window, cx))
                .ok();
        })
        .on_restore(move |window, cx| {
            restore
                .update(cx, |this, cx| this.restore(number, window, cx))
                .ok();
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

    fn remove(&mut self, number: OrderNumber, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.hidden.push(number);
        self.apply_rows(cx);
        if self.open == Some(number) {
            navigate(self.route(None), cx);
        }
        let request = backend(cx).delete_order(number);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(_) => changed(cx),
                Err(error) => {
                    this.hidden.retain(|n| *n != number);
                    Toast::new(error.message(Texts::of(cx))).show(window, cx);
                    this.apply_rows(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn restore(&mut self, number: OrderNumber, window: &mut Window, cx: &mut Context<'_, Self>) {
        let request = backend(cx).undo_delete(number);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update_in(cx, |this, window, cx| {
                this.hidden.retain(|n| *n != number);
                match result {
                    Ok(order) => navigate(this.route(Some(order.number)), cx),
                    Err(error) => Toast::new(error.message(Texts::of(cx))).show(window, cx),
                }
                changed(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Delete every delivered order older than a year, after a dialog naming how many.
    pub fn delete_stale(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let request = backend(cx).stale_delivered();
        self._stale = cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = request.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(numbers) if numbers.is_empty() => {
                    Toast::new(tr!(cx, "orders-none-stale")).show(window, cx)
                }
                Ok(numbers) => this.confirm_stale(numbers, window, cx),
                Err(error) => Toast::new(error.message(Texts::of(cx))).show(window, cx),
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
        let t = Texts::of(cx);
        let count = numbers.len();
        let page = cx.entity().downgrade();
        Removal::new(
            tr!(t, "orders-delete-stale", count = count),
            tr!(t, "orders-deleted-stale", count = count),
        )
        .consequence(tr!(t, "orders-delete-stale-consequence"))
        .keep(tr!(t, "orders-keep-them"))
        .on_commit(move |window, cx| {
            let numbers = numbers.clone();
            page.update(cx, |this, cx| this.delete_many(numbers, window, cx))
                .ok();
        })
        .run(Guard::Confirm, window, cx);
    }

    fn delete_many(
        &mut self,
        numbers: Vec<OrderNumber>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let request = backend(cx).delete_orders(numbers);
        cx.spawn_in(window, async move |_, cx| {
            let result = request.await;
            cx.update(|window, cx| {
                let t = Texts::of(cx);
                let text = match result {
                    Ok(count) => crate::model::Event::OrdersDeleted { count }.text(t),
                    Err(error) => error.message(t),
                };
                Toast::new(text).show(window, cx);
                changed(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The page's header: its name, what the list's state says (refreshing, its age,
    /// a failed refresh with Try again), then New order and the page's menus.
    fn header(
        &self,
        status: Option<AnyElement>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        // On a phone New order keeps its icon alone, and the title gives way.
        let compact = Breakpoint::of(window).is_compact();
        let new = if compact {
            Button::icon_only("orders-new", icon(Icon::Add)).tooltip(tr!(cx, "new-order"))
        } else {
            Button::new("orders-new", tr!(cx, "new-order")).icon(icon(Icon::Add))
        };
        bar(cx)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .type_heading()
                    .child(heading(self.filter, Texts::of(cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .debug_selector(|| "orders-status".into())
                    .children(status),
            )
            .child(new.on_click(|_, window, cx| window.dispatch_action(Box::new(NewOrder), cx)))
            .child(self.actions_menu(cx))
            .child(self.view_menu(cx))
            .into_any_element()
    }

    /// The Orders menu: what acts on many orders.
    fn actions_menu(&self, cx: &mut Context<'_, Self>) -> MenuButton {
        let page = cx.entity().downgrade();
        MenuButton::new("orders-actions", tr!(cx, "nav-orders"), move |_, cx| {
            let (refresh, stale) = (page.clone(), page.clone());
            Menu::new()
                .item(
                    MenuItem::new(tr!(cx, "new-order"))
                        .shortcut_for(&NewOrder, cx)
                        .on_select(|window, cx| window.dispatch_action(Box::new(NewOrder), cx)),
                )
                .item(
                    MenuItem::new(tr!(cx, "keys-refresh")).on_select(move |_, cx| {
                        refresh.update(cx, |this, cx| this.load(cx)).ok();
                    }),
                )
                .separator()
                .item(
                    MenuItem::new(tr!(cx, "palette-delete-stale"))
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
    fn view_menu(&self, cx: &mut Context<'_, Self>) -> MenuButton {
        let table = self.table.downgrade();
        MenuButton::new("orders-view", tr!(cx, "orders-view"), move |_, cx| {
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
                    MenuItem::new(tr!(cx, "orders-show-last-change"))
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
                    MenuItem::new(tr!(cx, "orders-reset-columns"))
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
                MenuItem::new(tr!(cx, "orders-open-order"))
                    .shortcut(keystroke_text(
                        "enter",
                        &veelume_kit::keyboard::KeyNames::of(cx),
                    ))
                    .on_select(move |_, cx| navigate(route.clone(), cx)),
            )
            .item(
                MenuItem::new(tr!(cx, "orders-mark", status = "ready"))
                    .disabled(!row.status.is_open())
                    .on_select(move |window, cx| {
                        ready
                            .update(cx, |this, cx| {
                                this.set_status(number, OrderStatus::Ready, window, cx)
                            })
                            .ok();
                    }),
            )
            .item(
                MenuItem::new(tr!(cx, "orders-copy-number"))
                    .on_select(move |window, cx| copy_number(number, window, cx)),
            )
            .item(
                MenuItem::new(tr!(cx, "orders-delete"))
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
        let t = Texts::of(cx);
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
            let every = count_of(&f, all, tr!(t, "noun-order"), tr!(t, "noun-orders")).text;
            EmptyState::no_matches("orders-none", tr!(t, "orders-no-match"))
                .body(tr!(t, "orders-no-match-body", orders = every))
                .on_clear(move |_, window, cx| search.update(cx, |s, cx| s.clear(window, cx)))
        } else {
            EmptyState::nothing_yet(
                "orders-none",
                tr!(t, "orders-empty", filter = self.filter.id()),
            )
            .icon(Icon::Document)
            .body(tr!(t, "orders-empty-body", filter = self.filter.id()))
            .action(tr!(t, "new-order"), |_, window, cx| {
                window.dispatch_action(Box::new(NewOrder), cx)
            })
        };
        div().p(padding).child(empty).into_any_element()
    }

    /// The open order's pane: its header (number, status, the next step as the
    /// primary action, the rest in its menu, Close or on a narrow window Back), then
    /// its facts, lines and history.
    fn detail_pane(
        &self,
        number: OrderNumber,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let t = Texts::of(cx);
        let detail = self.detail.as_ref();
        let order = detail.and_then(LoadState::data).map(|d| d.order.clone());
        let customer = detail.and_then(LoadState::data).map(|d| d.customer.id);
        let page = cx.entity().downgrade();
        let mut header =
            PaneHeader::new("order-pane", order_name(number, t)).track_menu_focus(&self.menu);
        if let Some(order) = &order {
            header = header.badge(toned_badge(
                order.status.label(t),
                status_tone(order.status),
                cx,
            ));
            if let Some(next) = order.status.next() {
                let page = page.clone();
                header = header.primary(
                    PaneAction::new(
                        tr!(t, "orders-mark", status = next.id()),
                        move |window, cx| {
                            page.update(cx, |this, cx| this.set_status(number, next, window, cx))
                                .ok();
                        },
                    )
                    .icon(Icon::Done)
                    .loading(self.busy),
                );
            }
        }
        if let Some(customer) = customer {
            header = header.action(PaneAction::new(
                tr!(t, "orders-open-customer"),
                move |_, cx| {
                    navigate(
                        Route::Customers(Some((customer, CustomerView::Overview))),
                        cx,
                    )
                },
            ));
        }
        let delete = page.clone();
        header = header
            .action(PaneAction::new(
                tr!(t, "orders-copy-number"),
                move |window, cx| copy_number(number, window, cx),
            ))
            .action(
                PaneAction::new(tr!(t, "orders-delete"), move |window, cx| {
                    delete
                        .update(cx, |this, cx| this.delete(number, window, cx))
                        .ok();
                })
                .shortcut_for(&DeleteOrder, cx)
                .disabled(self.busy)
                .destructive(),
            );
        let list = self.route(None);
        header = if self.detail_alone(cx) {
            header.on_back(move |_, _, cx| navigate(list.clone(), cx))
        } else {
            header.on_close(move |_, _, cx| navigate(list.clone(), cx))
        };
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
        let _ = window;
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                scroll_area("order-detail").child(
                    div()
                        .p(tokens(cx).metrics.padding)
                        .flex()
                        .flex_col()
                        .child(body),
                ),
            )
            .into_any_element()
    }
}

/// Put an order's number on the clipboard, and say so.
fn copy_number(number: OrderNumber, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(number.to_string()));
    Toast::new(tr!(cx, "orders-number-copied", number = number.to_string())).show(window, cx);
}

/// An order's detail while it loads: its facts, its lines.
fn skeleton_detail() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(space::S16)
        .child(skeleton_facts(3))
        .child(skeleton(px(120.), px(14.)))
        .child(skeleton_rows(3))
}

fn order_detail(d: &OrderDetail, now: DateTime<Utc>, f: &Format, cx: &App) -> AnyElement {
    let t = f.texts();
    let order = &d.order;
    let mut due: Formatted = f.date(&local(&order.due));
    if order.is_late(now) {
        due.tone = Tone::Bad;
    }
    let unknown = tr!(t, "orders-unknown-product");
    div()
        .flex()
        .flex_col()
        .child(facts(
            [
                Fact::new(tr!(t, "new-order-customer"), d.customer.name.clone()),
                Fact::new(tr!(t, "orders-due"), due),
                Fact::new(tr!(t, "order-total"), money(f, order.total())),
            ],
            cx,
        ))
        .child(
            section(
                section_header(
                    tr!(t, "orders-lines"),
                    Some(f.count(d.lines.len()).text.into()),
                    cx,
                ),
                cx,
            )
            .children(d.lines.iter().map(|l| {
                let product = if l.product.is_empty() {
                    unknown.clone()
                } else {
                    l.product.clone()
                };
                DataRow::new(product, money(f, l.total)).detail(tr!(
                    t,
                    "orders-line-detail",
                    quantity = l.quantity,
                    price = money(f, l.unit_price)
                ))
            }))
            .child(DataRow::new(tr!(t, "order-total"), money(f, order.total()))),
        )
        .child(
            section(section_header(tr!(t, "orders-history"), None, cx), cx)
                .child(DataRow::new(
                    tr!(t, "orders-taken"),
                    f.date_time(&local(&order.created)),
                ))
                .child(DataRow::new(
                    tr!(t, "orders-last-change"),
                    f.age(&local(&order.updated)).text,
                )),
        )
        .into_any_element()
}

impl Render for OrdersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.reword(window, cx);
        let search = self.search_bar(window, cx);
        let t = Texts::of(cx);
        if let Shown::Failed(problem) = self.list.shown(cx) {
            let page = cx.entity().downgrade();
            return div()
                .size_full()
                .child(
                    FailedPage::new("orders-failed", heading(self.filter, t), problem.clone())
                        .on_retry(move |_, _, cx| {
                            page.update(cx, |this, cx| this.load_list(cx)).ok();
                        })
                        .on_settings(open_settings),
                )
                .into_any_element();
        }
        let body = self.list_body(&search, window, cx);
        let table = self.table.clone();
        let page = cx.entity().downgrade();
        // The list fills the page under its header; what its state says goes in the
        // page's header beside the title.
        let parts = self
            .list
            .view("orders-list")
            .fill()
            .stale_after(STALE_AFTER)
            .on_retry(move |_, _, cx| {
                page.update(cx, |this, cx| this.load_list(cx)).ok();
            })
            .skeleton(move || div().size_full().child(table))
            .data(move |_| body)
            .render_parts(cx);
        let header = self.header(parts.status, window, cx);
        let detail = self.open.map(|number| self.detail_pane(number, window, cx));
        let m = tokens(cx).metrics;
        let alone = self.detail_alone(cx);
        let page = div()
            .key_context(CONTEXT)
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            // A record shown alone (a phone) has the whole page: no search over it.
            .when(!alone, |el| {
                el.child(toolbar(cx).child(div().flex_1().min_w_0().child(search.clone())))
            })
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("orders-split", &self.split, parts.body)
                        .detail(detail)
                        .empty(div().p(m.padding).child(empty_state(
                            tr!(t, "orders-none-open"),
                            tr!(t, "orders-none-open-body"),
                            cx,
                        ))),
                ),
            );
        SearchBar::scope(&search, page).into_any_element()
    }
}
