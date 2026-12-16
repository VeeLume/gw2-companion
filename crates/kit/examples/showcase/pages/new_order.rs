//! New order: a form in a side sheet beside the orders (from the Orders page, N, the
//! palette, or a customer without orders yet): the customer, the due date, and up to
//! four lines of a product and how many (a stepper). It saves as a whole, through the
//! backend; a refusal keeps the sheet open with what was entered.
//!
//! A sheet rather than a dialog: the form is long (up to four lines and a total), the
//! orders stay in view beside it, and it saves asynchronously, so it closes itself
//! once the order is taken rather than when a button is pressed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrono::{Duration, NaiveDate};
use veelume_kit::format::Format;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::l10n::Texts;
use veelume_kit::overlay::{Sheet, Toast, close_overlay};
use veelume_kit::parts::{
    Button, ButtonVariant, Choice, DataRow, Entry, Field, Form, FormEvent, FormStatus, Icon,
    SaveError, Stepper, Tone, TypeScale as _, Value, icon, status_text,
};
use veelume_kit::{space, tokens};

use super::{money, order_name, save_error};
use crate::app::navigate;
use crate::backend::{NewOrder, OrderFilter, backend, changed};
use crate::model::{Cents, CustomerId, OrderNumber, ProductId};
use crate::route::Route;

/// The most lines the form takes.
pub const MAX_LINES: usize = 4;
/// The most of one product a line takes.
const MAX_QUANTITY: i64 = 99;

/// Open the new order form in a side sheet, for `customer` if given.
pub fn open(
    customer: Option<CustomerId>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<NewOrderForm> {
    let view = cx.new(|cx| NewOrderForm::new(customer, window, cx));
    let content = view.clone();
    Sheet::new(tr!(cx, "new-order"))
        .width(px(460.))
        .content(move |_, _| content.clone())
        .open(window, cx);
    view
}

pub struct NewOrderForm {
    form: Entity<Form>,
    /// How many of each line's product: the steppers' values, read when saving.
    quantities: Rc<RefCell<Vec<u32>>>,
    /// How many lines show.
    lines: usize,
    /// Each product's list price, for the total.
    prices: Vec<(ProductId, Cents)>,
    _saved: Subscription,
}

impl NewOrderForm {
    fn new(customer: Option<CustomerId>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let t = Texts::of(cx);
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
        let after_today = tr!(t, "new-order-due-after-today");
        let mut fields = vec![
            Field::select("customer", tr!(t, "new-order-customer"), customers)
                .expect(tr!(t, "new-order-customer-expect"))
                .value(Value::Choice(customer.map(|c| c.to_string().into()))),
            Field::date("due", tr!(t, "new-order-due"))
                .value(today + Duration::days(21))
                .width(px(220.))
                .check(move |value| match value.date() {
                    Some(day) if day <= today => Err(after_today.clone().into()),
                    _ => Ok(()),
                })
                .hint(tr!(t, "new-order-due-hint")),
        ];
        for line in 1..=MAX_LINES {
            let product = Field::select(
                product_id(line),
                tr!(t, "new-order-product"),
                products.clone(),
            )
            .expect(tr!(t, "new-order-product-expect"));
            fields.push(if line == 1 {
                product
            } else {
                product.optional()
            });
        }
        let quantities = Rc::new(RefCell::new(vec![1; MAX_LINES]));
        let created: Rc<Cell<Option<OrderNumber>>> = Rc::default();
        let (store, counts) = (created.clone(), quantities.clone());
        let form = cx.new(|cx| {
            Form::save_together(
                fields,
                move |entries, cx| save(entries, &counts.borrow(), store.clone(), cx),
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
                            let t = Texts::of(cx);
                            Toast::new(tr!(t, "new-order-taken", order = order_name(number, t)))
                                .show(window, cx);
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
            quantities,
            lines: 1,
            prices: index.products.iter().map(|(id, _, p)| (*id, *p)).collect(),
            _saved: saved,
        }
    }

    #[cfg(test)]
    pub fn form(&self) -> Entity<Form> {
        self.form.clone()
    }

    /// Set how many of line `line` (1-based), as its stepper does.
    pub fn set_quantity(&mut self, line: usize, quantity: u32, cx: &mut Context<'_, Self>) {
        if let Some(slot) = self.quantities.borrow_mut().get_mut(line - 1) {
            *slot = quantity;
        }
        cx.notify();
    }

    /// The order's total as entered so far: each line with a product.
    fn total(&self, cx: &App) -> Cents {
        let form = self.form.read(cx);
        let quantities = self.quantities.borrow();
        (1..=self.lines)
            .filter_map(|line| {
                let product: ProductId =
                    form.value(&product_id(line), cx)?.choice()?.parse().ok()?;
                let price = self.prices.iter().find(|(id, _)| *id == product)?.1;
                Some(price * i64::from(quantities[line - 1]))
            })
            .sum()
    }
}

fn product_id(line: usize) -> String {
    format!("product-{line}")
}

/// Read the entries and the quantities into a new order, or say which field is wrong.
fn read(entries: &[Entry], quantities: &[u32], t: Texts) -> Result<NewOrder, SaveError> {
    let value = |id: &str| {
        entries
            .iter()
            .find(|e| e.id.as_ref() == id)
            .map(|e| &e.value)
    };
    let refused = |reason: String| SaveError::new(tr!(t, "not-saved", reason = reason));
    let customer = value("customer")
        .and_then(Value::choice)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| refused(tr!(t, "new-order-no-customer")))?;
    let due: NaiveDate = value("due")
        .and_then(Value::date)
        .ok_or_else(|| refused(tr!(t, "new-order-no-due")))?;
    let lines = (1..=MAX_LINES)
        .filter_map(|line| {
            let product = value(&product_id(line))
                .and_then(Value::choice)
                .and_then(|c| c.parse::<ProductId>().ok())?;
            Some((product, quantities[line - 1].max(1)))
        })
        .collect();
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
    quantities: &[u32],
    created: Rc<Cell<Option<OrderNumber>>>,
    cx: &mut App,
) -> Task<Result<(), SaveError>> {
    let t = Texts::of(cx);
    let order = match read(&entries, quantities, t) {
        Ok(order) => order,
        Err(error) => return Task::ready(Err(error)),
    };
    let request = backend(cx).create_order(order);
    cx.spawn(async move |_| {
        let order = request.await.map_err(|e| save_error(e, t))?;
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
        let quantities = self.quantities.borrow().clone();
        let quantity_label = tr!(cx, "new-order-quantity");
        let lines: Vec<_> = (1..=self.lines)
            .map(|line| {
                let this = cx.entity().downgrade();
                div()
                    .flex()
                    .items_end()
                    .gap(space::S8)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(form.field(&product_id(line))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .gap(space::S4)
                            .child(div().type_label().child(quantity_label.clone()))
                            .child(
                                Stepper::new(
                                    ("new-order-quantity", line),
                                    i64::from(quantities[line - 1]),
                                )
                                .range(1, MAX_QUANTITY)
                                .label(quantity_label.clone())
                                .on_change(move |value, _, cx| {
                                    let quantity = (*value).clamp(1, MAX_QUANTITY) as u32;
                                    this.update(cx, |this, cx| {
                                        this.set_quantity(line, quantity, cx)
                                    })
                                    .ok();
                                }),
                            ),
                    )
            })
            .collect();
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
                    Button::new("new-order-line", tr!(cx, "new-order-add-line"))
                        .icon(icon(Icon::Add))
                        .variant(ButtonVariant::Ghost)
                        .disabled(self.lines >= MAX_LINES)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.lines = (this.lines + 1).min(MAX_LINES);
                            cx.notify();
                        })),
                ),
            )
            .child(DataRow::new(tr!(cx, "order-total"), money(&f, total)))
            .children(match &status {
                FormStatus::Failed(message) => Some(status_text(Tone::Bad, message.clone(), cx)),
                _ => None,
            })
            .child(
                div().flex().justify_end().pt(space::S8).child(
                    Button::new("new-order-save", tr!(cx, "new-order-save"))
                        .loading(saving)
                        .when(status == FormStatus::Saved, |b| {
                            b.done(tr!(cx, "new-order-saved"))
                        })
                        .on_click(move |_, window, cx| {
                            entity.update(cx, |form, cx| form.save(window, cx));
                        }),
                ),
            )
    }
}
