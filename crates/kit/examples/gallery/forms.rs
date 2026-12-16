//! The forms page: a workshop profile saved together, pricing saved as you go (with a
//! calculated price), deliveries with the date and time pickers, a switch that acts at
//! once, and the destructive section at the end.
//!
//! `--form-state changed|saving|failed|rejected|saved|overridden|leave|date|time`
//! puts the forms in that state once the page has drawn, so a snapshot shows it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use chrono::NaiveDate;
use veelume_kit::dev::DevFlags;
use veelume_kit::format::Currency;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, SharedString, Subscription, Task, Window, div, px};
use veelume_kit::overlay::{Guard, Removal};
use veelume_kit::parts::{
    Button, ButtonVariant, Choice, Entry, Field, Form, FormEvent, SaveError, Switch, Tone,
    TypeScale as _, Value, card, destructive_section, page, page_heading, settings_row,
    status_text,
};
use veelume_kit::{space, tokens};

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<FormsPage> {
    window.use_keyed_state("forms-page", cx, FormsPage::new)
}

/// The workshop's rate the pricing calculation starts from, euros per hour.
const RATE: f64 = 48.;

/// A pretend store: how long a save takes and whether it fails.
#[derive(Default)]
struct Backend {
    slow: Cell<bool>,
    reject_profile: Cell<bool>,
    reject_pricing: Cell<bool>,
}

impl Backend {
    fn delay(&self) -> Duration {
        if self.slow.get() {
            Duration::from_secs(60)
        } else {
            Duration::from_millis(300)
        }
    }

    fn save_profile(
        self: &Rc<Self>,
        entries: Vec<Entry>,
        cx: &mut App,
    ) -> Task<Result<(), SaveError>> {
        let (delay, reject) = (self.delay(), self.reject_profile.get());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            if reject {
                return Err(
                    SaveError::new("Not saved: another workshop has this name.").field(
                        "name",
                        "Another workshop already has this name. Pick another one.",
                    ),
                );
            }
            eprintln!("profile saved: {} fields", entries.len());
            Ok(())
        })
    }

    fn save_field(self: &Rc<Self>, entry: Entry, cx: &mut App) -> Task<Result<(), SaveError>> {
        let (delay, reject) = (
            self.delay(),
            self.reject_pricing.get() && entry.id == "margin",
        );
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            if reject {
                return Err(SaveError::new(
                    "Not saved: the server did not answer. Your value is kept.",
                ));
            }
            Ok(())
        })
    }
}

pub struct FormsPage {
    profile: Entity<Form>,
    pricing: Entity<Form>,
    deliveries: Entity<Form>,
    backend: Rc<Backend>,
    round_up: bool,
    note: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl FormsPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let backend = Rc::new(Backend::default());
        let store = backend.clone();
        let profile = cx.new(|cx| {
            Form::save_together(
                profile_fields(),
                move |entries, cx| store.save_profile(entries, cx),
                window,
                cx,
            )
        });
        let store = backend.clone();
        let pricing = cx.new(|cx| {
            Form::save_as_you_go(
                pricing_fields(),
                move |entry, cx| store.save_field(entry, cx),
                window,
                cx,
            )
        });
        let store = backend.clone();
        let deliveries = cx.new(|cx| {
            Form::save_as_you_go(
                delivery_fields(),
                move |entry, cx| store.save_field(entry, cx),
                window,
                cx,
            )
        });
        let subscriptions = vec![cx.subscribe_in(
            &pricing,
            window,
            |_, form, event: &FormEvent, window, cx| {
                if let FormEvent::Edited(id) = event
                    && id != "price"
                {
                    form.update(cx, |form, cx| {
                        let price = suggested_price(form, cx);
                        form.set_calculated("price", price, window, cx);
                    });
                }
            },
        )];
        let state = DevFlags::from_args(std::env::args().skip(1))
            .value_of("--form-state")
            .map(str::to_owned);
        if let Some(state) = state {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                this.update_in(cx, |this, window, cx| this.show(&state, window, cx))
                    .ok();
            })
            .detach();
        }
        Self {
            profile,
            pricing,
            deliveries,
            backend,
            round_up: true,
            note: None,
            _subscriptions: subscriptions,
        }
    }

    /// Put the forms in the state `--form-state` names, the way a user would.
    fn show(&mut self, state: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let enter =
            |form: &Entity<Form>, id: &str, text: &str, window: &mut Window, cx: &mut App| {
                let field = form.read(cx).field(id);
                field.update(cx, |f, cx| f.enter(text, window, cx));
            };
        let profile = self.profile.clone();
        let pricing = self.pricing.clone();
        match state {
            "changed" => {
                enter(&profile, "name", "Linden and Ash Joinery", window, cx);
                enter(&profile, "rate", "52", window, cx);
            }
            "saving" => {
                self.backend.slow.set(true);
                enter(&profile, "name", "Linden and Ash Joinery", window, cx);
                profile.update(cx, |f, cx| f.save(window, cx));
                enter(&pricing, "overhead", "22.5", window, cx);
            }
            "failed" => {
                self.backend.reject_pricing.set(true);
                enter(&profile, "name", "", window, cx);
                enter(&profile, "rate", "6.5", window, cx);
                profile.update(cx, |f, cx| f.save(window, cx));
                enter(&pricing, "margin", "35", window, cx);
            }
            "rejected" => {
                self.backend.reject_profile.set(true);
                enter(&profile, "name", "Oak and Iron", window, cx);
                profile.update(cx, |f, cx| f.save(window, cx));
            }
            "saved" => {
                enter(&profile, "rate", "52", window, cx);
                profile.update(cx, |f, cx| f.save(window, cx));
                enter(&pricing, "overhead", "22.5", window, cx);
            }
            "overridden" => enter(&pricing, "price", "75", window, cx),
            "leave" => {
                enter(&profile, "name", "Linden and Ash Joinery", window, cx);
                enter(&profile, "notes", "Closed in August.", window, cx);
                self.leave(window, cx);
            }
            "date" => {
                let field = profile.read(cx).field("opened");
                field.update(cx, |f, cx| f.open_picker(window, cx));
            }
            "time" => {
                let field = self.deliveries.read(cx).field("opens");
                field.update(cx, |f, cx| f.open_picker(window, cx));
            }
            other => eprintln!("--form-state {other}: no such state"),
        }
    }

    /// Go to another page, asking first when the profile has unsaved changes.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let this = cx.entity().downgrade();
        Form::leave(
            &self.profile,
            move |_, cx| {
                this.update(cx, |page, cx| {
                    page.note = Some("You left for the orders page.".into());
                    cx.notify();
                })
                .ok();
            },
            window,
            cx,
        );
    }

    fn delete_workshop(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let this = cx.entity().downgrade();
        Removal::new("Delete workshop", "Workshop deleted")
            .consequence("Its orders, customers and prices go with it.")
            .keep("Keep the workshop")
            .on_commit(move |_, cx| {
                this.update(cx, |page, cx| {
                    page.note = Some("The workshop would be gone now.".into());
                    cx.notify();
                })
                .ok();
            })
            .run(Guard::Confirm, window, cx);
    }
}

fn profile_fields() -> Vec<Field> {
    vec![
        Field::text("name", "Name")
            .value("Linden Joinery")
            .expect("Enter the workshop's name, as customers know it"),
        Field::text("address", "Address")
            .value("Mühlenweg 4, Lüneburg")
            .hint("Printed on quotes and invoices."),
        Field::number("rate", "Hourly rate")
            .unit("\u{20ac}/h")
            .value(RATE)
            .width(px(160.))
            .expect("Enter a whole number of euros, like 48")
            .hint("What an hour of work costs the customer."),
        Field::date("opened", "Opening date")
            .value(NaiveDate::from_ymd_opt(2019, 4, 1).unwrap_or_default())
            .width(px(220.)),
        Field::select(
            "country",
            "Country",
            vec![
                Choice::new("at", "Austria"),
                Choice::new("de", "Germany"),
                Choice::new("nl", "Netherlands"),
                Choice::new("ch", "Switzerland"),
            ],
        )
        .value(Value::Choice(Some("de".into())))
        .width(px(220.)),
        Field::multi_line("notes", "Notes")
            .optional()
            .placeholder("Holidays, parking, the side door")
            .hint("Only you see these."),
    ]
}

fn pricing_fields() -> Vec<Field> {
    vec![
        Field::number("overhead", "Overhead")
            .decimals(1)
            .unit("%")
            .range(Some(0.), Some(100.))
            .value(18.)
            .width(px(160.))
            .hint("Rent, tools and power, on top of the hourly rate."),
        Field::number("margin", "Margin")
            .decimals(1)
            .unit("%")
            .range(Some(0.), Some(100.))
            .value(25.)
            .width(px(160.)),
        Field::money("price", "Suggested price per hour", Currency::EUR)
            .unit("\u{20ac}/h")
            .width(px(200.))
            .calculated(Value::Money(Some(price(RATE, 18., 25.))))
            .expect("Enter a price in euros, like 70.80")
            .hint("The hourly rate with overhead and margin. Type your own to round it."),
    ]
}

fn delivery_fields() -> Vec<Field> {
    vec![
        Field::date_time("delivery", "Next timber delivery")
            .value(
                NaiveDate::from_ymd_opt(2026, 12, 18)
                    .and_then(|d| d.and_hms_opt(7, 30, 0))
                    .unwrap_or_default(),
            )
            .width(px(360.)),
        Field::time("opens", "Workshop opens at")
            .step(15)
            .value(chrono::NaiveTime::from_hms_opt(8, 0, 0).unwrap_or_default())
            .width(px(160.))
            .hint("Up and Down move it by a quarter hour."),
    ]
}

/// The suggested price per hour in cents.
fn price(rate: f64, overhead: f64, margin: f64) -> i64 {
    (rate * (1. + overhead / 100.) * (1. + margin / 100.) * 100.).round() as i64
}

fn suggested_price(form: &Form, cx: &App) -> Value {
    let read = |id: &str, default: f64| {
        form.value(id, cx)
            .and_then(|v| v.number())
            .unwrap_or(default)
    };
    Value::Money(Some(price(
        RATE,
        read("overhead", 18.),
        read("margin", 25.),
    )))
}

impl Render for FormsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let section = |title: &'static str, about: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(space::S2)
                .child(div().type_heading().child(title))
                .child(div().type_caption().text_color(role.muted).child(about))
        };
        let fields = |form: &Entity<Form>, ids: &[&str], cx: &App| {
            div()
                .flex()
                .flex_col()
                .gap(t.metrics.gap)
                .children(ids.iter().map(|id| form.read(cx).field(id)))
        };
        let profile = card(cx)
            .flex()
            .flex_col()
            .gap(t.metrics.gap)
            .child(section(
                "Workshop profile",
                "Saved together: the bar below counts the changes.",
            ))
            .child(fields(
                &self.profile,
                &["name", "address", "rate", "opened", "country", "notes"],
                cx,
            ))
            .child(self.profile.clone());
        let pricing = card(cx)
            .flex()
            .flex_col()
            .gap(t.metrics.gap)
            .child(section(
                "Pricing",
                "Saved as you go: each field saves when you leave it.",
            ))
            .child(fields(&self.pricing, &["overhead", "margin", "price"], cx))
            .child(settings_row(
                "Round prices up to whole euros",
                Some("Acts at once on every new quote.".into()),
                Switch::new("round-up", self.round_up).on_change(cx.listener(
                    |this, on: &bool, _, cx| {
                        this.round_up = *on;
                        cx.notify();
                    },
                )),
                cx,
            ));
        let deliveries = card(cx)
            .flex()
            .flex_col()
            .gap(t.metrics.gap)
            .child(section(
                "Deliveries",
                "Dates and times: typed in your locale's order, or picked.",
            ))
            .child(fields(&self.deliveries, &["delivery", "opens"], cx));
        page(cx)
            .child(page_heading("Forms"))
            .child(profile)
            .child(pricing)
            .child(deliveries)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .child(
                        Button::new("leave", "Open the orders page")
                            .variant(ButtonVariant::Outline)
                            .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
                    )
                    .children(self.note.clone().map(|note| status_text(Tone::Muted, note, cx))),
            )
            .child(destructive_section(
                "Delete workshop",
                "Deletes the workshop with its orders, customers and prices. This cannot be undone.",
                Button::new("delete-workshop", "Delete workshop")
                    .variant(ButtonVariant::Destructive)
                    .on_click(cx.listener(|this, _, window, cx| this.delete_workshop(window, cx))),
                cx,
            ))
    }
}
