//! New order: a form in a side sheet beside the orders (from the Orders page, N, the
//! palette, or a customer without orders yet): the customer, the due date, and up to
//! four lines of a product and how many. It saves as a whole, through the backend.

use std::cell::Cell;
use std::rc::Rc;

use chrono::{Duration, NaiveDate};
use veelume_kit::format::Format;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::overlay::{Sheet, Toast, close_overlay};
use veelume_kit::parts::{
    Button, ButtonVariant, Choice, DataRow, Entry, Field, Form, FormEvent, FormStatus, Icon,
    SaveError, Tone, Value, icon, status_text,
};
use veelume_kit::{space, tokens};

use super::money;
use crate::app::navigate;
use crate::backend::{BackendError, NewOrder, OrderFilter, backend, changed};
use crate::model::{Cents, CustomerId, OrderNumber, ProductId};
use crate::route::Route;

/// The most lines the form takes.
pub const MAX_LINES: usize = 4;

/// Open the new order form in a side sheet, for `customer` if given.
pub fn open(
    customer: Option<CustomerId>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<NewOrderForm> {
    let view = cx.new(|cx| NewOrderForm::new(customer, window, cx));
    let content = view.clone();
    Sheet::new("New order")
        .width(px(440.))
        .content(move |_, _| content.clone())
        .open(window, cx);
    view
}

/// A backend refusal as the form shows it: at the field it names, or in the bar.
pub fn save_error(error: BackendError) -> SaveError {
    match error {
        BackendError::Refused { field, reason } => {
            SaveError::new(format!("Not saved. {reason}")).field(field, reason)
        }
        other => SaveError::new(format!("Not saved. {other}")),
    }
}

pub struct NewOrderForm {
    form: Entity<Form>,
    /// How many lines show.
    lines: usize,
    /// Each product's list price, for the total.
    prices: Vec<(ProductId, Cents)>,
    _saved: Subscription,
}

impl NewOrderForm {
    fn new(customer: Option<CustomerId>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let index = backend(cx).index();
        let customers: Vec<Choice> = index
            .customers
            .iter()
            .map(|(id, name, _)| Choice::new(id.to_string(), name.clone()))
            .collect();
        let products: Vec<Choice> = index
            .products
            .iter()
            .map(|(id, name, _)| Choice::new(id.to_string(), name.clone()))
            .collect();
        let today = backend(cx).now().date_naive();
        let mut fields = vec![
            Field::select("customer", "Customer", customers)
                .expect("Pick the customer the order is for")
                .value(Value::Choice(customer.map(|c| c.to_string().into()))),
            Field::date("due", "Due")
                .value(today + Duration::days(21))
                .width(px(220.))
                .check(move |value| match value.date() {
                    Some(day) if day <= today => Err("Pick a day after today".into()),
                    _ => Ok(()),
                })
                .hint("When the customer collects it."),
        ];
        for line in 1..=MAX_LINES {
            let product = Field::select(product_id(line), "Product", products.clone())
                .expect("Pick a product for this line");
            let quantity = Field::number(quantity_id(line), "Quantity")
                .range(Some(1.), Some(99.))
                .expect("Enter how many, from 1 to 99");
            fields.push(if line == 1 {
                product
            } else {
                product.optional()
            });
            fields.push(if line == 1 {
                quantity.value(1.)
            } else {
                quantity.optional()
            });
        }
        let created: Rc<Cell<Option<OrderNumber>>> = Rc::default();
        let store = created.clone();
        let form = cx.new(|cx| {
            Form::save_together(
                fields,
                move |entries, cx| save(entries, store.clone(), cx),
                window,
                cx,
            )
        });
        let saved =
            cx.subscribe_in(
                &form,
                window,
                move |_, _, event: &FormEvent, window, cx| match event {
                    FormEvent::Saved => {
                        if let Some(number) = created.get() {
                            close_overlay(window, cx);
                            Toast::new(format!("Order {number} taken")).show(window, cx);
                            changed(cx);
                            navigate(
                                Route::Orders {
                                    filter: OrderFilter::Open,
                                    open: Some(number),
                                },
                                cx,
                            );
                        }
                    }
                    FormEvent::Edited(_) => cx.notify(),
                },
            );
        Self {
            form,
            lines: 1,
            prices: index.products.iter().map(|(id, _, p)| (*id, *p)).collect(),
            _saved: saved,
        }
    }

    #[cfg(test)]
    pub fn form(&self) -> Entity<Form> {
        self.form.clone()
    }

    /// The order's total as entered so far: each line with a product and a quantity.
    fn total(&self, cx: &App) -> Cents {
        let form = self.form.read(cx);
        (1..=self.lines)
            .filter_map(|line| {
                let product: ProductId =
                    form.value(&product_id(line), cx)?.choice()?.parse().ok()?;
                let quantity = form.value(&quantity_id(line), cx)?.number()?;
                let price = self.prices.iter().find(|(id, _)| *id == product)?.1;
                Some(price * quantity as i64)
            })
            .sum()
    }
}

fn product_id(line: usize) -> String {
    format!("product-{line}")
}

fn quantity_id(line: usize) -> String {
    format!("quantity-{line}")
}

/// Read the entries into a new order, or say which field is wrong.
fn read(entries: &[Entry]) -> Result<NewOrder, SaveError> {
    let value = |id: &str| {
        entries
            .iter()
            .find(|e| e.id.as_ref() == id)
            .map(|e| &e.value)
    };
    let customer = value("customer")
        .and_then(Value::choice)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| SaveError::new("Not saved. Pick a customer."))?;
    let due: NaiveDate = value("due")
        .and_then(Value::date)
        .ok_or_else(|| SaveError::new("Not saved. Pick a due date."))?;
    let mut lines = Vec::new();
    for line in 1..=MAX_LINES {
        let product = value(&product_id(line))
            .and_then(Value::choice)
            .and_then(|c| c.parse::<ProductId>().ok());
        let quantity = value(&quantity_id(line)).and_then(Value::number);
        match (product, quantity) {
            (Some(product), Some(quantity)) => lines.push((product, quantity as u32)),
            (Some(_), None) => {
                return Err(SaveError::new("Not saved. A line has no quantity.")
                    .field(quantity_id(line), "Enter how many, from 1 to 99"));
            }
            (None, Some(_)) if line > 1 => {
                return Err(SaveError::new("Not saved. A line has no product.")
                    .field(product_id(line), "Pick a product for this line"));
            }
            _ => {}
        }
    }
    Ok(NewOrder {
        customer,
        // Due at noon of the day picked.
        due: due.and_hms_opt(12, 0, 0).unwrap_or_default().and_utc(),
        lines,
    })
}

/// Store the order through the backend; `created` gets its number.
fn save(
    entries: Vec<Entry>,
    created: Rc<Cell<Option<OrderNumber>>>,
    cx: &mut App,
) -> Task<Result<(), SaveError>> {
    let order = match read(&entries) {
        Ok(order) => order,
        Err(error) => return Task::ready(Err(error)),
    };
    let request = backend(cx).create_order(order);
    cx.spawn(async move |_| {
        let order = request.await.map_err(save_error)?;
        created.set(Some(order.number));
        Ok(())
    })
}

impl Render for NewOrderForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let t = tokens(cx);
        let form = self.form.read(cx);
        let status = form.status().clone();
        let lines = (1..=self.lines).map(|line| {
            div()
                .flex()
                .items_start()
                .gap(space::S8)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(form.field(&product_id(line))),
                )
                .child(
                    div()
                        .w(px(112.))
                        .flex_none()
                        .child(form.field(&quantity_id(line))),
                )
        });
        let lines: Vec<_> = lines.collect();
        let fields = div()
            .flex()
            .flex_col()
            .gap(t.metrics.gap)
            .child(form.field("customer"))
            .child(form.field("due"));
        let total = self.total(cx);
        let saving = status == FormStatus::Saving;
        let entity = self.form.clone();
        div()
            .flex()
            .flex_col()
            .gap(t.metrics.gap)
            .child(fields)
            .children(lines)
            .child(
                div().flex().child(
                    Button::new("new-order-line", "Add line")
                        .icon(icon(Icon::Add))
                        .variant(ButtonVariant::Ghost)
                        .disabled(self.lines >= MAX_LINES)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.lines = (this.lines + 1).min(MAX_LINES);
                            cx.notify();
                        })),
                ),
            )
            .child(DataRow::new("Total", money(&f, total)))
            .children(match &status {
                FormStatus::Failed(message) => Some(status_text(Tone::Bad, message.clone(), cx)),
                _ => None,
            })
            .child(
                div().flex().justify_end().pt(space::S8).child(
                    Button::new("new-order-save", "Take order")
                        .loading(saving)
                        .when(status == FormStatus::Saved, |b| b.done("Taken"))
                        .on_click(move |_, window, cx| {
                            entity.update(cx, |form, cx| form.save(window, cx));
                        }),
                ),
            )
    }
}
