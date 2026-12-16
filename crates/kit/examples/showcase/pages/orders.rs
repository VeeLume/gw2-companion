//! Orders: a table of the orders on a sub page (open, ready, delivered; Orders itself
//! is all of them) with the open order in a detail pane beside it, where its status
//! moves on and it can be deleted (with Undo while the backend keeps it).

use std::collections::HashMap;

use veelume_kit::format::{Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, KeyDownEvent, SharedString, Subscription,
    Task, WeakEntity, Window, div, px,
};
use veelume_kit::overlay::{Guard, Menu, MenuButton, MenuItem, Removal, Toast, context_menu};
use veelume_kit::parts::{
    Button, ButtonVariant, Column, DataRow, Fact, Icon, ListDetail, ListDetailState, SortKey,
    SortValue, Table, TableEvent, Tone, Total, TypeScale as _, ViewState, Width, badge, bar,
    detail_header, empty_state, facts, icon, scroll_area, section_header, skeleton, skeleton_facts,
    skeleton_rows, status_text,
};
use veelume_kit::{space, tokens};

use super::{Load, failure, fetch, fetch_in, local, money, pending};
use crate::app::navigate;
use crate::backend::{OrderDetail, OrderFilter, OrderRow, Revision, backend, changed};
use crate::model::{OrderNumber, OrderStatus};
use crate::route::{CustomerView, Route};

/// Skeleton rows while the list loads.
const LOADING_ROWS: usize = 12;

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
        // Room for the total, which is wider than any one order's.
        .width(Width::px(120.))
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
    list: Load<Vec<OrderRow>>,
    table: Entity<Table<OrderRow>>,
    split: Entity<ListDetailState>,
    /// Each sub page's sort and columns, as the user left them.
    views: HashMap<OrderFilter, ViewState>,
    /// Deleted and waiting out the undo window: hidden from the table meanwhile.
    hidden: Vec<OrderNumber>,
    detail: Option<Load<OrderDetail>>,
    /// A status change is on its way.
    busy: bool,
    /// The outcome of the last action, for the status line.
    message: Option<(Tone, String)>,
    /// Scroll the open order into view once the split has its size: a scroll asked
    /// before then is measured against the wrong height.
    rescroll: bool,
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
                .label("Orders")
                .empty(
                    "No orders here",
                    "Orders show up here once they reach this step.",
                );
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
            list: Load::Loading,
            table,
            split,
            views: HashMap::new(),
            hidden: Vec::new(),
            detail: None,
            busy: false,
            message: None,
            rescroll: true,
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
            self.list = Load::Loading;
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
        self.rescroll = open.is_some();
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

    /// The order shows alone (a narrow window): the title bar has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.load_list(cx);
        self.load_detail(cx);
    }

    fn load_list(&mut self, cx: &mut Context<'_, Self>) {
        self.list.reload();
        if matches!(self.list, Load::Loading) {
            self.table
                .update(cx, |t, cx| t.set_loading(Some(LOADING_ROWS), cx));
        }
        self._list = fetch(cx, backend(cx).orders(self.filter), |this, result, cx| {
            this.list = result.into();
            this.apply_rows(cx);
        });
        cx.notify();
    }

    /// Give the table the list, less the orders waiting out their undo window.
    fn apply_rows(&mut self, cx: &mut Context<'_, Self>) {
        let rows: Vec<OrderRow> = self
            .list
            .ready()
            .map(|rows| {
                rows.iter()
                    .filter(|r| !self.hidden.contains(&r.number))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        self.table.update(cx, |t, cx| {
            t.set_rows(rows, cx);
            t.set_loading(None, cx);
        });
        self.sync_selection(cx);
    }

    fn load_detail(&mut self, cx: &mut Context<'_, Self>) {
        let Some(number) = self.open else {
            self.detail = None;
            self._detail = Task::ready(());
            return;
        };
        let same = matches!(&self.detail, Some(Load::Ready(d)) if d.order.number == number);
        if !same {
            self.detail = Some(Load::Loading);
        }
        self._detail = fetch(cx, backend(cx).order(number), |this, result, _| {
            this.detail = Some(result.into());
        });
        cx.notify();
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
        fetch(
            cx,
            backend(cx).set_status(number, status),
            move |this, result, cx| {
                this.busy = false;
                this.message = Some(match result {
                    Ok(_) => (
                        Tone::Good,
                        format!("Order {number} is now {}.", status.label().to_lowercase()),
                    ),
                    Err(error) => (Tone::Bad, error.to_string()),
                });
                changed(cx);
            },
        )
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

    fn remove(&mut self, number: OrderNumber, cx: &mut Context<'_, Self>) {
        self.hidden.push(number);
        self.message = None;
        self.apply_rows(cx);
        if self.open == Some(number) {
            navigate(self.route(None), cx);
        }
        fetch(
            cx,
            backend(cx).delete_order(number),
            move |this, result, cx| match result {
                Ok(_) => changed(cx),
                Err(error) => {
                    this.hidden.retain(|n| *n != number);
                    this.message = Some((Tone::Bad, error.to_string()));
                    this.apply_rows(cx);
                }
            },
        )
        .detach();
    }

    fn restore(&mut self, number: OrderNumber, cx: &mut Context<'_, Self>) {
        fetch(
            cx,
            backend(cx).undo_delete(number),
            move |this, result, cx| {
                this.hidden.retain(|n| *n != number);
                match result {
                    Ok(order) => navigate(this.route(Some(order.number)), cx),
                    Err(error) => this.message = Some((Tone::Bad, error.to_string())),
                }
                changed(cx);
            },
        )
        .detach();
    }

    /// Delete every delivered order older than a year, after a dialog naming how many.
    pub fn delete_stale(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.message = None;
        self._stale = fetch_in(
            window,
            cx,
            backend(cx).stale_delivered(),
            |this, result, window, cx| match result {
                Ok(numbers) if numbers.is_empty() => {
                    Toast::new("No delivered orders are older than a year").show(window, cx)
                }
                Ok(numbers) => this.confirm_stale(numbers, window, cx),
                Err(error) => this.message = Some((Tone::Bad, error.to_string())),
            },
        );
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
        fetch(
            cx,
            backend(cx).delete_orders(numbers),
            |this, result, cx| {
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
            },
        )
        .detach();
    }

    fn header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        bar(cx)
            .child(div().truncate().type_heading().child(heading(self.filter)))
            .children(
                self.list
                    .ready()
                    .map(|_| badge(f.count(self.table.read(cx).rows().len()).text, cx)),
            )
            .child(div().flex_1())
            .child(self.actions_menu(cx))
            .child(self.view_menu(cx))
            .into_any_element()
    }

    /// The Orders menu: what acts on many orders.
    fn actions_menu(&self, cx: &mut Context<'_, Self>) -> MenuButton {
        let page = cx.entity().downgrade();
        MenuButton::new("orders-actions", "Orders", move |_, _| {
            let (refresh, stale) = (page.clone(), page.clone());
            Menu::new()
                .item(MenuItem::new("Refresh").on_select(move |_, cx| {
                    refresh.update(cx, |this, cx| this.load(cx)).ok();
                }))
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

    /// The View menu: the sort and the columns of this sub page.
    fn view_menu(&self, _cx: &mut Context<'_, Self>) -> MenuButton {
        let table = self.table.downgrade();
        MenuButton::new("orders-view", "View", move |_, cx| {
            let Some(table) = table.upgrade() else {
                return Menu::new();
            };
            let view = table.read(cx).current_view().clone();
            let sort = |label: &'static str, key: SortKey| {
                let on = view.sort == [key.clone()];
                let table = table.clone();
                MenuItem::new(label).toggle(on).on_select(move |_, cx| {
                    let key = key.clone();
                    table.update(cx, |t, cx| {
                        let mut view = t.current_view().clone();
                        view.sort = if on { Vec::new() } else { vec![key] };
                        t.set_view_state(view, cx);
                    });
                })
            };
            let updated_shown = table
                .read(cx)
                .columns()
                .iter()
                .find(|c| c.key().as_ref() == "updated")
                .is_some_and(|c| view.is_visible(c));
            let (show, reset) = (table.clone(), table.clone());
            Menu::new()
                .item(sort("Oldest first", SortKey::ascending("number")))
                .item(sort("Soonest due first", SortKey::ascending("due")))
                .item(sort("Largest total first", SortKey::descending("total")))
                .separator()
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
                    .shortcut("Del")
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
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "delete" {
                    return;
                }
                let selected = this.table.read(cx).selected_row().map(|r| r.number);
                if let Some(number) = selected {
                    cx.stop_propagation();
                    this.delete(number, window, cx);
                }
            }))
            .child(self.table.clone());
        context_menu(element, window, move |_, cx| {
            let Some(entity) = page.upgrade() else {
                return Menu::new();
            };
            entity.read(cx).row_menu(page.clone(), cx)
        })
    }

    fn detail_pane(&self, number: OrderNumber, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let detail = self.detail.as_ref();
        let actions = detail.and_then(Load::ready).map(|d| {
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
        let body: AnyElement = match detail {
            None | Some(Load::Loading) => div()
                .flex()
                .flex_col()
                .gap(space::S16)
                .child(skeleton_facts(4))
                .child(skeleton(px(120.), px(14.)))
                .child(skeleton_rows(3))
                .into_any_element(),
            Some(Load::Failed(error)) => {
                let page = cx.entity().downgrade();
                failure(
                    "order",
                    error,
                    move |_, cx| {
                        page.update(cx, |this, cx| this.load_detail(cx)).ok();
                    },
                    cx,
                )
            }
            Some(Load::Ready(d)) => {
                let order = &d.order;
                let customer = d.customer.id;
                let mut due: Formatted = f.date(&local(&order.due));
                if order.is_late(backend(cx).now()) {
                    due.tone = Tone::Bad;
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S16)
                    .child(facts(
                        [
                            Fact::new("Customer", d.customer.name.clone()),
                            Fact::new("Status", order.status.label()),
                            Fact::new("Due", due.text),
                            Fact::new("Total", money(&f, order.total())),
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
                                DataRow::new(l.product.clone(), money(&f, l.total)).detail(format!(
                                    "{} at {}",
                                    f.count(l.quantity),
                                    money(&f, l.unit_price)
                                ))
                            }))
                            .child(DataRow::new("Total", money(&f, order.total()))),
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

impl Render for OrdersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        if std::mem::take(&mut self.rescroll) {
            // Two frames on, the split and the table have their sizes.
            cx.on_next_frame(window, |_, window, cx| {
                cx.on_next_frame(window, |this, _, cx| {
                    let selected = this.table.read(cx).selected();
                    this.table.update(cx, |t, cx| t.select(selected, cx));
                });
            });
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
        let list: AnyElement = match &self.list {
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                div()
                    .p(space::S12)
                    .child(failure(
                        "orders",
                        error,
                        move |_, cx| {
                            page.update(cx, |this, cx| this.load_list(cx)).ok();
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            _ => self.table_view(window, cx),
        };
        let detail = self.open.map(|number| self.detail_pane(number, cx));
        let padding = tokens(cx).metrics.padding;
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .children(message)
            .children(
                pending(
                    "Search and filter: a search field over number and customer, with \
                     status and due date filters",
                    cx,
                )
                .map(|p| p.m(space::S8)),
            )
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("orders-split", &self.split, list)
                        .detail(detail)
                        .empty(div().p(padding).child(empty_state(
                            "No order open",
                            "Pick an order to see its lines and history here.",
                            cx,
                        ))),
                ),
            )
    }
}
