//! Pricing: each value saves as it is entered (on Enter or leaving the field), and the
//! suggested prices follow what is typed.

use veelume_kit::format::Format;
use veelume_kit::gpui::component::input::{InputEvent, InputState};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AsyncWindowContext, Context, Entity, Subscription, Task, WeakEntity, Window, div, px,
};
use veelume_kit::parts::{
    DataRow, TextField, Tone, settings_page, settings_row, settings_section, skeleton_rows,
    status_text, text_field_state,
};
use veelume_kit::space;

use crate::backend::{Pricing, backend, changed};
use crate::model::{Cents, WorkshopProfile};
use crate::pages::{Load, failure, money, pending};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Rate,
    Overhead,
    Margin,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Rate => "Hourly rate",
            Field::Overhead => "Overhead",
            Field::Margin => "Margin",
        }
    }
}

pub struct PricingPage {
    state: Load<Pricing>,
    rate: Entity<InputState>,
    overhead: Entity<InputState>,
    margin: Entity<InputState>,
    /// The field being saved now.
    saving: Option<Field>,
    message: Option<(Tone, String)>,
    _load: Task<()>,
    _fields: Vec<Subscription>,
}

impl PricingPage {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let rate = text_field_state("Euros per hour", false, window, cx);
        let overhead = text_field_state("Percent", false, window, cx);
        let margin = text_field_state("Percent", false, window, cx);
        let fields = [
            (&rate, Field::Rate),
            (&overhead, Field::Overhead),
            (&margin, Field::Margin),
        ]
        .into_iter()
        .map(|(state, field)| {
            cx.subscribe_in(
                state,
                window,
                move |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.save(field, window, cx)
                    }
                    InputEvent::Focus => {}
                },
            )
        })
        .collect();
        let mut page = Self {
            state: Load::Loading,
            rate,
            overhead,
            margin,
            saving: None,
            message: None,
            _load: Task::ready(()),
            _fields: fields,
        };
        page.load(window, cx);
        page
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.state = Load::Loading;
        let request = backend(cx).pricing();
        self._load = cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = request.await;
                this.update_in(cx, |this, window, cx| {
                    if let Ok(pricing) = &result {
                        this.fill(&pricing.profile, window, cx);
                    }
                    this.state = result.into();
                    cx.notify();
                })
                .ok();
            },
        );
        cx.notify();
    }

    fn fill(&self, profile: &WorkshopProfile, window: &mut Window, cx: &mut Context<'_, Self>) {
        let rate = format!(
            "{}.{:02}",
            profile.hourly_rate / 100,
            profile.hourly_rate % 100
        );
        for (field, value) in [
            (&self.rate, rate),
            (&self.overhead, profile.overhead_percent.to_string()),
            (&self.margin, profile.margin_percent.to_string()),
        ] {
            field.update(cx, |field, cx| field.set_value(value, window, cx));
        }
    }

    /// The profile as the fields say, where they parse.
    fn typed(&self, cx: &Context<'_, Self>) -> Option<WorkshopProfile> {
        let mut profile = self.state.ready()?.profile.clone();
        if let Some(rate) = parse_cents(&self.rate.read(cx).value()) {
            profile.hourly_rate = rate;
        }
        if let Ok(overhead) = self.overhead.read(cx).value().trim().parse() {
            profile.overhead_percent = overhead;
        }
        if let Ok(margin) = self.margin.read(cx).value().trim().parse() {
            profile.margin_percent = margin;
        }
        Some(profile)
    }

    /// Save `field` if its value parses and differs from what is saved.
    fn save(&mut self, field: Field, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(saved) = self.state.ready().map(|p| p.profile.clone()) else {
            return;
        };
        let text = match field {
            Field::Rate => self.rate.read(cx).value(),
            Field::Overhead => self.overhead.read(cx).value(),
            Field::Margin => self.margin.read(cx).value(),
        };
        let percent = text.trim().parse::<u32>().ok().filter(|p| *p <= 500);
        let change: Box<dyn FnOnce(&mut WorkshopProfile)> = match field {
            Field::Rate => match parse_cents(&text).filter(|c| *c > 0) {
                Some(rate) if rate == saved.hourly_rate => return,
                Some(rate) => Box::new(move |p| p.hourly_rate = rate),
                None => {
                    return self.refuse("Enter the hourly rate in euros, like 52.50.", cx);
                }
            },
            Field::Overhead => match percent {
                Some(v) if v == saved.overhead_percent => return,
                Some(v) => Box::new(move |p| p.overhead_percent = v),
                None => return self.refuse("Enter the overhead as a whole percent, like 18.", cx),
            },
            Field::Margin => match percent {
                Some(v) if v == saved.margin_percent => return,
                Some(v) => Box::new(move |p| p.margin_percent = v),
                None => return self.refuse("Enter the margin as a whole percent, like 25.", cx),
            },
        };
        self.saving = Some(field);
        self.message = None;
        let request = backend(cx).update_profile(change);
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = request.await;
                this.update_in(cx, |this, _, cx| {
                    this.saving = None;
                    match result {
                        Ok(profile) => {
                            if let Some(pricing) = this.state.ready_mut() {
                                pricing.profile = profile;
                            }
                            this.message =
                                Some((Tone::Success, format!("{} saved.", field.name())));
                            changed(cx);
                        }
                        Err(error) => this.message = Some((Tone::Destructive, error.to_string())),
                    }
                    cx.notify();
                })
                .ok();
            },
        )
        .detach();
        cx.notify();
    }

    fn refuse(&mut self, reason: &str, cx: &mut Context<'_, Self>) {
        self.message = Some((Tone::Destructive, reason.into()));
        cx.notify();
    }
}

/// Euros as typed (`52`, `52.5`, `52,50`) in cents; `None` for anything else.
pub fn parse_cents(text: &str) -> Option<Cents> {
    let text = text.trim().replace(',', ".");
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if whole.is_empty() || fraction.len() > 2 || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let euros: Cents = whole.parse().ok().filter(|e: &Cents| *e >= 0)?;
    let cents: Cents = format!("{fraction:0<2}").parse().ok()?;
    Some(euros * 100 + cents)
}

impl Render for PricingPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let typed = self.typed(cx);
        let content = match &self.state {
            Load::Loading => div().child(skeleton_rows(6)).into_any_element(),
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                failure(
                    "pricing",
                    error,
                    move |window, cx| {
                        page.update(cx, |this, cx| this.load(window, cx)).ok();
                    },
                    cx,
                )
            }
            Load::Ready(pricing) => {
                let profile = typed.unwrap_or_else(|| pricing.profile.clone());
                let field =
                    |state: &Entity<InputState>| div().w(px(120.)).child(TextField::new(state));
                let rates = settings_section(None, None, true, cx)
                    .child(settings_row(
                        "Hourly rate",
                        Some("What an hour in the workshop costs, in euros.".into()),
                        field(&self.rate),
                        cx,
                    ))
                    .child(settings_row(
                        "Overhead",
                        Some("Rent, tools and power, as a percent on top of cost.".into()),
                        field(&self.overhead),
                        cx,
                    ))
                    .child(settings_row(
                        "Margin",
                        Some("Profit, as a percent on top of cost and overhead.".into()),
                        field(&self.margin),
                        cx,
                    ))
                    .children(
                        self.message
                            .as_ref()
                            .map(|(tone, text)| status_text(*tone, text.clone(), cx)),
                    );
                let suggested = settings_section(
                    Some("Suggested prices".into()),
                    Some("Worked out from the rates above as you type; the price list is not changed.".into()),
                    false,
                    cx,
                )
                .child(div().flex().flex_col().children(pricing.products.iter().map(
                    |(product, material_cost)| {
                        DataRow::new(
                            product.name.clone(),
                            money(&f, profile.price_for(*material_cost, product.minutes)),
                        )
                        .detail(format!("now {}", money(&f, product.price)))
                    },
                )));
                div()
                    .flex()
                    .flex_col()
                    .child(rates)
                    .child(suggested)
                    .into_any_element()
            }
        };
        settings_page(
            "Pricing",
            None,
            div()
                .flex()
                .flex_col()
                .gap(space::S12)
                .child(content)
                .children(pending(
                    "Form: save-as-you-go fields that confirm each save beside the field, \
                     with a unit inside the field (euros, percent)",
                    cx,
                )),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::parse_cents;

    #[test]
    fn euros_parse_to_cents() {
        assert_eq!(parse_cents("52"), Some(5_200));
        assert_eq!(parse_cents(" 52.5 "), Some(5_250));
        assert_eq!(parse_cents("52,05"), Some(5_205));
        assert_eq!(parse_cents("0.99"), Some(99));
        assert_eq!(parse_cents("52.505"), None);
        assert_eq!(parse_cents("-3"), None);
        assert_eq!(parse_cents("fifty"), None);
        assert_eq!(parse_cents(".5"), None);
    }
}
