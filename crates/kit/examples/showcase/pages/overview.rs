//! Overview: the workshop at a glance, as a dashboard the user arranges. Its widgets
//! load from three requests (the overview's figures, the late orders, the materials
//! running low), so one failing leaves the others standing.

use veelume_kit::format::{Better, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, Context, Entity, Global, Subscription, Task, WeakEntity, Window, div,
};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::parts::{
    Arrangement, Button, ButtonVariant, ChartPoint, Dashboard, DashboardEvent, EmptyState,
    FigureTile, Icon, ListRow, LoadState, NextStep, Placed, RowShelf, TimeChart, Tone,
    WidgetContent, WidgetSize, WidgetSpec, icon, scroll_area,
};
use veelume_kit::tokens;

use super::{load, local, money, open_settings, order_name};
use crate::app::{navigate, open_material};
use crate::backend::{OrderFilter, OrderRow, Overview, Revision, backend, changed};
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
        let (dashboard, kept) = Self::dashboard(cx);
        let subscriptions = vec![
            kept,
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
            // The widgets' titles are the dashboard's: it is made again in the new
            // words, in the arrangement the user left.
            l10n::observe(cx, |this: &mut Self, cx| {
                let (dashboard, kept) = Self::dashboard(cx);
                this.dashboard = dashboard;
                this._subscriptions[0] = kept;
                cx.notify();
            }),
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

    /// The dashboard in the current words, in the arrangement kept, and what keeps
    /// the user's changes to it.
    fn dashboard(cx: &mut Context<'_, Self>) -> (Entity<Dashboard>, Subscription) {
        let page = cx.entity().downgrade();
        let kept = cx.try_global::<KeptArrangement>().map(|k| k.0.clone());
        let t = Texts::of(cx);
        let dashboard = cx.new(|cx| {
            let dashboard = Dashboard::new(
                "overview",
                catalog(page.clone(), t),
                default_arrangement(),
                cx,
            )
            .title(tr!(t, "nav-overview"))
            .actions(move |_, cx| refresh(&page, cx));
            match kept {
                Some(kept) => dashboard.with_arrangement(kept),
                None => dashboard,
            }
        });
        let subscription = cx.subscribe(&dashboard, |_, _, event: &DashboardEvent, cx| {
            let DashboardEvent::Changed(arrangement) = event;
            cx.set_global(KeptArrangement(arrangement.clone()));
        });
        (dashboard, subscription)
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

/// The page's Refresh (F5 does the same): every page loads again, the overview's
/// widgets show it beside their titles.
fn refresh(page: &WeakEntity<OverviewPage>, cx: &App) -> AnyElement {
    let waiting = page.upgrade().is_some_and(|page| {
        let page = page.read(cx);
        page.figures.load().is_waiting()
            || page.late.load().is_waiting()
            || page.low.load().is_waiting()
    });
    Button::new("overview-refresh", tr!(cx, "keys-refresh"))
        .icon(icon(Icon::Refresh))
        .variant(ButtonVariant::Ghost)
        .loading(waiting)
        .on_click(|_, _, cx| changed(cx))
        .into_any_element()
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
fn catalog(page: WeakEntity<OverviewPage>, t: Texts) -> Vec<WidgetSpec> {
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
        WidgetSpec::new(
            "orders",
            tr!(t, "nav-orders"),
            WidgetSize::Small,
            widget(open_orders),
        )
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new(
            "next",
            tr!(t, "overview-deliveries"),
            WidgetSize::Small,
            widget(next_step),
        )
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new(
            "revenue",
            tr!(t, "overview-revenue"),
            WidgetSize::Wide,
            widget(revenue),
        )
        .sizes([WidgetSize::Large]),
        WidgetSpec::new(
            "late",
            tr!(t, "overview-late-orders"),
            WidgetSize::Tall,
            widget(late_orders),
        )
        .sizes([WidgetSize::Large]),
        WidgetSpec::new(
            "low",
            tr!(t, "suppliers-below-reorder"),
            WidgetSize::Tall,
            widget(low_stock),
        )
        .sizes([WidgetSize::Large]),
        WidgetSpec::new(
            "stock",
            tr!(t, "materials-stock-value"),
            WidgetSize::Large,
            widget(stock_value),
        )
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new(
            "activity",
            tr!(t, "overview-activity"),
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
                FigureTile::new(f.count(o.open), tr!(f, "overview-open-orders"))
                    .change(
                        f.change(change, 0, Better::Up),
                        Some(tr!(f, "overview-from-last-week").into()),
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
                        tr!(f, "overview-none-due"),
                        tr!(f, "overview-open-orders"),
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
                NextStep::new(
                    "next-step",
                    tr!(f, "overview-due-this-week", count = o.due_this_week),
                    tr!(f, "overview-show-them"),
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
                TimeChart::bars("revenue-chart", tr!(f, "overview-delivered"), points)
                    .axis(move |v| f.compact(v.round() as i64).text.into())
                    .empty(
                        EmptyState::nothing_yet("revenue-empty", tr!(f, "overview-no-revenue"))
                            .body(tr!(f, "overview-no-revenue-body")),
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
                TimeChart::line("stock-chart", tr!(f, "materials-stock-value"), points)
                    .axis(move |v| f.compact(v.round() as i64).text.into())
                    .empty(
                        EmptyState::nothing_yet("stock-empty", tr!(f, "overview-no-stock"))
                            .body(tr!(f, "overview-no-stock-body")),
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
                        let mut overdue = veelume_kit::format::Formatted::from(tr!(
                            f,
                            "orders-days-late",
                            count = o.days_late
                        ));
                        overdue.tone = Tone::Bad;
                        ListRow::new(("late", number as usize), order_name(number, f.texts()))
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
                        EmptyState::all_done("late-empty", tr!(f, "overview-caught-up"))
                            .body(tr!(f, "overview-none-late")),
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
                            .detail(m.category.name(f.texts()))
                            .value(stock)
                            .sub_value(tr!(
                                f,
                                "materials-reorder-at",
                                quantity = m.unit.quantity(&f, m.reorder_level)
                            ))
                            .on_click(move |_, _, cx| open_material(id, cx))
                    }))
                    .on_show_all(|_, _, cx| navigate(Route::Materials(MaterialsView::Table), cx))
                    .empty(
                        EmptyState::all_done("low-empty", tr!(f, "overview-none-low"))
                            .icon(Icon::Stock)
                            .body(tr!(f, "overview-none-low-body")),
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
                        ListRow::new(("activity", i), a.event.text(f.texts()))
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
                                Subject::Supplier(id) => navigate(Route::Suppliers(Some(id)), cx),
                                Subject::Workshop => navigate(
                                    Route::Settings(crate::route::SettingsPage::Profile),
                                    cx,
                                ),
                            })
                    }))
                    .empty(
                        EmptyState::nothing_yet("activity-empty", tr!(f, "overview-no-activity"))
                            .body(tr!(f, "overview-no-activity-body")),
                    )
                    .into()
            },
            cx,
        )
}

impl Render for OverviewPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        // A data page: the dashboard fills the width, its grid taking more columns
        // on a wide window.
        let t = tokens(cx);
        scroll_area("overview-scroll").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .p(t.metrics.padding)
                .child(self.dashboard.clone()),
        )
    }
}
