//! Customers: the list, and a customer's record with its views (overview, orders,
//! notes).

use veelume_kit::format::Format;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::parts::{
    Button, ButtonSize, Fact, Icon, Segmented, SegmentedOption, TextField, Tone, TypeScale as _,
    badge, bar, card, empty_state, facts, icon, page, scroll_area, section_header, skeleton_facts,
    skeleton_rows, status_text, text_field_state,
};
use veelume_kit::space;

use super::{Load, failure, fetch, list_row, local, money, pending};
use crate::app::navigate;
use crate::backend::{CustomerRecord, CustomerRow, OrderFilter, Revision, backend, changed};
use crate::model::CustomerId;
use crate::route::{CustomerView, Route};

pub struct CustomersPage {
    open: Option<(CustomerId, CustomerView)>,
    list: Load<Vec<CustomerRow>>,
    record: Option<Load<CustomerRecord>>,
    notes: Option<Entity<InputState>>,
    saving: bool,
    message: Option<(Tone, String)>,
    _list: Task<()>,
    _record: Task<()>,
    _revision: Subscription,
}

impl CustomersPage {
    pub fn new(open: Option<(CustomerId, CustomerView)>, cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            open,
            list: Load::Loading,
            record: None,
            notes: None,
            saving: false,
            message: None,
            _list: Task::ready(()),
            _record: Task::ready(()),
            _revision: cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        };
        page.load(cx);
        page
    }

    pub fn show(&mut self, open: Option<(CustomerId, CustomerView)>, cx: &mut Context<'_, Self>) {
        let other_customer = open.map(|o| o.0) != self.open.map(|o| o.0);
        self.open = open;
        if other_customer {
            self.notes = None;
            self.message = None;
            self.record = None;
            self.load_record(cx);
        }
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.list.reload();
        self._list = fetch(cx, backend(cx).customers(), |this, result, _| {
            this.list = result.into();
        });
        self.load_record(cx);
    }

    fn load_record(&mut self, cx: &mut Context<'_, Self>) {
        let Some((id, _)) = self.open else {
            self.record = None;
            return;
        };
        if !matches!(self.record, Some(Load::Ready(_))) {
            self.record = Some(Load::Loading);
        }
        self._record = fetch(cx, backend(cx).customer(id), |this, result, _| {
            this.record = Some(result.into());
        });
        cx.notify();
    }

    fn notes_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        if let Some(field) = &self.notes {
            return field.clone();
        }
        let notes = self
            .record
            .as_ref()
            .and_then(Load::ready)
            .map(|r| r.row.customer.notes.clone())
            .unwrap_or_default();
        let field = text_field_state("Notes about this customer", false, window, cx);
        field.update(cx, |field, cx| field.set_value(notes, window, cx));
        self.notes = Some(field.clone());
        field
    }

    fn save_notes(&mut self, cx: &mut Context<'_, Self>) {
        let (Some((id, _)), Some(field)) = (self.open, &self.notes) else {
            return;
        };
        let notes = field.read(cx).value().to_string();
        self.saving = true;
        self.message = None;
        fetch(cx, backend(cx).save_notes(id, notes), |this, result, cx| {
            this.saving = false;
            this.message = Some(match result {
                Ok(_) => (Tone::Success, "Notes saved.".into()),
                Err(error) => (Tone::Destructive, error.to_string()),
            });
            changed(cx);
        })
        .detach();
        cx.notify();
    }

    fn list_view(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let header = bar(cx)
            .child(div().type_heading().child("Customers"))
            .children(
                self.list
                    .ready()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            );
        let body: AnyElement = match &self.list {
            Load::Loading => card(cx).child(skeleton_rows(14)).into_any_element(),
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                failure(
                    "customers",
                    error,
                    move |_, cx| {
                        page.update(cx, |this, cx| this.load(cx)).ok();
                    },
                    cx,
                )
            }
            Load::Ready(rows) => card(cx)
                .p_0()
                .children(rows.iter().map(|row| {
                    let id = row.customer.id;
                    list_row(
                        format!("customer-{id}"),
                        row.customer.name.clone(),
                        Some(row.customer.town.clone().into()),
                        Some(f.plural(row.orders, "order", "orders")),
                        false,
                        cx,
                    )
                    .on_click(move |_, _, cx| {
                        navigate(Route::Customers(Some((id, CustomerView::Overview))), cx)
                    })
                }))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                scroll_area("customers-scroll").child(
                    page(cx)
                        .children(pending(
                            "Customers list: data ladder list with search, sorted by name, \
                             with town and order count (replaces the interim rows below)",
                            cx,
                        ))
                        .child(body),
                ),
            )
            .into_any_element()
    }

    fn record_view(
        &mut self,
        id: CustomerId,
        view: CustomerView,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let name = self
            .record
            .as_ref()
            .and_then(Load::ready)
            .map(|r| r.row.customer.name.clone());
        let header = bar(cx)
            .child(
                Button::icon_only("customer-back", icon(Icon::Back))
                    .on_click(|_, _, cx| navigate(Route::Customers(None), cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_heading()
                    .child(name.unwrap_or_else(|| format!("Customer {id}"))),
            )
            .child(
                Segmented::new(
                    "customer-view",
                    vec![
                        SegmentedOption::new(CustomerView::Overview, "Overview"),
                        SegmentedOption::new(CustomerView::Orders, "Orders"),
                        SegmentedOption::new(CustomerView::Notes, "Notes"),
                    ],
                    view,
                )
                .on_change(move |view: &CustomerView, _, cx| {
                    navigate(Route::Customers(Some((id, *view))), cx)
                }),
            );
        let body: AnyElement = match self.record.clone() {
            None | Some(Load::Loading) => card(cx)
                .flex()
                .flex_col()
                .gap(space::S16)
                .child(skeleton_facts(5))
                .child(skeleton_rows(4))
                .into_any_element(),
            Some(Load::Failed(error)) => {
                let page = cx.entity().downgrade();
                failure(
                    "customer",
                    &error,
                    move |_, cx| {
                        page.update(cx, |this, cx| this.load_record(cx)).ok();
                    },
                    cx,
                )
            }
            Some(Load::Ready(record)) => {
                let c = &record.row.customer;
                match view {
                    CustomerView::Overview => card(cx)
                        .flex()
                        .flex_col()
                        .gap(space::S16)
                        .child(facts(
                            [
                                Fact::new("Town", c.town.clone()),
                                Fact::new("Contact", c.contact.clone()),
                                Fact::new("Customer since", f.date(&local(&c.since))),
                            ],
                            cx,
                        ))
                        .child(facts(
                            [
                                Fact::new("Orders", f.count(record.row.orders)),
                                Fact::new("Delivered value", money(&f, record.row.spent)),
                                Fact::new(
                                    "Last order",
                                    record.row.last_order.map_or_else(
                                        || f.missing(&veelume_kit::format::Missing::NoneYet),
                                        |at| f.age(&local(&at)).text,
                                    ),
                                ),
                            ],
                            cx,
                        ))
                        .when(!c.notes.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(space::S4)
                                    .child(section_header("Notes", None, cx))
                                    .child(div().type_body().child(c.notes.clone())),
                            )
                        })
                        .into_any_element(),
                    CustomerView::Orders if record.orders.is_empty() => card(cx)
                        .child(empty_state(
                            "No orders yet",
                            "Orders for this customer show up here.",
                            cx,
                        ))
                        .into_any_element(),
                    CustomerView::Orders => card(cx)
                        .p_0()
                        .child(div().px(space::S12).pt(space::S12).pb(space::S4).child(
                            section_header(
                                "Orders",
                                Some(f.count(record.orders.len()).text.into()),
                                cx,
                            ),
                        ))
                        .children(record.orders.iter().map(|o| {
                            let number = o.number;
                            list_row(
                                format!("customer-order-{number}"),
                                format!("Order {number}"),
                                Some(
                                    format!("{}, due {}", o.status.label(), f.date(&local(&o.due)))
                                        .into(),
                                ),
                                Some(money(&f, o.total)),
                                false,
                                cx,
                            )
                            .on_click(move |_, _, cx| {
                                navigate(
                                    Route::Orders {
                                        filter: OrderFilter::All,
                                        open: Some(number),
                                    },
                                    cx,
                                )
                            })
                        }))
                        .into_any_element(),
                    CustomerView::Notes => {
                        let field = self.notes_field(window, cx);
                        card(cx)
                            .flex()
                            .flex_col()
                            .gap(space::S12)
                            .child(section_header("Notes", None, cx))
                            .child(
                                div()
                                    .flex()
                                    .gap(space::S8)
                                    .child(TextField::new(&field))
                                    .child(
                                        Button::new("notes-save", "Save notes")
                                            .size(ButtonSize::Field)
                                            .loading(self.saving)
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.save_notes(cx)),
                                            ),
                                    ),
                            )
                            .children(
                                self.message
                                    .as_ref()
                                    .map(|(tone, text)| status_text(*tone, text.clone(), cx)),
                            )
                            .children(pending(
                                "Notes editor: a multi-line text area that grows with its text, \
                                 from the forms part (the one-line field above is interim)",
                                cx,
                            ))
                            .into_any_element()
                    }
                }
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(scroll_area("customer-scroll").child(page(cx).max_w(px(900.)).child(body)))
            .into_any_element()
    }
}

impl Render for CustomersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        match self.open {
            Some((id, view)) => self.record_view(id, view, window, cx),
            None => self.list_view(cx),
        }
    }
}
