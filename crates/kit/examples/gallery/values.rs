//! The values page: calculated values (shown as text, set by hand on purpose, reset
//! to the calculation) and a list of values edited in place, saved as you go.
//!
//! `--values-state editing` edits the Lead time row once the page has drawn;
//! `--values-state loaded` builds the list empty and gives it the store's values
//! afterwards, as a page whose form is made before its data loads.

use std::time::Duration;

use veelume_kit::dev::DevFlags;
use veelume_kit::format::Currency;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, Task, Window, div, px};
use veelume_kit::parts::{
    Entry, Field, Form, SaveError, TypeScale as _, Value, page, scroll_area, value_list,
};
use veelume_kit::{space, t, tokens};

use crate::Words;

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<ValuesPage> {
    window.use_keyed_state("values-page", cx, ValuesPage::new)
}

pub struct ValuesPage {
    calculated: Entity<Form>,
    list: Entity<Form>,
}

/// A pretend store that takes a moment to save a value.
fn save(entry: Entry, cx: &mut App) -> Task<Result<(), SaveError>> {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        eprintln!("saved {}", entry.id);
        Ok(())
    })
}

fn money(cents: i64) -> Value {
    Value::Money(Some(cents))
}

impl ValuesPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let state = DevFlags::from_args(std::env::args().skip(1))
            .value_of("--values-state")
            .map(str::to_owned);
        let later = state.as_deref() == Some("loaded");
        let calculated = cx.new(|cx| {
            Form::save_as_you_go(
                vec![
                    Field::money("price", t!(cx, Words, "values-price"), Currency::EUR)
                        .calculated(money(18_400))
                        .hint(t!(cx, Words, "values-price-hint"))
                        .width(px(200.)),
                    Field::money("rush", t!(cx, Words, "values-rush"), Currency::EUR)
                        .calculated(money(4_600))
                        .value(money(5_000))
                        .width(px(200.)),
                    Field::number("hours", t!(cx, Words, "values-hours"))
                        .decimals(1)
                        .unit("h")
                        .value(6.5)
                        .width(px(200.)),
                ],
                save,
                window,
                cx,
            )
        });
        let rows = |cx: &App| {
            let field = |field: Field| field.row();
            let fields = vec![
                field(Field::money(
                    "rate",
                    t!(cx, Words, "values-rate"),
                    Currency::EUR,
                )),
                field(Field::number("markup", t!(cx, Words, "values-markup")).unit("%")),
                field(Field::money(
                    "minimum",
                    t!(cx, Words, "values-minimum"),
                    Currency::EUR,
                )),
                field(
                    Field::number("lead", t!(cx, Words, "values-lead"))
                        .unit(t!(cx, Words, "values-days"))
                        .range(Some(1.), Some(90.)),
                ),
                field(Field::money(
                    "delivery",
                    t!(cx, Words, "values-delivery"),
                    Currency::EUR,
                )),
                field(Field::text("note", t!(cx, Words, "values-note")).optional()),
            ];
            fields
        };
        let saved = vec![
            Entry::new("rate", money(4_800)),
            Entry::calculated("markup", 35.),
            Entry::new("minimum", money(15_000)),
            Entry::new("lead", 10.),
            Entry::new("delivery", money(2_500)),
            Entry::new("note", "Thank you for your order"),
        ];
        let fields = rows(cx);
        let list = cx.new(|cx| {
            let fields = if later {
                fields
            } else {
                // Built with the values: as `set_saved` would give them.
                fields
                    .into_iter()
                    .map(|f| match f.id().as_ref() {
                        "rate" => f.value(money(4_800)),
                        "markup" => f.calculated(35.),
                        "minimum" => f.calculated(money(12_000)).value(money(15_000)),
                        "lead" => f.value(10.),
                        "delivery" => f.value(money(2_500)),
                        "note" => f.value("Thank you for your order"),
                        _ => f,
                    })
                    .collect()
            };
            Form::save_as_you_go(fields, save, window, cx)
        });
        if later {
            let list = list.clone();
            cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                list.update_in(cx, |form, window, cx| form.set_saved(saved, window, cx))
                    .ok();
            })
            .detach();
        }
        if state.as_deref() == Some("editing") {
            let list = list.clone();
            cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                cx.update(|window, cx| {
                    let lead = list.read(cx).field("lead");
                    lead.update(cx, |f, cx| f.begin_edit(window, cx));
                })
                .ok();
            })
            .detach();
        }
        Self { calculated, list }
    }

    fn section(title: String, cx: &App) -> impl IntoElement {
        div()
            .pt(space::S8)
            .type_label()
            .text_color(tokens(cx).color.role.muted)
            .child(title)
    }
}

impl Render for ValuesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let calculated = self.calculated.read(cx);
        let stacked = div()
            .flex()
            .flex_col()
            .gap(tokens(cx).metrics.gap)
            .children(calculated.fields().iter().cloned());
        let list = self.list.read(cx);
        let rows = value_list(
            ["rate", "markup", "minimum", "lead", "delivery", "note"].map(|id| list.field(id)),
        );
        scroll_area("values-scroll").child(
            page(cx)
                .child(div().type_title(cx).child(t!(cx, Words, "values-title")))
                .child(Self::section(t!(cx, Words, "values-calculated"), cx))
                .child(stacked)
                .child(Self::section(t!(cx, Words, "values-list"), cx))
                .child(rows),
        )
    }
}
