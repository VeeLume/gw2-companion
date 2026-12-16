//! Simulate (debug builds only): the backend's switches, to see every page wait, fail,
//! go offline or lack a permission.

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{Context, SharedString, Subscription, Window, div};
use veelume_kit::parts::{
    Segmented, SegmentedOption, Switch, TypeScale as _, settings_page, settings_row,
    settings_section,
};
use veelume_kit::{space, tokens};

use crate::backend::{Area, Latency, Revision, set_simulate, simulate};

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
    label: &'static str,
    on: bool,
    change: impl Fn(bool, &mut veelume_kit::gpui::App) + 'static,
    cx: &veelume_kit::gpui::App,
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

impl Render for SimulatePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let s = simulate(cx);
        let latency = Segmented::new(
            "simulate-latency",
            vec![
                SegmentedOption::new(Latency::None, "None"),
                SegmentedOption::new(Latency::Normal, "Normal"),
                SegmentedOption::new(Latency::Slow, "Slow"),
            ],
            s.latency,
        )
        .on_change(|latency: &Latency, _, cx| set_simulate(cx, |s| s.latency = *latency));
        let connection = settings_section(None, None, true, cx)
            .child(settings_row(
                "Latency",
                Some("Normal answers in 300 to 800 ms, slow in 3 s.".into()),
                latency,
                cx,
            ))
            .child(settings_row(
                "Offline",
                Some("No request reaches the server.".into()),
                Switch::new("simulate-offline", s.offline)
                    .on_change(|on: &bool, _, cx| set_simulate(cx, |s| s.offline = *on)),
                cx,
            ))
            .child(settings_row(
                "Fail the next request",
                Some("Whatever it asks for; then this turns itself off.".into()),
                Switch::new("simulate-fail-next", s.fail_next)
                    .on_change(|on: &bool, _, cx| set_simulate(cx, |s| s.fail_next = *on)),
                cx,
            ));
        let areas = Area::ALL.into_iter().map(|area| {
            let failing = s.failing.contains(&area);
            let denied = s.denied.contains(&area);
            settings_row(
                area.label(),
                None,
                div()
                    .flex()
                    .gap(space::S16)
                    .child(labelled(
                        format!("simulate-fail-{}", area.id()).into(),
                        "Fails",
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
                        "No permission",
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
            Some("By area".into()),
            Some("Every request for the area fails, or the account may not open it.".into()),
            false,
            cx,
        )
        .children(areas);
        settings_page(
            "Simulate",
            None,
            div().flex().flex_col().child(connection).child(by_area),
            cx,
        )
    }
}
