//! The dashboard page: a workshop's overview. Open orders as a figure with its change
//! and sparkline, revenue by month in bars, the stock's value in a line, the next step,
//! and a shelf of late orders; two more widgets wait in "Add widget".
//!
//! `--open add-menu|widget-menu` opens a menu once the page has drawn, so a snapshot
//! shows it. `--state loading|failed|empty` draws every widget in that state.

use std::time::Duration;

use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use veelume_kit::dev::DevFlags;
use veelume_kit::format::{Better, Currency, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    App, Context, Entity, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput, SharedString,
    Subscription, Window, div, px,
};
use veelume_kit::parts::{
    Arrangement, ChartPoint, Dashboard, DashboardEvent, EmptyState, FigureTile, Icon, ListRow,
    Load, LoadState, NextStep, Placed, Problem, RowShelf, TimeChart, Tone, TypeScale as _,
    WidgetContent, WidgetSize, WidgetSpec, scroll_area,
};
use veelume_kit::{space, tokens};

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<DashboardPage> {
    window.use_keyed_state("dashboard-page", cx, DashboardPage::new)
}

/// Which state every widget is drawn in (`--state`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ready,
    Loading,
    Failed,
    Empty,
    Refreshing,
    RefreshFailed,
}

impl Mode {
    /// A load state in this mode, around `data`.
    fn state<T>(self, data: T) -> LoadState<T> {
        match self {
            Mode::Loading => LoadState::new(),
            Mode::Failed => LoadState::from_load(
                Load::Failed(Problem::failed("the server did not answer")),
                None,
            ),
            Mode::Ready | Mode::Empty => LoadState::from_load(Load::Ready(data), None),
            Mode::Refreshing => LoadState::from_load(Load::Refreshing(data), None),
            Mode::RefreshFailed => LoadState::from_load(
                Load::RefreshFailed(
                    data,
                    Problem::failed("the server did not answer"),
                    today() - chrono::Duration::hours(2),
                ),
                None,
            ),
        }
    }
}

pub struct DashboardPage {
    dashboard: Entity<Dashboard>,
    changes: usize,
    _changed: Subscription,
}

/// Wednesday 16 December 2026: the sample's today.
fn today() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).unwrap()
}

/// Euro cents of revenue per month of 2026.
const REVENUE: [i64; 12] = [
    1_284_000, 1_102_500, 1_456_000, 1_390_000, 1_622_000, 1_548_500, 1_210_000, 980_000,
    1_705_000, 1_866_000, 1_934_500, 1_412_000,
];

/// Euro cents of stock value, weekly, oldest first.
const STOCK: [i64; 13] = [
    4_052_000, 4_120_000, 4_265_000, 4_198_000, 4_410_000, 4_380_000, 4_525_000, 4_470_000,
    4_602_000, 4_388_000, 4_290_000, 4_455_000, 4_610_000,
];

struct Late {
    number: &'static str,
    customer: &'static str,
    total: i64,
    due_days_ago: i64,
}

const LATE: [Late; 5] = [
    Late {
        number: "Order 1031",
        customer: "Holzhof Berger",
        total: 184_000,
        due_days_ago: 9,
    },
    Late {
        number: "Order 1035",
        customer: "Café Lindner",
        total: 129_000,
        due_days_ago: 6,
    },
    Late {
        number: "Order 1036",
        customer: "Marie Schulz",
        total: 96_500,
        due_days_ago: 4,
    },
    Late {
        number: "Order 1039",
        customer: "Praxis Dr. Wendt",
        total: 212_000,
        due_days_ago: 2,
    },
    Late {
        number: "Order 1040",
        customer: "Jonas Albrecht",
        total: 48_000,
        due_days_ago: 1,
    },
];

fn catalog(mode: Mode) -> Vec<WidgetSpec> {
    vec![
        WidgetSpec::new("orders", "Orders", WidgetSize::Small, move |_, _, cx| {
            let f = Format::of(cx).at(today());
            WidgetContent::load(&mode.state(()), "orders")
                .skeleton(FigureTile::skeleton)
                .on_retry(|_, _, _| {})
                .data(
                    |_| {
                        FigureTile::new(f.count(23), "Open orders")
                            .change(f.change(0.15, 0, Better::Up), Some("from last week".into()))
                            .sparkline(vec![14., 16., 15., 19., 18., 20., 23.])
                            .into()
                    },
                    cx,
                )
        })
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new("revenue", "Revenue", WidgetSize::Wide, move |_, _, cx| {
            let f = Format::of(cx).at(today());
            let months = if mode == Mode::Empty { 0 } else { 12 };
            let points: Vec<ChartPoint> = REVENUE
                .iter()
                .take(months)
                .enumerate()
                .map(|(i, &cents)| {
                    let at = Utc
                        .with_ymd_and_hms(2026, i as u32 + 1, 1, 12, 0, 0)
                        .unwrap();
                    ChartPoint::new(
                        f.month(&at).text,
                        cents as f64 / 100.,
                        f.money(cents, &Currency::EUR),
                    )
                    .period(f.month_year(&at).text)
                })
                .collect();
            WidgetContent::load(&mode.state(points), "revenue")
                .skeleton(TimeChart::skeleton)
                .on_retry(|_, _, _| {})
                .data(
                    |points| {
                        TimeChart::bars("revenue-chart", "Revenue", points.clone())
                            .axis(move |v| f.compact(v.round() as i64).text.into())
                            .empty(
                                EmptyState::nothing_yet("revenue-empty", "No revenue yet")
                                    .body("Invoiced orders show here by month."),
                            )
                            .into()
                    },
                    cx,
                )
        })
        .sizes([WidgetSize::Large]),
        WidgetSpec::new("late", "Late orders", WidgetSize::Tall, move |_, _, cx| {
            let f = Format::of(cx).at(today());
            let late: &[Late] = if mode == Mode::Empty { &[] } else { &LATE };
            WidgetContent::load(&mode.state(late), "late")
                .skeleton(|| RowShelf::skeleton(5))
                .on_retry(|_, _, _| {})
                .data(
                    |late| {
                        let shelf = RowShelf::new("late-orders");
                        let shelf = if late.is_empty() {
                            shelf
                        } else {
                            shelf.count(f.count(late.len()).text)
                        };
                        shelf
                            .rows(late.iter().map(|o| {
                                let mut due = f.date(&(today() - TimeDelta::days(o.due_days_ago)));
                                due.tone = Tone::Bad;
                                ListRow::new(o.number, o.number)
                                    .detail(o.customer)
                                    .value(f.money(o.total, &Currency::EUR))
                                    .sub_value(due)
                                    .on_click(|_, _, _| {})
                            }))
                            .on_show_all(|_, _, _| {})
                            .empty(
                                EmptyState::all_done("late-empty", "No late orders")
                                    .body("Every order is on time."),
                            )
                            .into()
                    },
                    cx,
                )
        })
        .sizes([WidgetSize::Large]),
        WidgetSpec::new("due", "Deliveries", WidgetSize::Small, move |_, _, cx| {
            WidgetContent::load(&mode.state(()), "due")
                .skeleton(NextStep::skeleton)
                .on_retry(|_, _, _| {})
                .data(
                    |_| {
                        NextStep::new(
                            "due-step",
                            "3 orders are due this week.",
                            "Show them",
                            |_, _, _| {},
                        )
                        .into()
                    },
                    cx,
                )
        })
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new("stock", "Stock value", WidgetSize::Wide, move |_, _, cx| {
            let f = Format::of(cx).at(today());
            let weeks = if mode == Mode::Empty { 0 } else { STOCK.len() };
            let points: Vec<ChartPoint> = STOCK
                .iter()
                .take(weeks)
                .enumerate()
                .map(|(i, &cents)| {
                    let at = today() - TimeDelta::weeks((STOCK.len() - 1 - i) as i64);
                    ChartPoint::new(
                        f.date(&at).text,
                        cents as f64 / 100.,
                        f.money(cents, &Currency::EUR),
                    )
                    .period(f.weekday_date(&at).text)
                })
                .collect();
            WidgetContent::load(&mode.state(points), "stock")
                .skeleton(TimeChart::skeleton)
                .on_retry(|_, _, _| {})
                .data(
                    |points| {
                        TimeChart::line("stock-chart", "Stock value", points.clone())
                            .axis(move |v| f.compact(v.round() as i64).text.into())
                            .empty(
                                EmptyState::nothing_yet("stock-empty", "No stock counted yet")
                                    .body("Count your stock once to start the line."),
                            )
                            .into()
                    },
                    cx,
                )
        })
        .sizes([WidgetSize::Small, WidgetSize::Large]),
        // Not on the default dashboard: in "Add widget".
        WidgetSpec::new(
            "customers",
            "Customers",
            WidgetSize::Small,
            move |_, _, cx| {
                let f = Format::of(cx).at(today());
                WidgetContent::load(&mode.state(()), "customers")
                    .skeleton(|| FigureTile::skeleton().without_sparkline())
                    .data(
                        |_| {
                            FigureTile::new(f.count(148), "Active customers")
                                .change(
                                    f.change(0.03, 0, Better::Up),
                                    Some("from last month".into()),
                                )
                                .into()
                        },
                        cx,
                    )
            },
        ),
        WidgetSpec::new(
            "low-stock",
            "Low stock",
            WidgetSize::Tall,
            move |_, _, _| {
                RowShelf::new("low-stock-rows")
                    .empty(
                        EmptyState::all_done("low-stock-empty", "Nothing is running low")
                            .icon(Icon::Stock),
                    )
                    .into()
            },
        ),
    ]
}

fn default_arrangement() -> Arrangement {
    Arrangement::new([
        Placed::new("orders", WidgetSize::Small),
        Placed::new("revenue", WidgetSize::Wide),
        Placed::new("late", WidgetSize::Tall),
        Placed::new("due", WidgetSize::Small),
        Placed::new("stock", WidgetSize::Wide),
    ])
}

impl DashboardPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let flags = DevFlags::from_args(std::env::args().skip(1));
        let mode = match flags.value_of("--state") {
            Some("loading") => Mode::Loading,
            Some("failed") => Mode::Failed,
            Some("empty") => Mode::Empty,
            Some("refreshing") => Mode::Refreshing,
            Some("refresh-failed") => Mode::RefreshFailed,
            _ => Mode::Ready,
        };
        let dashboard = cx.new(|cx| {
            Dashboard::new("workshop", catalog(mode), default_arrangement(), cx).title("Workshop")
        });
        let changed = cx.subscribe(&dashboard, |this, _, event: &DashboardEvent, cx| {
            // An app stores the arrangement here; the gallery counts the changes.
            let DashboardEvent::Changed(_) = event;
            this.changes += 1;
            cx.notify();
        });
        if let Some(open) = flags.value_of("--open").map(str::to_owned) {
            let dashboard = dashboard.clone();
            cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                cx.update(|window, cx| {
                    dashboard.update(cx, |d, cx| match open.as_str() {
                        "add-menu" => d.focus_add_menu(window, cx),
                        "widget-menu" => d.focus_widget_menu("revenue", window, cx),
                        other => eprintln!("--open {other}: no such menu"),
                    });
                    // The key goes in after this update, to what now has focus.
                    window.defer(cx, |window, cx| press(window, cx, "enter"));
                })
                .ok();
            })
            .detach();
        }
        Self {
            dashboard,
            changes: 0,
            _changed: changed,
        }
    }
}

/// A key pressed and released, as a user would.
fn press(window: &mut Window, cx: &mut App, key: &'static str) {
    let Ok(keystroke) = Keystroke::parse(key) else {
        return;
    };
    window.dispatch_event(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
}

impl Render for DashboardPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let note: SharedString = if self.changes == 0 {
            "Drag a widget onto another to move it, or focus one and press Alt with an arrow. \
             Its menu resizes and removes it."
                .into()
        } else {
            let times = Format::of(cx).count(self.changes).text;
            format!("Arrangement changes so far: {times}. An app stores each one.").into()
        };
        scroll_area("dashboard-scroll").child(
            div()
                .flex()
                .flex_col()
                .gap(t.metrics.gap)
                .w_full()
                .max_w(px(1280.))
                .mx_auto()
                .p(t.metrics.padding)
                .child(self.dashboard.clone())
                .child(
                    div()
                        .pt(space::S8)
                        .type_caption()
                        .text_color(t.color.role.muted)
                        .child(note),
                ),
        )
    }
}
