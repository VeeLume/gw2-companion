//! Overview: the workshop at a glance, as a dashboard the user arranges. Its widgets
//! load from three requests (the overview's figures, the late orders, the materials
//! running low), so one failing leaves the others standing.

use veelume_kit::format::{Better, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    App, Context, Entity, Global, Subscription, Task, WeakEntity, Window, div, px,
};
use veelume_kit::parts::{
    Arrangement, ChartPoint, Dashboard, DashboardEvent, EmptyState, FigureTile, Icon, ListRow,
    LoadState, NextStep, Placed, RowShelf, TimeChart, Tone, WidgetContent, WidgetSize, WidgetSpec,
    scroll_area,
};
use veelume_kit::tokens;

use super::{load, local, money, open_settings};
use crate::app::{navigate, open_material};
use crate::backend::{OrderFilter, OrderRow, Overview, Revision, backend};
use crate::model::{Material, Subject};
use crate::pages::orders::{self, DueBand};
use crate::route::{MaterialsView, Route};

/// The arrangement the user made, kept for the session: an app would store it.
struct KeptArrangement(Arrangement);

impl Global for KeptArrangement {}

pub struct OverviewPage {
    figures: LoadState<Overview>,
    late: LoadState<Vec<OrderRow>>,
    low: LoadState<Vec<Material>>,
    dashboard: Entity<Dashboard>,
    _loads: [Task<()>; 3],
    _subscriptions: Vec<Subscription>,
}

impl OverviewPage {
    pub fn new(cx: &mut Context<'_, Self>) -> Self {
        let page = cx.entity().downgrade();
        let kept = cx.try_global::<KeptArrangement>().map(|k| k.0.clone());
        let dashboard = cx.new(|cx| {
            let dashboard = Dashboard::new("overview", catalog(page), default_arrangement(), cx)
                .title("Overview");
            match kept {
                Some(kept) => dashboard.with_arrangement(kept),
                None => dashboard,
            }
        });
        let subscriptions = vec![
            cx.subscribe(&dashboard, |_, _, event: &DashboardEvent, cx| {
                let DashboardEvent::Changed(arrangement) = event;
                cx.set_global(KeptArrangement(arrangement.clone()));
            }),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        ];
        let mut page = Self {
            figures: LoadState::new(),
            late: LoadState::new(),
            low: LoadState::new(),
            dashboard,
            _loads: [Task::ready(()), Task::ready(()), Task::ready(())],
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self._loads = [
            load(
                self,
                |p| &mut p.figures,
                backend(cx).overview(),
                |_, _| {},
                cx,
            ),
            load(
                self,
                |p| &mut p.late,
                backend(cx).late_orders(),
                |_, _| {},
                cx,
            ),
            load(
                self,
                |p| &mut p.low,
                backend(cx).below_reorder(),
                |_, _| {},
                cx,
            ),
        ];
    }
}

/// Load the overview again (a widget's Try again).
fn retry(
    page: &WeakEntity<OverviewPage>,
) -> impl Fn(&veelume_kit::gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let page = page.clone();
    move |_, _, cx| {
        page.update(cx, |page, cx| page.load(cx)).ok();
    }
}

fn default_arrangement() -> Arrangement {
    Arrangement::new([
        Placed::new("orders", WidgetSize::Small),
        Placed::new("next", WidgetSize::Small),
        Placed::new("revenue", WidgetSize::Wide),
        Placed::new("late", WidgetSize::Tall),
        Placed::new("low", WidgetSize::Tall),
        Placed::new("stock", WidgetSize::Large),
    ])
}

/// The widgets the overview offers; "Recent activity" waits in Add widget.
fn catalog(page: WeakEntity<OverviewPage>) -> Vec<WidgetSpec> {
    // Each widget reads the page's load states as it draws.
    let widget = |draw: fn(&OverviewPage, &WeakEntity<OverviewPage>, &App) -> WidgetContent| {
        let page = page.clone();
        move |_: WidgetSize, _: &mut Window, cx: &mut App| {
            let cx: &App = cx;
            match page.upgrade() {
                Some(entity) => draw(entity.read(cx), &page, cx),
                None => WidgetContent::new(div()),
            }
        }
    };
    vec![
        WidgetSpec::new("orders", "Orders", WidgetSize::Small, widget(open_orders))
            .sizes([WidgetSize::Wide]),
        WidgetSpec::new("next", "Deliveries", WidgetSize::Small, widget(next_step))
            .sizes([WidgetSize::Wide]),
        WidgetSpec::new("revenue", "Revenue", WidgetSize::Wide, widget(revenue))
            .sizes([WidgetSize::Large]),
        WidgetSpec::new("late", "Late orders", WidgetSize::Tall, widget(late_orders))
            .sizes([WidgetSize::Large]),
        WidgetSpec::new(
            "low",
            "Below reorder level",
            WidgetSize::Tall,
            widget(low_stock),
        )
        .sizes([WidgetSize::Large]),
        WidgetSpec::new(
            "stock",
            "Stock value",
            WidgetSize::Large,
            widget(stock_value),
        )
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new(
            "activity",
            "Recent activity",
            WidgetSize::Tall,
            widget(activity),
        )
        .sizes([WidgetSize::Large]),
    ]
}

fn open_orders(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.figures, "orders")
        .skeleton(FigureTile::skeleton)
        .on_retry(retry(weak))
        .on_settings(open_settings)
        .data(
            |o| {
                let week_ago = o
                    .open_by_week
                    .iter()
                    .rev()
                    .nth(1)
                    .copied()
                    .unwrap_or(o.open);
                let change = if week_ago == 0 {
                    0.
                } else {
                    (o.open as f64 - week_ago as f64) / week_ago as f64
                };
                FigureTile::new(f.count(o.open), "Open orders")
                    .change(
                        f.change(change, 0, Better::Up),
                        Some("from last week".into()),
                    )
                    .sparkline(o.open_by_week.iter().map(|&n| n as f64).collect())
                    .into()
            },
            cx,
        )
}

fn next_step(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.figures, "next")
        .skeleton(NextStep::skeleton)
        .on_retry(retry(weak))
        .on_settings(open_settings)
        .data(
            |o| {
                if o.due_this_week == 0 {
                    return NextStep::new(
                        "next-step",
                        "No order is due this week.",
                        "Open orders",
                        |_, _, cx| {
                            navigate(
                                Route::Orders {
                                    filter: OrderFilter::Open,
                                    open: None,
                                },
                                cx,
                            )
                        },
                    )
                    .into();
                }
                let due = f.plural(o.due_this_week, "order is", "orders are");
                NextStep::new(
                    "next-step",
                    format!("{due} due this week."),
                    "Show them",
                    |_, _, cx| orders::show_due(OrderFilter::Open, DueBand::ThisWeek, cx),
                )
                .into()
            },
            cx,
        )
}

fn revenue(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.figures, "revenue")
        .skeleton(TimeChart::skeleton)
        .on_retry(retry(weak))
        .on_settings(open_settings)
        .data(
            |o| {
                let points = o.revenue_by_month.iter().map(|(month, cents)| {
                    let month = local(month);
                    ChartPoint::new(
                        f.month(&month).text,
                        *cents as f64 / 100.,
                        money(&f, *cents),
                    )
                    .period(f.month_year(&month).text)
                });
                TimeChart::bars("revenue-chart", "Delivered", points)
                    .axis(move |v| f.compact(v.round() as i64).text.into())
                    .empty(
                        EmptyState::nothing_yet("revenue-empty", "No revenue yet")
                            .body("Delivered orders count here, by month."),
                    )
                    .into()
            },
            cx,
        )
}

fn stock_value(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.figures, "stock")
        .skeleton(TimeChart::skeleton)
        .on_retry(retry(weak))
        .on_settings(open_settings)
        .data(
            |o| {
                let points = o.stock_by_week.iter().map(|(at, cents)| {
                    let at = local(at);
                    ChartPoint::new(f.date(&at).text, *cents as f64 / 100., money(&f, *cents))
                        .period(f.weekday_date(&at).text)
                });
                TimeChart::line("stock-chart", "Stock value", points)
                    .axis(move |v| f.compact(v.round() as i64).text.into())
                    .empty(
                        EmptyState::nothing_yet("stock-empty", "No stock counted yet")
                            .body("Count your stock once to start the line."),
                    )
                    .into()
            },
            cx,
        )
}

fn late_orders(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.late, "late")
        .skeleton(|| RowShelf::skeleton(5))
        .on_retry(retry(weak))
        .on_settings(open_settings)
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
                        let number = o.number;
                        let mut overdue = f.plural(o.days_late, "day late", "days late");
                        overdue.tone = Tone::Bad;
                        ListRow::new(("late", number as usize), format!("Order {number}"))
                            .detail(o.customer.clone())
                            .value(money(&f, o.total))
                            .sub_value(overdue)
                            .on_click(move |_, _, cx| {
                                navigate(
                                    Route::Orders {
                                        filter: OrderFilter::All,
                                        open: Some(number),
                                    },
                                    cx,
                                )
                            })
                    }))
                    .on_show_all(|_, _, cx| orders::show_late(cx))
                    .empty(
                        EmptyState::all_done("late-empty", "All caught up")
                            .body("No order is late."),
                    )
                    .into()
            },
            cx,
        )
}

fn low_stock(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.low, "low")
        .skeleton(|| RowShelf::skeleton(5))
        .on_retry(retry(weak))
        .on_settings(open_settings)
        .data(
            |low| {
                let shelf = RowShelf::new("low-stock");
                let shelf = if low.is_empty() {
                    shelf
                } else {
                    shelf.count(f.count(low.len()).text)
                };
                shelf
                    .rows(low.iter().map(|m| {
                        let id = m.id;
                        let mut stock = m.unit.quantity(&f, m.stock);
                        stock.tone = if m.stock == 0 { Tone::Bad } else { Tone::Warn };
                        ListRow::new(("low", id as usize), m.name.clone())
                            .detail(m.category.name())
                            .value(stock)
                            .sub_value(format!(
                                "reorder at {}",
                                m.unit.quantity(&f, m.reorder_level)
                            ))
                            .on_click(move |_, _, cx| open_material(id, cx))
                    }))
                    .on_show_all(|_, _, cx| navigate(Route::Materials(MaterialsView::Table), cx))
                    .empty(
                        EmptyState::all_done("low-empty", "Nothing is running low")
                            .icon(Icon::Stock)
                            .body("Every material is above its reorder level."),
                    )
                    .into()
            },
            cx,
        )
}

fn activity(page: &OverviewPage, weak: &WeakEntity<OverviewPage>, cx: &App) -> WidgetContent {
    let f = Format::of(cx);
    WidgetContent::load(&page.figures, "activity")
        .skeleton(|| RowShelf::skeleton(5))
        .on_retry(retry(weak))
        .on_settings(open_settings)
        .data(
            |o| {
                RowShelf::new("activity-rows")
                    .rows(o.activity.iter().enumerate().map(|(i, a)| {
                        let subject = a.subject;
                        ListRow::new(("activity", i), a.text.clone())
                            .value(f.age(&local(&a.at)).text)
                            .on_click(move |_, _, cx| match subject {
                                Subject::Order(number) => navigate(
                                    Route::Orders {
                                        filter: OrderFilter::All,
                                        open: Some(number),
                                    },
                                    cx,
                                ),
                                Subject::Material(id) => open_material(id, cx),
                                Subject::Workshop => navigate(
                                    Route::Settings(crate::route::SettingsPage::Profile),
                                    cx,
                                ),
                            })
                    }))
                    .empty(
                        EmptyState::nothing_yet("activity-empty", "Nothing has happened yet")
                            .body("Orders taken, moved and delivered show here."),
                    )
                    .into()
            },
            cx,
        )
}

impl Render for OverviewPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        scroll_area("overview-scroll").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(1280.))
                .mx_auto()
                .p(t.metrics.padding)
                .child(self.dashboard.clone()),
        )
    }
}
