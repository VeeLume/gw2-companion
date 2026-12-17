//! The states around data on a workshop's orders and materials: loading and its
//! timing, refreshing with the data kept, a row that failed inside a normal list, a
//! failed refresh, a part that failed, a missing permission, the three empty voices,
//! a failed page, offline, and the data's age.
//!
//! The loading part starts waiting when the page opens and gets no answer, so a
//! snapshot (taken after 1.3 s) shows its skeleton; its buttons answer after a while to
//! show the timing. `--state details` opens the failed page's Details.

use std::time::Duration;

use chrono::{DateTime, Local, TimeDelta, Utc};
use veelume_kit::dev::DevFlags;
use veelume_kit::format::{Currency, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, Context, Window, div, px};
use veelume_kit::parts::{
    Button, ButtonVariant, EmptyState, FailedPage, Icon, ListRow, Load, LoadState, OfflineBanner,
    PageWidth, Problem, TypeScale as _, bar, card, page_heading, page_of, scroll_area,
    skeleton_list,
};
use veelume_kit::{space, tokens};

#[derive(Clone, Debug)]
struct Order {
    number: &'static str,
    customer: &'static str,
    item: &'static str,
    /// Euro cents.
    total: i64,
}

const ORDERS: [Order; 3] = [
    Order {
        number: "Order 1042",
        customer: "Holzhof Berger",
        item: "Oak dining table",
        total: 184_000,
    },
    Order {
        number: "Order 1043",
        customer: "Café Lindner",
        item: "Six walnut chairs",
        total: 129_000,
    },
    Order {
        number: "Order 1044",
        customer: "Marie Schulz",
        item: "Cherry bookcase",
        total: 96_500,
    },
];

#[derive(Clone, Debug)]
struct Material {
    name: &'static str,
    supplier: &'static str,
    stock: f64,
    unit: &'static str,
}

const MATERIALS: [Material; 4] = [
    Material {
        name: "Oak planks",
        supplier: "Holzhof Berger",
        stock: 120.,
        unit: "m",
    },
    Material {
        name: "Walnut planks",
        supplier: "Sägewerk Ost",
        stock: 42.,
        unit: "m",
    },
    Material {
        name: "Linseed oil",
        supplier: "Farbenhaus",
        stock: 8.5,
        unit: "l",
    },
    Material {
        name: "Brass hinges",
        supplier: "Beschläge Kern",
        stock: 64.,
        unit: "pcs",
    },
];

fn orders() -> Vec<Order> {
    ORDERS.to_vec()
}

fn materials() -> Vec<Material> {
    MATERIALS.to_vec()
}

/// 14:20 today on this computer's clock: when the kept data is from.
fn twenty_past_two() -> DateTime<Utc> {
    let at = Local::now()
        .date_naive()
        .and_hms_opt(14, 20, 0)
        .and_then(|at| at.and_local_timezone(Local).earliest())
        .map_or_else(Utc::now, |at| at.with_timezone(&Utc));
    // Before 14:20, yesterday's: kept data is never from the future.
    if at > Utc::now() {
        at - TimeDelta::days(1)
    } else {
        at
    }
}

fn server_problem() -> Problem {
    Problem::failed("the server did not answer").details(
        "HTTP 504 Gateway Timeout\nGET https://api.workshop.example/v2/orders\nNo answer within 30 s",
    )
}

pub struct StatesPage {
    timing: LoadState<Vec<Order>>,
    refreshing: LoadState<Vec<Material>>,
    refresh_failed: LoadState<Vec<Order>>,
    failed: LoadState<Vec<Order>>,
    permission: LoadState<Vec<Material>>,
    stale: LoadState<Vec<Material>>,
    fresh: LoadState<Vec<Material>>,
    details_open: bool,
}

impl StatesPage {
    fn new(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let now = Utc::now();
        let mut page = Self {
            timing: LoadState::new(),
            refreshing: LoadState::ready(materials(), now - TimeDelta::minutes(5)),
            refresh_failed: LoadState::from_load(
                Load::RefreshFailed(orders(), server_problem(), twenty_past_two()),
                Some(twenty_past_two()),
            ),
            failed: LoadState::from_load(Load::Failed(server_problem()), None),
            permission: LoadState::from_load(
                Load::Failed(Problem::permission(
                    "Your key needs the inventories permission to show this",
                )),
                None,
            ),
            stale: LoadState::ready(materials(), now - TimeDelta::hours(2)),
            fresh: LoadState::ready(materials(), now - TimeDelta::minutes(10)),
            details_open: DevFlags::from_args(std::env::args().skip(1)).value_of("--state")
                == Some("details"),
        };
        // Both wait for an answer that does not come, until a button gives one.
        page.timing.start(cx);
        page.refreshing.start(cx);
        page
    }

    /// Ask for a part again and answer after `after`.
    fn reload<T: 'static>(
        &mut self,
        part: fn(&mut Self) -> &mut LoadState<T>,
        after: Duration,
        result: Result<T, Problem>,
        cx: &mut Context<'_, Self>,
    ) {
        part(self).start(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |this, cx| part(this).finish(result, cx))
                .ok();
        })
        .detach();
    }

    fn section(title: &'static str, cx: &App) -> impl IntoElement {
        div()
            .pt(space::S8)
            .type_label()
            .text_color(tokens(cx).color.role.muted)
            .child(title)
    }

    fn note(text: &'static str, cx: &App) -> impl IntoElement {
        div()
            .type_caption()
            .text_color(tokens(cx).color.role.muted)
            .child(text)
    }

    fn order_rows(id: &'static str, orders: &[Order], cx: &App) -> AnyElement {
        let f = Format::of(cx);
        div()
            .flex()
            .flex_col()
            .children(orders.iter().enumerate().map(|(i, o)| {
                ListRow::new((id, i), o.number)
                    .leading(veelume_kit::parts::icon(Icon::Document))
                    .detail(format!("{} for {}", o.item, o.customer))
                    .value(f.money(o.total, &Currency::EUR))
            }))
            .into_any_element()
    }

    fn material_row(id: &'static str, i: usize, m: &Material, f: Format) -> ListRow {
        let decimals = if m.stock.fract() == 0. { 0 } else { 1 };
        ListRow::new((id, i), m.name)
            .leading(veelume_kit::parts::icon(Icon::Stock))
            .detail(m.supplier)
            .value(f.amount(m.stock, decimals, m.unit))
    }

    fn material_rows(id: &'static str, materials: &[Material], cx: &App) -> AnyElement {
        let f = Format::of(cx);
        div()
            .flex()
            .flex_col()
            .children(
                materials
                    .iter()
                    .enumerate()
                    .map(|(i, m)| Self::material_row(id, i, m, f)),
            )
            .into_any_element()
    }

    fn timing(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let answer = |id: &'static str, label: &'static str, ms: u64, ok: bool| {
            Button::new(id, label)
                .variant(ButtonVariant::Outline)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let result = if ok {
                        Ok(orders())
                    } else {
                        Err(server_problem())
                    };
                    this.reload(|p| &mut p.timing, Duration::from_millis(ms), result, cx);
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(
                card(cx).p(space::S4).child(
                    self.timing
                        .view("timing")
                        .header("Orders", None)
                        .data(|orders| Self::order_rows("timing-row", orders, cx))
                        .skeleton(|| skeleton_list(3, true, true))
                        .on_retry(cx.listener(|this, _, _, cx| {
                            this.reload(
                                |p| &mut p.timing,
                                Duration::from_secs(1),
                                Ok(orders()),
                                cx,
                            );
                        }))
                        .render(cx),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(space::S8)
                    .child(answer("answer-fast", "Answer in 0.1 s", 100, true))
                    .child(answer("answer-mid", "Answer in 0.5 s", 500, true))
                    .child(answer("answer-slow", "Answer in 2 s", 2000, true))
                    .child(answer("answer-fail", "Fail in 1 s", 1000, false)),
            )
            .child(Self::note(
                "Nothing shows for 300 ms; a skeleton that shows stays at least 400 ms.",
                cx,
            ))
    }

    fn refreshing(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let count = self.refreshing.data().map(|m| m.len().to_string().into());
        card(cx).p(space::S4).child(
            self.refreshing
                .view("refreshing")
                .header("Materials", count)
                .data(|m| Self::material_rows("refreshing-row", m, cx))
                .skeleton(|| skeleton_list(4, true, true))
                .render(cx),
        )
    }

    fn row_failures(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let rows = materials();
        card(cx)
            .p(space::S4)
            .flex()
            .flex_col()
            .child(
                veelume_kit::parts::section_header("Materials", Some("4".into()), cx)
                    .h(tokens(cx).metrics.control)
                    .px(space::S12),
            )
            .child(Self::material_row("row-failures", 0, &rows[0], f))
            .child(
                ListRow::new(("row-failures", 1usize), rows[1].name)
                    .leading(veelume_kit::parts::icon(Icon::Stock))
                    .failed(&Problem::failed("the server did not answer"), |_, _, _| {}),
            )
            .child(
                Self::material_row("row-failures", 2, &rows[2], f)
                    .refresh_failed(&server_problem(), twenty_past_two()),
            )
            .child(Self::material_row("row-failures", 3, &rows[3], f))
    }

    fn refresh_failed(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let count = self
            .refresh_failed
            .data()
            .map(|o| o.len().to_string().into());
        card(cx).p(space::S4).child(
            self.refresh_failed
                .view("refresh-failed")
                .header("Orders", count)
                .data(|orders| Self::order_rows("refresh-failed-row", orders, cx))
                .skeleton(|| skeleton_list(3, true, true))
                .on_retry(cx.listener(|this, _, _, cx| {
                    this.reload(
                        |p| &mut p.refresh_failed,
                        Duration::from_secs(1),
                        Ok(orders()),
                        cx,
                    );
                }))
                .render(cx),
        )
    }

    fn failed_part(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        card(cx).p(space::S4).child(
            self.failed
                .view("failed")
                .header("Orders", None)
                .data(|orders| Self::order_rows("failed-row", orders, cx))
                .skeleton(|| skeleton_list(3, true, true))
                .on_retry(cx.listener(|this, _, _, cx| {
                    this.reload(|p| &mut p.failed, Duration::from_secs(1), Ok(orders()), cx);
                }))
                .render(cx),
        )
    }

    fn permission(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        card(cx).p(space::S4).child(
            self.permission
                .view("permission")
                .header("Store room", None)
                .data(|m| Self::material_rows("permission-row", m, cx))
                .skeleton(|| skeleton_list(3, true, true))
                .on_settings(|_, _, _| {})
                .render(cx),
        )
    }

    fn empties(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(space::S12)
            .child(
                card(cx).p(space::S4).child(
                    EmptyState::nothing_yet("empty-yet", "No orders yet")
                        .icon(Icon::Document)
                        .body("Orders you take appear here, the newest first.")
                        .action("New order", |_, _, _| {}),
                ),
            )
            .child(
                card(cx).p(space::S4).child(
                    EmptyState::no_matches("empty-filtered", "No orders match these filters")
                        .body("Nothing is due this week for Holzhof Berger.")
                        .on_clear(|_, _, _| {}),
                ),
            )
            .child(
                card(cx).p(space::S4).child(
                    EmptyState::all_done("empty-done", "All caught up")
                        .body("Every order is delivered."),
                ),
            )
    }

    fn failed_page(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        framed(cx).child(
            FailedPage::new("failed-page", "Orders", server_problem())
                .details_open(self.details_open)
                .on_retry(|_, _, _| {}),
        )
    }

    fn offline(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let rows = materials();
        framed(cx)
            .child(bar(cx).child(div().type_heading().child("Materials")))
            .child(OfflineBanner::new())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .p(space::S4)
                    .child(
                        Self::material_row("offline", 0, &rows[0], f)
                            .refresh_failed(&Problem::Offline, twenty_past_two()),
                    )
                    .child(
                        Self::material_row("offline", 1, &rows[1], f)
                            .refresh_failed(&Problem::Offline, twenty_past_two()),
                    )
                    .child(Self::material_row("offline", 3, &rows[3], f)),
            )
    }

    fn freshness(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let hour = Duration::from_secs(3600);
        div()
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(
                card(cx).p(space::S4).child(
                    self.stale
                        .view("stale")
                        .header("Prices", None)
                        .stale_after(hour)
                        .data(|m| Self::material_rows("stale-row", &m[..2], cx))
                        .render(cx),
                ),
            )
            .child(
                card(cx).p(space::S4).child(
                    self.fresh
                        .view("fresh")
                        .header("Stock", None)
                        .stale_after(hour)
                        .data(|m| Self::material_rows("fresh-row", &m[..2], cx))
                        .render(cx),
                ),
            )
            .child(Self::note(
                "The limit is an hour: prices from 2 hours ago say so, stock from 10 minutes ago says nothing.",
                cx,
            ))
    }
}

/// A small window's worth of a page, bordered.
fn framed(cx: &App) -> veelume_kit::gpui::Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_col()
        .rounded(veelume_kit::radius::PANEL)
        .border_1()
        .border_color(c.role.divider)
        .bg(c.background)
        .overflow_hidden()
}

impl Render for StatesPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let first: Vec<AnyElement> = vec![
            Self::section("Loading and its timing", cx).into_any_element(),
            self.timing(cx).into_any_element(),
            Self::section("Refreshing, the data kept", cx).into_any_element(),
            self.refreshing(cx).into_any_element(),
            Self::section("Rows that failed inside a list", cx).into_any_element(),
            self.row_failures(cx).into_any_element(),
            Self::section("A failed refresh", cx).into_any_element(),
            self.refresh_failed(cx).into_any_element(),
            Self::section("A part that failed", cx).into_any_element(),
            self.failed_part(cx).into_any_element(),
            Self::section("Needs a permission", cx).into_any_element(),
            self.permission(cx).into_any_element(),
        ];
        let second: Vec<AnyElement> = vec![
            Self::section("Empty, in three voices", cx).into_any_element(),
            self.empties(cx).into_any_element(),
            Self::section("A failed page", cx).into_any_element(),
            self.failed_page(cx).into_any_element(),
            Self::section("Offline", cx).into_any_element(),
            self.offline(cx).into_any_element(),
            Self::section("Freshness", cx).into_any_element(),
            self.freshness(cx).into_any_element(),
        ];
        let gap = tokens(cx).metrics.gap;
        // Two columns where there is room, one below the other where there is not.
        let column = |sections: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(480.))
                .gap(gap)
                .children(sections)
        };
        page_of(PageWidth::Fill, cx)
            .child(page_heading("States"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(space::S24)
                    .gap_y(gap)
                    .child(column(first))
                    .child(column(second)),
            )
            .child(div().h(px(24.)))
    }
}

/// The page, kept across frames.
pub fn page_view(window: &mut Window, cx: &mut App) -> AnyElement {
    let page = window.use_keyed_state("gallery-states-page", cx, StatesPage::new);
    scroll_area("states-scroll").child(page).into_any_element()
}
