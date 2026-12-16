//! Pricing: the rates on top of cost and every product's price, each saved as it is
//! entered. A price follows the one the rates suggest (Calculated) until the workshop
//! types its own; Use calculated goes back to following it.

use veelume_kit::format::{Currency, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::parts::{
    DataRow, FailedPage, Field, Form, FormEvent, LoadState, SaveError, Shown, Value, settings_page,
    settings_section, skeleton_rows,
};
use veelume_kit::{space, tokens};

use crate::backend::{Pricing, Revision, backend, changed};
use crate::model::{Cents, ProductId, WorkshopProfile};
use crate::pages::new_order::save_error;
use crate::pages::{load, money, open_settings};

pub struct PricingPage {
    state: LoadState<Pricing>,
    /// Made once the pricing is in.
    form: Option<Entity<Form>>,
    /// The pricing changed (the hourly rate, say): the calculations follow.
    recalculate: bool,
    _load: Task<()>,
    _subscriptions: Vec<Subscription>,
}

fn price_id(product: ProductId) -> String {
    format!("price-{product}")
}

impl PricingPage {
    pub fn new(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            state: LoadState::new(),
            form: None,
            recalculate: false,
            _load: Task::ready(()),
            _subscriptions: vec![cx.observe_global::<Revision>(|this, cx| this.load(cx))],
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).pricing();
        self._load = load(
            self,
            |p| &mut p.state,
            request,
            |this, _| this.recalculate = true,
            cx,
        );
    }

    /// Type a price over its calculation, as a user would (`--open price-overridden`).
    pub fn demonstrate(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(form) = self.form_for(window, cx) else {
            return;
        };
        let Some(first) = self.state.data().and_then(|p| p.products.first()) else {
            return;
        };
        let field = form.read(cx).field(&price_id(first.0.id));
        field.update(cx, |f, cx| f.enter("1450", window, cx));
    }

    fn form_for(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Entity<Form>> {
        if let Some(form) = &self.form {
            return Some(form.clone());
        }
        let pricing = self.state.data()?.clone();
        let form = cx.new(|cx| {
            Form::save_as_you_go(
                fields(&pricing),
                |entry, cx| {
                    let request: Task<Result<(), SaveError>> = match entry.id.as_ref() {
                        "overhead" | "margin" => {
                            let percent = entry.value.number().unwrap_or(0.).round() as u32;
                            let overhead = entry.id.as_ref() == "overhead";
                            let request = backend(cx).update_profile(move |p| {
                                if overhead {
                                    p.overhead_percent = percent;
                                } else {
                                    p.margin_percent = percent;
                                }
                            });
                            cx.spawn(async move |_| request.await.map(|_| ()).map_err(save_error))
                        }
                        id => {
                            let Some(product) =
                                id.strip_prefix("price-").and_then(|n| n.parse().ok())
                            else {
                                return Task::ready(Ok(()));
                            };
                            // Following the calculation stores no price of its own.
                            let price = (!entry.calculated).then(|| entry.value.money()).flatten();
                            let request = backend(cx).set_product_price(product, price);
                            cx.spawn(async move |_| request.await.map(|_| ()).map_err(save_error))
                        }
                    };
                    cx.spawn(async move |cx| {
                        request.await?;
                        cx.update(changed);
                        Ok(())
                    })
                },
                window,
                cx,
            )
        });
        self._subscriptions.push(cx.subscribe_in(
            &form,
            window,
            |this, _, event: &FormEvent, window, cx| {
                if let FormEvent::Edited(id) = event
                    && (id == "overhead" || id == "margin")
                {
                    this.calculate(window, cx);
                }
            },
        ));
        self.form = Some(form.clone());
        Some(form)
    }

    /// The profile as the rates now typed say, for the calculations.
    fn typed(&self, cx: &App) -> Option<WorkshopProfile> {
        let mut profile = self.state.data()?.profile.clone();
        if let Some(form) = &self.form {
            let read = |id: &str| form.read(cx).value(id, cx).and_then(|v| v.number());
            if let Some(overhead) = read("overhead") {
                profile.overhead_percent = overhead.round().max(0.) as u32;
            }
            if let Some(margin) = read("margin") {
                profile.margin_percent = margin.round().max(0.) as u32;
            }
        }
        Some(profile)
    }

    /// Every product's suggested price, from the rates as typed.
    fn calculate(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(form), Some(profile), Some(pricing)) = (
            self.form.clone(),
            self.typed(cx),
            self.state.data().cloned(),
        ) else {
            return;
        };
        form.update(cx, |form, cx| {
            for (product, cost) in &pricing.products {
                let price = profile.price_for(*cost, product.minutes);
                form.set_calculated(&price_id(product.id), Value::Money(Some(price)), window, cx);
            }
        });
    }
}

fn fields(pricing: &Pricing) -> Vec<Field> {
    let profile = &pricing.profile;
    let f = Format::new(veelume_kit::format::Locale::En);
    let mut fields = vec![
        Field::number("overhead", "Overhead")
            .unit("%")
            .range(Some(0.), Some(200.))
            .value(f64::from(profile.overhead_percent))
            .width(px(140.))
            .expect("Enter a whole percent from 0 to 200, like 18")
            .hint("Rent, tools and power, on top of materials and work."),
        Field::number("margin", "Margin")
            .unit("%")
            .range(Some(0.), Some(200.))
            .value(f64::from(profile.margin_percent))
            .width(px(140.))
            .expect("Enter a whole percent from 0 to 200, like 25")
            .hint("Profit, on top of cost and overhead."),
    ];
    fields.extend(pricing.products.iter().map(|(product, cost)| {
        let suggested: Cents = profile.price_for(*cost, product.minutes);
        let hours = f64::from(product.minutes) / 60.;
        let hours = f.amount(hours, if hours.fract() == 0. { 0 } else { 1 }, "h");
        let field = Field::money(price_id(product.id), product.name.clone(), Currency::EUR)
            .width(px(180.))
            .calculated(Value::Money(Some(suggested)))
            .range(Some(0.01), None)
            .expect("Enter a price in euros, like 1450")
            .hint(format!(
                "Materials {} and {} of work.",
                money(&f, *cost).text,
                hours.text
            ));
        match product.price {
            Some(own) => field.value(Value::Money(Some(own))),
            None => field,
        }
    }));
    fields
}

impl Render for PricingPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let shown = match self.state.shown(cx) {
            Shown::Failed(problem) => Err(problem.clone()),
            Shown::Data { .. } => Ok(true),
            _ => Ok(false),
        };
        let content =
            match shown {
                Err(problem) => {
                    let page = cx.entity().downgrade();
                    return div()
                        .size_full()
                        .child(
                            FailedPage::new("pricing-failed", "Pricing", problem)
                                .on_retry(move |_, _, cx| {
                                    page.update(cx, |this, cx| this.load(cx)).ok();
                                })
                                .on_settings(open_settings),
                        )
                        .into_any_element();
                }
                Ok(false) => div()
                    .when(self.state.data().is_none(), |el| el.child(skeleton_rows(8)))
                    .into_any_element(),
                Ok(true) => {
                    let form = self.form_for(window, cx);
                    if std::mem::take(&mut self.recalculate) {
                        self.calculate(window, cx);
                    }
                    let f = Format::of(cx);
                    let gap = tokens(cx).metrics.gap;
                    let rate = self
                        .state
                        .data()
                        .map(|p| money(&f, p.profile.hourly_rate))
                        .unwrap_or_default();
                    match form {
                        None => div().into_any_element(),
                        Some(form) => {
                            let fields = form.read(cx).fields().to_vec();
                            let (rates, prices) = fields.split_at(2.min(fields.len()));
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    settings_section(None, None, true, cx)
                                        .child(
                                            DataRow::new("Hourly rate", rate)
                                                .detail("Set in the workshop profile"),
                                        )
                                        .child(div().flex().flex_wrap().gap(gap).children(
                                            rates.iter().map(|field| {
                                                div().w(px(288.)).child(field.clone())
                                            }),
                                        )),
                                )
                                .child(
                                    settings_section(
                                        Some("Prices".into()),
                                        Some(
                                            "Each follows the price the rates suggest. Type your \
                                         own to round it; Use calculated goes back."
                                                .into(),
                                        ),
                                        false,
                                        cx,
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap_x(space::S24)
                                            .gap_y(gap)
                                            .children(prices.iter().map(|field| {
                                                div().w(px(288.)).child(field.clone())
                                            })),
                                    ),
                                )
                                .into_any_element()
                        }
                    }
                }
            };
        settings_page("Pricing", None, content, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::model::Data;

    #[test]
    fn suggested_prices_follow_the_rates() {
        let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 16, 9, 30, 0).unwrap();
        let mut data = Data::seed(now);
        let product = data.products[0].clone();
        let before = data.suggested_price(&product);
        data.profile.margin_percent += 10;
        assert!(data.suggested_price(&product) > before);
    }
}
