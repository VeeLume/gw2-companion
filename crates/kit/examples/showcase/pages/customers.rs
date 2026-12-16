//! Customers: the list, and the open customer's record beside it, on one of its views
//! (overview, orders, notes) which the title bar switches.

use veelume_kit::format::Format;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Task, Window, div, px,
};
use veelume_kit::parts::{
    Button, ButtonSize, Fact, Icon, ListDetail, ListDetailState, ListRow, TextField, Tone,
    TypeScale as _, badge, bar, detail_header, empty_state, facts, icon, scroll_area,
    section_header, skeleton_facts, skeleton_list, status_text, text_field_state,
};
use veelume_kit::{space, tokens};

use super::orders::status_tone;
use super::{Load, failure, fetch, local, money, pending};
use crate::app::navigate;
use crate::backend::{CustomerRecord, CustomerRow, OrderFilter, Revision, backend, changed};
use crate::model::CustomerId;
use crate::route::{CustomerView, Route};

pub struct CustomersPage {
    open: Option<(CustomerId, CustomerView)>,
    list: Load<Vec<CustomerRow>>,
    record: Option<Load<CustomerRecord>>,
    split: Entity<ListDetailState>,
    notes: Option<Entity<InputState>>,
    saving: bool,
    message: Option<(Tone, String)>,
    _list: Task<()>,
    _record: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl CustomersPage {
    pub fn new(open: Option<(CustomerId, CustomerView)>, cx: &mut Context<'_, Self>) -> Self {
        let split = cx.new(|cx| {
            let mut state = ListDetailState::new(px(460.));
            state.select(open.map(|(id, _)| SharedString::from(id.to_string())), cx);
            state
        });
        let subscriptions = vec![
            cx.observe(&split, |_, _, cx| cx.notify()),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        ];
        let mut page = Self {
            open,
            list: Load::Loading,
            record: None,
            split,
            notes: None,
            saving: false,
            message: None,
            _list: Task::ready(()),
            _record: Task::ready(()),
            _subscriptions: subscriptions,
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
        self.split.update(cx, |s, cx| {
            s.select(open.map(|(id, _)| SharedString::from(id.to_string())), cx)
        });
        cx.notify();
    }

    /// The customers the breadcrumb switches between, by name.
    pub fn crumb_customers(&self) -> Vec<(CustomerId, String)> {
        self.list
            .ready()
            .map(|rows| {
                rows.iter()
                    .map(|r| (r.customer.id, r.customer.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The open customer's name, once known.
    pub fn name_of(&self, id: CustomerId) -> Option<String> {
        let from_record = self
            .record
            .as_ref()
            .and_then(Load::ready)
            .filter(|r| r.row.customer.id == id)
            .map(|r| r.row.customer.name.clone());
        from_record.or_else(|| {
            self.list.ready().and_then(|rows| {
                rows.iter()
                    .find(|r| r.customer.id == id)
                    .map(|r| r.customer.name.clone())
            })
        })
    }

    /// The record shows alone (a narrow window): the title bar has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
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
                Ok(_) => (Tone::Good, "Notes saved.".into()),
                Err(error) => (Tone::Bad, error.to_string()),
            });
            changed(cx);
        })
        .detach();
        cx.notify();
    }

    fn list_pane(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let view = self.open.map_or(CustomerView::Overview, |(_, view)| view);
        match &self.list {
            Load::Loading => div()
                .p(space::S4)
                .child(skeleton_list(14, true, true))
                .into_any_element(),
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                div()
                    .p(space::S12)
                    .child(failure(
                        "customers",
                        error,
                        move |_, cx| {
                            page.update(cx, |this, cx| this.load(cx)).ok();
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            Load::Ready(rows) if rows.is_empty() => empty_state(
                "No customers yet",
                "Customers show up here with their first order.",
                cx,
            )
            .into_any_element(),
            Load::Ready(rows) => {
                let muted = tokens(cx).color.role.muted;
                scroll_area("customers-list")
                    .p(space::S4)
                    .children(rows.iter().map(|row| {
                        let id = row.customer.id;
                        let mut spent = money(&f, row.spent);
                        spent.tone = Tone::Muted;
                        ListRow::new(("customer", id as usize), row.customer.name.clone())
                            .leading(icon(Icon::Person).color(muted))
                            .detail(row.customer.town.clone())
                            .value(f.plural(row.orders, "order", "orders"))
                            .sub_value(spent)
                            .selected(self.open.map(|o| o.0) == Some(id))
                            .on_click(move |_, _, cx| {
                                navigate(Route::Customers(Some((id, view))), cx)
                            })
                    }))
                    .into_any_element()
            }
        }
    }

    fn record_pane(
        &mut self,
        id: CustomerId,
        view: CustomerView,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let name = self.name_of(id).unwrap_or_else(|| format!("Customer {id}"));
        let close = Button::icon_only("customer-close", icon(Icon::Close))
            .on_click(|_, _, cx| navigate(Route::Customers(None), cx))
            .into_any_element();
        let body: AnyElement = match self.record.clone() {
            None | Some(Load::Loading) => div()
                .flex()
                .flex_col()
                .gap(space::S16)
                .child(skeleton_facts(3))
                .child(skeleton_facts(3))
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
                    CustomerView::Overview => div()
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
                    CustomerView::Orders if record.orders.is_empty() => empty_state(
                        "No orders yet",
                        "Orders for this customer show up here.",
                        cx,
                    )
                    .into_any_element(),
                    CustomerView::Orders => div()
                        .flex()
                        .flex_col()
                        .child(div().pb(space::S4).child(section_header(
                            "Orders",
                            Some(f.count(record.orders.len()).text.into()),
                            cx,
                        )))
                        .children(record.orders.iter().map(|o| {
                            let number = o.number;
                            let mut status = veelume_kit::format::Formatted::from(o.status.label());
                            status.tone = status_tone(o.status);
                            let mut due = f.date(&local(&o.due));
                            if o.late {
                                due.tone = Tone::Bad;
                            }
                            ListRow::new(
                                ("customer-order", number as usize),
                                format!("Order {number}"),
                            )
                            .detail(format!("Due {}", due.text))
                            .value(money(&f, o.total))
                            .sub_value(status)
                            .chevron(true)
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
                        div()
                            .flex()
                            .flex_col()
                            .gap(space::S12)
                            .child(section_header("Notes", None, cx))
                            .child(
                                div()
                                    .flex()
                                    .gap(space::S8)
                                    .child(div().flex_1().min_w_0().child(TextField::new(&field)))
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
            .child(detail_header(name, Some(close), cx))
            .child(
                scroll_area("customer-record")
                    .child(div().p(tokens(cx).metrics.padding).child(body)),
            )
            .into_any_element()
    }
}

impl Render for CustomersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let header = bar(cx)
            .child(div().type_heading().child("Customers"))
            .children(
                self.list
                    .ready()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            );
        let list = self.list_pane(cx);
        let detail = self
            .open
            .map(|(id, view)| self.record_pane(id, view, window, cx));
        let padding = tokens(cx).metrics.padding;
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .children(
                pending(
                    "Search and filter: a search field over name and town, with a filter \
                     for customers with open orders",
                    cx,
                )
                .map(|p| p.m(space::S8)),
            )
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("customers-split", &self.split, list)
                        .detail(detail)
                        .empty(div().p(padding).child(empty_state(
                            "No customer open",
                            "Pick a customer to see their orders and notes here.",
                            cx,
                        ))),
                ),
            )
    }
}
