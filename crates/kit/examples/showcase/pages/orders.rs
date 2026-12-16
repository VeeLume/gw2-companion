//! Orders: the list on a sub page (open, ready, delivered, all) and the open order in a
//! detail pane, where its status moves on and it can be deleted (with an undo window).

use veelume_kit::format::Format;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, Context, Subscription, Task, Window, div, px};
use veelume_kit::parts::{
    Button, ButtonVariant, DataRow, Fact, Icon, Segmented, SegmentedOption, Tone, TypeScale as _,
    badge, bar, detail_header, empty_state, facts, icon, scroll_area, section_header, skeleton,
    skeleton_facts, skeleton_rows, status_text,
};
use veelume_kit::{space, tokens};

use super::{Load, failure, fetch, list_row, local, money, pending};
use crate::app::navigate;
use crate::backend::{Deleted, OrderDetail, OrderFilter, OrderRow, Revision, backend, changed};
use crate::model::{OrderNumber, OrderStatus};
use crate::route::{CustomerView, Route};

/// Below this width the list and the detail pane take turns.
const SIDE_BY_SIDE_FROM: f32 = 760.;

pub struct OrdersPage {
    filter: OrderFilter,
    open: Option<OrderNumber>,
    list: Load<Vec<OrderRow>>,
    detail: Option<Load<OrderDetail>>,
    /// A status change or delete is on its way.
    busy: bool,
    /// The last delete, restorable for a while.
    deleted: Option<Deleted>,
    /// The outcome of the last action, for the status line.
    message: Option<(Tone, String)>,
    _list: Task<()>,
    _detail: Task<()>,
    _revision: Subscription,
}

impl OrdersPage {
    pub fn new(filter: OrderFilter, open: Option<OrderNumber>, cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            filter,
            open,
            list: Load::Loading,
            detail: None,
            busy: false,
            deleted: None,
            message: None,
            _list: Task::ready(()),
            _detail: Task::ready(()),
            _revision: cx.observe_global::<Revision>(|this, cx| this.load(cx)),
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
        let filter_changed = filter != self.filter;
        let open_changed = open != self.open;
        self.filter = filter;
        self.open = open;
        if filter_changed {
            self.list = Load::Loading;
            self.load_list(cx);
        }
        if open_changed {
            self.message = None;
            self.load_detail(cx);
        }
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.load_list(cx);
        self.load_detail(cx);
    }

    fn load_list(&mut self, cx: &mut Context<'_, Self>) {
        self.list.reload();
        self._list = fetch(cx, backend(cx).orders(self.filter), |this, result, _| {
            this.list = result.into();
        });
        cx.notify();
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
                        Tone::Success,
                        format!("Order {number} is now {}.", status.label().to_lowercase()),
                    ),
                    Err(error) => (Tone::Destructive, error.to_string()),
                });
                changed(cx);
            },
        )
        .detach();
        cx.notify();
    }

    fn delete(&mut self, number: OrderNumber, cx: &mut Context<'_, Self>) {
        self.busy = true;
        self.message = None;
        fetch(
            cx,
            backend(cx).delete_order(number),
            move |this, result, cx| {
                this.busy = false;
                match result {
                    Ok(deleted) => {
                        this.deleted = Some(deleted);
                        navigate(this.route(None), cx);
                        changed(cx);
                    }
                    Err(error) => this.message = Some((Tone::Destructive, error.to_string())),
                }
            },
        )
        .detach();
        cx.notify();
    }

    fn undo(&mut self, cx: &mut Context<'_, Self>) {
        let Some(deleted) = self.deleted.take() else {
            return;
        };
        fetch(
            cx,
            backend(cx).undo_delete(deleted.number),
            move |this, result, cx| match result {
                Ok(order) => {
                    navigate(this.route(Some(order.number)), cx);
                    changed(cx);
                }
                Err(error) => this.message = Some((Tone::Destructive, error.to_string())),
            },
        )
        .detach();
        cx.notify();
    }

    fn header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let tabs = Segmented::new(
            "orders-filter",
            vec![
                SegmentedOption::new(OrderFilter::Open, "Open"),
                SegmentedOption::new(OrderFilter::Ready, "Ready"),
                SegmentedOption::new(OrderFilter::Delivered, "Delivered"),
                SegmentedOption::new(OrderFilter::All, "All"),
            ],
            self.filter,
        )
        .on_change(|filter: &OrderFilter, _, cx| {
            navigate(
                Route::Orders {
                    filter: *filter,
                    open: None,
                },
                cx,
            )
        });
        bar(cx)
            .child(div().type_heading().child("Orders"))
            .children(
                self.list
                    .ready()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            )
            .child(div().flex_1())
            .child(tabs)
            .into_any_element()
    }

    fn list_pane(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let undo = self.deleted.map(|deleted| {
            div()
                .flex()
                .items_center()
                .gap(space::S8)
                .px(space::S12)
                .py(space::S4)
                .border_b_1()
                .border_color(tokens(cx).color.role.divider)
                .child(div().flex_1().child(status_text(
                    Tone::Muted,
                    format!("Order {} deleted.", deleted.number),
                    cx,
                )))
                .child(
                    Button::new("orders-undo", "Undo")
                        .icon(icon(Icon::Undo))
                        .variant(ButtonVariant::Outline)
                        .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                )
        });
        let rows: AnyElement = match &self.list {
            Load::Loading => div()
                .p(space::S12)
                .child(skeleton_rows(12))
                .into_any_element(),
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
            Load::Ready(rows) if rows.is_empty() => empty_state(
                "No orders here",
                "Orders show up here once they reach this step.",
                cx,
            )
            .into_any_element(),
            Load::Ready(rows) => div()
                .flex()
                .flex_col()
                .children(rows.iter().map(|row| {
                    let number = row.number;
                    let route = self.route(Some(number));
                    let due = if row.late {
                        format!("late since {}", f.date(&local(&row.due)))
                    } else {
                        format!("due {}", f.date(&local(&row.due)))
                    };
                    list_row(
                        format!("order-{number}"),
                        format!("{number} for {}", row.customer),
                        Some(format!("{}, {due}", row.status.label()).into()),
                        Some(money(&f, row.total)),
                        self.open == Some(number),
                        cx,
                    )
                    .on_click(move |_, _, cx| navigate(route.clone(), cx))
                }))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .children(
                pending(
                    "Search and filter: a search field over number and customer, with \
                 status and due date filters",
                    cx,
                )
                .map(|p| p.m(space::S8)),
            )
            .children(
                pending(
                    "Orders table: data ladder table with number, customer, status, due date \
                 and total columns, sorting, a totals row and keyboard selection \
                 (replaces the interim rows below)",
                    cx,
                )
                .map(|p| p.mx(space::S8).mb(space::S8)),
            )
            .children(undo)
            .child(scroll_area("orders-list").child(rows))
            .into_any_element()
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
                        .on_click(cx.listener(move |this, _, _, cx| this.delete(number, cx))),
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
                let due = if order.is_late(backend(cx).now()) {
                    format!("{}, late", f.date(&local(&order.due)))
                } else {
                    f.date(&local(&order.due)).text
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S16)
                    .child(facts(
                        [
                            Fact::new("Customer", d.customer.name.clone()),
                            Fact::new("Status", order.status.label()),
                            Fact::new("Due", due),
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
        let message = self
            .message
            .as_ref()
            .map(|(tone, text)| status_text(*tone, text.clone(), cx));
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
                        .children(message)
                        .child(body)
                        .children(pending(
                            "Undo toast: an overlay notification for ten seconds after a \
                             delete, with an Undo action (the list's undo line is interim)",
                            cx,
                        )),
                ),
            )
            .into_any_element()
    }
}

impl Render for OrdersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let border = tokens(cx).color.role.divider;
        let side_by_side = f32::from(window.viewport_size().width) >= SIDE_BY_SIDE_FROM;
        let header = self.header(cx);
        let content = match self.open {
            Some(number) if !side_by_side => self.detail_pane(number, cx),
            Some(number) => div()
                .flex()
                .size_full()
                .child(
                    div()
                        .w(px(380.))
                        .flex_none()
                        .h_full()
                        .border_r_1()
                        .border_color(border)
                        .child(self.list_pane(cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.detail_pane(number, cx)),
                )
                .into_any_element(),
            None => self.list_pane(cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(content))
    }
}
