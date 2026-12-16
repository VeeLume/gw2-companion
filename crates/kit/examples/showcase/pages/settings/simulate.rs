//! Simulate (debug builds only): the backend's switches, to see every page wait, fail,
//! go offline or lack a permission; and events the app reports behind the bell (an
//! accounting sync, a supplier's price change, a stock count arriving).

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, SharedString, Subscription, Window, div};
use veelume_kit::l10n::Texts;
use veelume_kit::parts::{
    Button, ButtonVariant, Segmented, SegmentedOption, Switch, TypeScale as _, settings_page,
    settings_row, settings_section,
};
use veelume_kit::{space, tokens};

use crate::backend::{Area, Latency, Revision, set_simulate, simulate};
use crate::jobs;

pub struct SimulatePage {
    _revision: Subscription,
}

impl SimulatePage {
    pub fn new(cx: &mut Context<'_, Self>) -> Self {
        Self {
            _revision: cx.observe_global::<Revision>(|_, cx| cx.notify()),
        }
    }
}

/// A switch with its label beside it.
fn labelled(
    id: SharedString,
    label: String,
    on: bool,
    change: impl Fn(bool, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(space::S6)
        .child(Switch::new(id, on).on_change(move |on: &bool, _, cx| change(*on, cx)))
        .child(
            div()
                .type_caption()
                .text_color(tokens(cx).color.role.muted)
                .child(label),
        )
}

/// A button that makes something happen, for an event row.
fn run(id: &'static str, label: String, f: fn(&mut App)) -> Button {
    Button::new(id, label)
        .variant(ButtonVariant::Outline)
        .on_click(move |_, _, cx| f(cx))
}

impl Render for SimulatePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = Texts::of(cx);
        let s = simulate(cx);
        let latency = Segmented::new(
            "simulate-latency",
            vec![
                SegmentedOption::new(Latency::None, tr!(t, "simulate-latency-none")),
                SegmentedOption::new(Latency::Normal, tr!(t, "simulate-latency-normal")),
                SegmentedOption::new(Latency::Slow, tr!(t, "simulate-latency-slow")),
            ],
            s.latency,
        )
        .on_change(|latency: &Latency, _, cx| set_simulate(cx, |s| s.latency = *latency));
        let connection = settings_section(None, None, true, cx)
            .child(settings_row(
                tr!(t, "simulate-latency"),
                Some(tr!(t, "simulate-latency-hint").into()),
                latency,
                cx,
            ))
            .child(settings_row(
                tr!(t, "simulate-offline"),
                Some(tr!(t, "simulate-offline-hint").into()),
                Switch::new("simulate-offline", s.offline)
                    .on_change(|on: &bool, _, cx| set_simulate(cx, |s| s.offline = *on)),
                cx,
            ))
            .child(settings_row(
                tr!(t, "simulate-fail-next"),
                Some(tr!(t, "simulate-fail-next-hint").into()),
                Switch::new("simulate-fail-next", s.fail_next)
                    .on_change(|on: &bool, _, cx| set_simulate(cx, |s| s.fail_next = *on)),
                cx,
            ));
        let events = settings_section(
            Some(tr!(t, "simulate-events").into()),
            Some(tr!(t, "simulate-events-hint").into()),
            false,
            cx,
        )
        .child(settings_row(
            tr!(t, "simulate-sync"),
            Some(tr!(t, "simulate-sync-hint").into()),
            run("simulate-sync", tr!(t, "simulate-run"), jobs::run_sync),
            cx,
        ))
        .child(settings_row(
            tr!(t, "simulate-price"),
            Some(tr!(t, "simulate-price-hint").into()),
            run(
                "simulate-price",
                tr!(t, "simulate-run"),
                jobs::supplier_price_change,
            ),
            cx,
        ))
        .child(settings_row(
            tr!(t, "simulate-stock"),
            Some(tr!(t, "simulate-stock-hint").into()),
            run(
                "simulate-stock",
                tr!(t, "simulate-run"),
                jobs::stock_count_imported,
            ),
            cx,
        ));
        let areas = Area::ALL.into_iter().map(|area| {
            let failing = s.failing.contains(&area);
            let denied = s.denied.contains(&area);
            settings_row(
                area.label(t),
                None,
                div()
                    .flex()
                    .gap(space::S16)
                    .child(labelled(
                        format!("simulate-fail-{}", area.id()).into(),
                        tr!(t, "simulate-fails"),
                        failing,
                        move |on, cx| {
                            set_simulate(cx, |s| {
                                if on {
                                    s.failing.insert(area);
                                } else {
                                    s.failing.remove(&area);
                                }
                            })
                        },
                        cx,
                    ))
                    .child(labelled(
                        format!("simulate-deny-{}", area.id()).into(),
                        tr!(t, "simulate-denied"),
                        denied,
                        move |on, cx| {
                            set_simulate(cx, |s| {
                                if on {
                                    s.denied.insert(area);
                                } else {
                                    s.denied.remove(&area);
                                }
                            })
                        },
                        cx,
                    )),
                cx,
            )
        });
        let by_area = settings_section(
            Some(tr!(t, "simulate-by-area").into()),
            Some(tr!(t, "simulate-by-area-hint").into()),
            false,
            cx,
        )
        .children(areas);
        settings_page(
            tr!(t, "settings-simulate"),
            None,
            div()
                .flex()
                .flex_col()
                .child(connection)
                .child(events)
                .child(by_area),
            cx,
        )
    }
}
