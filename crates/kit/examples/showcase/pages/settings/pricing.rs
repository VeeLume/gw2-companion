//! Pricing: the rates on top of cost and every product's price, as lists of values
//! edited in place and saved as they are entered. A price follows the one the rates
//! suggest (Calculated) until the workshop sets its own (Edit); Set by you shows it
//! was, and its reset goes back to following the calculation.

use veelume_kit::format::{Currency, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, Subscription, Task, Window, div};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::parts::{
    FailedPage, Field, Form, FormEvent, LoadState, SaveError, Shown, TypeScale as _, Value,
    section, section_header, settings_page, skeleton_rows, value_list,
};
use veelume_kit::tokens;

use crate::backend::{Pricing, Revision, backend, changed};
use crate::model::{Cents, ProductId, WorkshopProfile};
use crate::pages::{load, open_settings, save_error};

/// The rates' ids, in the order they show.
const RATES: [&str; 3] = ["rate", "overhead", "margin"];

pub struct PricingPage {
    state: LoadState<Pricing>,
    /// Made once the pricing is in; made again in another language.
    form: Option<Entity<Form>>,
    /// The pricing changed (the hourly rate, say): the calculations follow.
    recalculate: bool,
    _load: Task<()>,
    _subscriptions: Vec<Subscription>,
}

pub fn price_id(product: ProductId) -> String {
    format!("price-{product}")
}

impl PricingPage {
    pub fn new(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            state: LoadState::new(),
            form: None,
            recalculate: false,
            _load: Task::ready(()),
            _subscriptions: vec![
                cx.observe_global::<Revision>(|this, cx| this.load(cx)),
                // The labels are the form's: it is made again in the new words.
                l10n::observe(cx, |this: &mut Self, cx| {
                    this.form = None;
                    cx.notify();
                }),
            ],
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

    /// The form, once made (tests).
    #[cfg(test)]
    pub fn form(&self) -> Option<Entity<Form>> {
        self.form.clone()
    }

    /// The first product's id, once the pricing is in (tests, `--open`).
    pub fn first_product(&self) -> Option<ProductId> {
        self.state.data()?.products.first().map(|(p, _)| p.id)
    }

    /// Set a price over its calculation, as a user would (`--open price-overridden`):
    /// Edit on the first product's row, a round price, Enter.
    pub fn demonstrate(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(form), Some(first)) = (self.form_for(window, cx), self.first_product()) else {
            return;
        };
        let field = form.read(cx).field(&price_id(first));
        field.update(cx, |f, cx| {
            f.begin_edit(window, cx);
            f.enter("1450", window, cx);
        });
        // Enter once the input is drawn and focused (the frame after next).
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            cx.update(|window, cx| crate::app::press(window, cx, "enter"))
                .ok();
        })
        .detach();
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
        let fields = fields(&pricing, &Format::of(cx));
        let form = cx.new(|cx| Form::save_as_you_go(fields, save, window, cx));
        self._subscriptions.push(cx.subscribe_in(
            &form,
            window,
            |this, _, event: &FormEvent, window, cx| {
                if let FormEvent::Edited(id) = event
                    && RATES.contains(&id.as_ref())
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
            let form = form.read(cx);
            if let Some(rate) = form.value("rate", cx).and_then(|v| v.money()) {
                profile.hourly_rate = rate;
            }
            let percent = |id: &str| form.value(id, cx).and_then(|v| v.number());
            if let Some(overhead) = percent("overhead") {
                profile.overhead_percent = overhead.round().max(0.) as u32;
            }
            if let Some(margin) = percent("margin") {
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

/// Store one value as it is entered: a rate on the profile, a price on its product
/// (following the calculation stores no price of its own).
fn save(entry: veelume_kit::parts::Entry, cx: &mut App) -> Task<Result<(), SaveError>> {
    let t = Texts::of(cx);
    let request: Task<Result<(), SaveError>> = match entry.id.as_ref() {
        "rate" => {
            let rate = entry.value.money().unwrap_or(0);
            let request = backend(cx).update_profile(move |p| p.hourly_rate = rate);
            cx.spawn(async move |_| request.await.map(|_| ()).map_err(|e| save_error(e, t)))
        }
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
            cx.spawn(async move |_| request.await.map(|_| ()).map_err(|e| save_error(e, t)))
        }
        id => {
            let Some(product) = id.strip_prefix("price-").and_then(|n| n.parse().ok()) else {
                return Task::ready(Ok(()));
            };
            let price = (!entry.calculated).then(|| entry.value.money()).flatten();
            let request = backend(cx).set_product_price(product, price);
            cx.spawn(async move |_| request.await.map(|_| ()).map_err(|e| save_error(e, t)))
        }
    };
    cx.spawn(async move |cx| {
        request.await?;
        cx.update(changed);
        Ok(())
    })
}

fn fields(pricing: &Pricing, f: &Format) -> Vec<Field> {
    let profile = &pricing.profile;
    let percent = |id: &'static str, label: String, value: u32, hint: String, expect: String| {
        Field::number(id, label)
            .unit("%")
            .range(Some(0.), Some(200.))
            .value(f64::from(value))
            .expect(expect)
            .hint(hint)
            .row()
    };
    let mut fields = vec![
        Field::money("rate", tr!(f, "pricing-rate"), Currency::EUR)
            .unit(tr!(f, "pricing-rate-unit"))
            .value(Value::Money(Some(profile.hourly_rate)))
            .range(Some(1.), None)
            .expect(tr!(f, "pricing-rate-expect"))
            .hint(tr!(f, "pricing-rate-hint"))
            .row(),
        percent(
            "overhead",
            tr!(f, "pricing-overhead"),
            profile.overhead_percent,
            tr!(f, "pricing-overhead-hint"),
            tr!(f, "pricing-percent-expect", example = 18),
        ),
        percent(
            "margin",
            tr!(f, "pricing-margin"),
            profile.margin_percent,
            tr!(f, "pricing-margin-hint"),
            tr!(f, "pricing-percent-expect", example = 25),
        ),
    ];
    fields.extend(pricing.products.iter().map(|(product, cost)| {
        let suggested: Cents = profile.price_for(*cost, product.minutes);
        let field = Field::money(price_id(product.id), product.name.clone(), Currency::EUR)
            .calculated(Value::Money(Some(suggested)))
            .range(Some(0.01), None)
            .expect(tr!(f, "pricing-price-expect"))
            .row();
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
        let content = match shown {
            Err(problem) => {
                let page = cx.entity().downgrade();
                return div()
                    .size_full()
                    .child(
                        FailedPage::new("pricing-failed", tr!(cx, "settings-pricing"), problem)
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
                match form {
                    None => div().into_any_element(),
                    Some(form) => {
                        let products: Vec<ProductId> = self
                            .state
                            .data()
                            .map(|p| p.products.iter().map(|(p, _)| p.id).collect())
                            .unwrap_or_default();
                        let f = Format::of(cx);
                        let form = form.read(cx);
                        let rates = value_list(RATES.map(|id| form.field(id)));
                        let prices =
                            value_list(products.iter().map(|id| form.field(&price_id(*id))));
                        let muted = tokens(cx).color.role.muted;
                        div()
                            .flex()
                            .flex_col()
                            .child(section_header(tr!(cx, "pricing-rates"), None, cx))
                            .child(rates)
                            .child(
                                section(
                                    section_header(
                                        tr!(cx, "pricing-prices"),
                                        Some(f.count(products.len()).text.into()),
                                        cx,
                                    ),
                                    cx,
                                )
                                .child(
                                    div()
                                        .type_caption()
                                        .text_color(muted)
                                        .child(tr!(cx, "pricing-prices-hint")),
                                )
                                .child(prices),
                            )
                            .into_any_element()
                    }
                }
            }
        };
        settings_page(tr!(cx, "settings-pricing"), None, content, cx).into_any_element()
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
