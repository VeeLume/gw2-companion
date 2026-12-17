use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use super::chart::{bar_stride, line_ticks, nice_top};
use super::*;
use crate::Breakpoint;
use crate::gpui::component::Root;
use crate::gpui::prelude::*;
use crate::gpui::{self, Entity, TestAppContext, VisualTestContext, div, px, size};
use crate::overlay::{act_on_latest_toast, toast_count};

use WidgetSize::{Large, Small, Tall, Wide};

fn arrangement(widgets: &[(&str, WidgetSize)]) -> Arrangement {
    Arrangement::new(widgets.iter().map(|(id, size)| Placed::new(*id, *size)))
}

fn ids(a: &Arrangement) -> Vec<&str> {
    a.ids().collect()
}

/// A workshop's overview: a figure, a wide chart, a tall shelf, a next step, a line.
fn overview() -> Arrangement {
    arrangement(&[
        ("orders", Small),
        ("revenue", Wide),
        ("late", Tall),
        ("due", Small),
        ("stock", Wide),
    ])
}

fn cell(column: u16, row: u16, columns: u16, rows: u16) -> GridCell {
    GridCell {
        column,
        row,
        columns,
        rows,
    }
}

#[test]
fn widgets_are_added_removed_and_put_back() {
    let mut a = overview();
    assert!(a.add("customers", Small));
    assert!(!a.add("customers", Wide), "a widget shows once");
    assert_eq!(a.size_of("customers"), Some(Small));

    let removed = a.remove("late").unwrap();
    assert_eq!(removed.index, 2);
    assert_eq!(ids(&a), ["orders", "revenue", "due", "stock", "customers"]);
    assert!(a.remove("late").is_none());
    // Undo puts it back where it was, at its size.
    assert!(a.restore(removed.clone()));
    assert_eq!(a, {
        let mut b = overview();
        b.add("customers", Small);
        b
    });
    assert!(!a.restore(removed.clone()), "never twice");

    // With fewer widgets since, it goes to the end.
    let mut b = arrangement(&[("orders", Small)]);
    assert!(b.restore(Removed {
        index: 4,
        placed: Placed::new("late", Tall),
    }));
    assert_eq!(ids(&b), ["orders", "late"]);
}

#[test]
fn widgets_move_through_the_order_and_resize() {
    let mut a = overview();
    assert!(!a.move_by("orders", -1), "the first stays first");
    assert!(a.move_by("orders", 1));
    assert_eq!(ids(&a), ["revenue", "orders", "late", "due", "stock"]);
    assert!(!a.move_by("stock", 1), "the last stays last");
    assert!(a.move_by("stock", -10));
    assert_eq!(ids(&a)[0], "stock");
    // Dropped onto a later widget, it lands after it.
    let mut b = overview();
    assert!(b.move_to("orders", b.index_of("late").unwrap()));
    assert_eq!(ids(&b), ["revenue", "late", "orders", "due", "stock"]);
    assert!(!b.move_to("gone", 0));

    assert!(b.resize("revenue", Large));
    assert!(!b.resize("revenue", Large), "already that size");
    assert!(!b.resize("gone", Small));
    assert_eq!(b.size_of("revenue"), Some(Large));
}

#[test]
fn unknown_widgets_are_dropped_and_sizes_fall_back() {
    let mut stored = arrangement(&[
        ("orders", Large),
        ("retired", Small),
        ("revenue", Wide),
        ("orders", Small),
    ]);
    stored.retain_known(|id| match id {
        "orders" => Some((vec![Small, Wide], Small)),
        "revenue" => Some((vec![Wide, Large], Wide)),
        _ => None,
    });
    assert_eq!(stored, arrangement(&[("orders", Small), ("revenue", Wide)]));
}

#[test]
fn columns_follow_the_breakpoint() {
    assert_eq!(grid_columns(Breakpoint::Expanded), 4);
    assert_eq!(grid_columns(Breakpoint::Medium), 2);
    assert_eq!(grid_columns(Breakpoint::Compact), 1);
}

#[test]
fn widgets_land_in_order_on_each_grid() {
    let a = overview();
    // Four columns: the overview fills two rows exactly.
    let four = a.place(4);
    assert_eq!(
        four,
        [
            cell(0, 0, 1, 1),
            cell(1, 0, 2, 1),
            cell(3, 0, 1, 2),
            cell(0, 1, 1, 1),
            cell(1, 1, 2, 1),
        ]
    );
    assert_eq!(Arrangement::rows(&four), 2);
    // Two columns: each widget after the one before it, never back-filling.
    let two = a.place(2);
    assert_eq!(
        two,
        [
            cell(0, 0, 1, 1),
            cell(0, 1, 2, 1),
            cell(0, 2, 1, 2),
            cell(1, 2, 1, 1),
            cell(0, 4, 2, 1),
        ]
    );
    assert_eq!(Arrangement::rows(&two), 5);
    // One column: wide widgets take the column; tall ones keep two rows.
    let one = a.place(1);
    assert_eq!(
        one,
        [
            cell(0, 0, 1, 1),
            cell(0, 1, 1, 1),
            cell(0, 2, 1, 2),
            cell(0, 4, 1, 1),
            cell(0, 5, 1, 1),
        ]
    );
    assert!(Arrangement::default().place(4).is_empty());
}

#[test]
fn arrows_move_a_widget_on_the_grid() {
    let smalls = |n: usize| Arrangement::new((0..n).map(|i| Placed::new(format!("w{i}"), Small)));
    // Four columns of small widgets: w5 sits under w1.
    let mut a = smalls(8);
    assert!(a.move_toward("w5", Direction::Up, 4));
    assert_eq!(ids(&a), ["w0", "w5", "w1", "w2", "w3", "w4", "w6", "w7"]);
    assert_eq!(a.place(4)[1], cell(1, 0, 1, 1), "now above where it was");
    assert!(
        !a.move_toward("w5", Direction::Up, 4),
        "nothing above the top row"
    );
    assert!(a.move_toward("w5", Direction::Down, 4));
    assert_eq!(a.place(4)[a.index_of("w5").unwrap()], cell(1, 1, 1, 1));
    assert!(!a.move_toward("w5", Direction::Down, 4), "nothing below");
    // Left and Right go through the order.
    let mut b = smalls(3);
    assert!(b.move_toward("w1", Direction::Left, 4));
    assert_eq!(ids(&b), ["w1", "w0", "w2"]);
    assert!(b.move_toward("w1", Direction::Right, 4));
    assert_eq!(ids(&b), ["w0", "w1", "w2"]);
    // One column: Up and Down are earlier and later.
    let mut c = smalls(3);
    assert!(c.move_toward("w2", Direction::Up, 1));
    assert_eq!(ids(&c), ["w0", "w2", "w1"]);
    assert!(c.move_toward("w0", Direction::Down, 1));
    assert_eq!(ids(&c), ["w2", "w0", "w1"]);
    // Under a wide widget, Up finds it by the shared column.
    let mut d = overview();
    assert!(d.move_toward("stock", Direction::Up, 4));
    assert_eq!(ids(&d), ["orders", "stock", "revenue", "late", "due"]);
}

#[cfg(feature = "serde")]
#[test]
fn an_arrangement_round_trips_through_json() {
    let a = overview();
    let json = serde_json::to_string(&a).unwrap();
    assert_eq!(
        json,
        r#"{"widgets":[{"id":"orders","size":"small"},{"id":"revenue","size":"wide"},{"id":"late","size":"tall"},{"id":"due","size":"small"},{"id":"stock","size":"wide"}]}"#
    );
    assert_eq!(serde_json::from_str::<Arrangement>(&json).unwrap(), a);
    assert_eq!(
        serde_json::from_str::<Arrangement>("{}").unwrap(),
        Arrangement::default()
    );
}

#[test]
fn value_axes_end_on_round_numbers() {
    assert_eq!(nice_top(46_100.), (50_000., 2));
    assert_eq!(nice_top(19_345.), (20_000., 2));
    assert_eq!(nice_top(7.), (7.5, 3));
    assert_eq!(nice_top(0.), (1., 3));
    // Bar labels: every k-th, the latest included where a stride divides the count.
    assert_eq!(bar_stride(12, 12), 1);
    assert_eq!(bar_stride(12, 7), 2);
    assert_eq!(bar_stride(12, 5), 3);
    assert_eq!(bar_stride(7, 3), 3, "no stride divides 7: every third");
    // Line labels: evenly spread, the first and the latest.
    assert_eq!(line_ticks(13, 8), 7);
    assert_eq!(line_ticks(13, 4), 4);
    assert_eq!(line_ticks(12, 6), 2);
}

/// The test's catalog: each widget draws a plain body.
fn catalog() -> Vec<WidgetSpec> {
    let plain = |_: WidgetSize, _: &mut gpui::Window, _: &mut gpui::App| {
        WidgetContent::new(div().size_full())
    };
    vec![
        WidgetSpec::new("orders", "Orders", Small, plain).sizes([Wide]),
        WidgetSpec::new("revenue", "Revenue", Wide, plain).sizes([Large]),
        WidgetSpec::new("late", "Late orders", Tall, plain),
        WidgetSpec::new("due", "Deliveries", Small, plain),
        WidgetSpec::new("stock", "Stock value", Wide, plain),
        WidgetSpec::new("customers", "Customers", Small, plain),
    ]
}

type Events = Rc<RefCell<Vec<Arrangement>>>;

fn open(
    width: f32,
    stored: Option<Arrangement>,
    cx: &mut TestAppContext,
) -> (Entity<Dashboard>, Events, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let slot: Rc<RefCell<Option<Entity<Dashboard>>>> = Rc::default();
    let events: Events = Rc::default();
    let (s, e) = (slot.clone(), events.clone());
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let dashboard = cx.new(|cx| {
            let d = Dashboard::new("test", catalog(), overview(), cx);
            match stored {
                Some(stored) => d.with_arrangement(stored),
                None => d,
            }
        });
        cx.subscribe(&dashboard, move |_, _, event: &DashboardEvent, _| {
            let DashboardEvent::Changed(a) = event;
            e.borrow_mut().push(a.clone());
        })
        .detach();
        *s.borrow_mut() = Some(dashboard.clone());
        Root::new(dashboard, window, cx)
    });
    vcx.simulate_resize(size(px(width), px(900.)));
    settle(vcx);
    let dashboard = slot.borrow().clone().expect("dashboard built");
    (dashboard, events, vcx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    }
}

fn order(dashboard: &Entity<Dashboard>, cx: &mut VisualTestContext) -> Vec<String> {
    dashboard.read_with(cx, |d, _| {
        d.arrangement().ids().map(str::to_owned).collect()
    })
}

#[gpui::test]
fn the_grid_draws_each_size_by_the_breakpoint(cx: &mut TestAppContext) {
    let (_, _, cx) = open(1200., None, cx);
    let orders = cx.debug_bounds("dashboard-widget-orders").expect("orders");
    let revenue = cx
        .debug_bounds("dashboard-widget-revenue")
        .expect("revenue");
    let late = cx.debug_bounds("dashboard-widget-late").expect("late");
    let gap = f32::from(revenue.left() - orders.right());
    assert!(gap > 0., "a gap between widgets");
    let (w, h) = (f32::from(orders.size.width), f32::from(orders.size.height));
    assert!(
        (f32::from(revenue.size.width) - (2. * w + gap)).abs() < 1.,
        "wide: two columns"
    );
    assert!(
        (f32::from(late.size.height) - (2. * h + gap)).abs() < 1.,
        "tall: two rows"
    );
    assert_eq!(late.top(), orders.top(), "on the first row");
    assert!((h - f32::from(row_height(crate::Density::Compact))).abs() < 1.);
}

#[gpui::test]
fn a_phone_stacks_the_widgets_in_one_column(cx: &mut TestAppContext) {
    let (_, _, cx) = open(390., None, cx);
    let orders = cx.debug_bounds("dashboard-widget-orders").expect("orders");
    let revenue = cx
        .debug_bounds("dashboard-widget-revenue")
        .expect("revenue");
    assert_eq!(orders.left(), revenue.left());
    assert_eq!(orders.size.width, revenue.size.width);
    assert!(revenue.top() > orders.bottom());
}

#[gpui::test]
fn a_stored_arrangement_loses_unknown_widgets(cx: &mut TestAppContext) {
    let stored = arrangement(&[("retired", Small), ("stock", Large), ("orders", Small)]);
    let (dashboard, _, cx) = open(1200., Some(stored), cx);
    let a = dashboard.read_with(cx, |d, _| d.arrangement().clone());
    assert_eq!(a, arrangement(&[("stock", Wide), ("orders", Small)]));
    assert!(cx.debug_bounds("dashboard-widget-retired").is_none());
}

#[gpui::test]
fn removing_offers_undo_and_undo_puts_it_back(cx: &mut TestAppContext) {
    let (dashboard, events, cx) = open(1200., None, cx);
    cx.update(|window, cx| dashboard.update(cx, |d, cx| d.remove("revenue", window, cx)));
    settle(cx);
    assert_eq!(order(&dashboard, cx), ["orders", "late", "due", "stock"]);
    assert!(cx.debug_bounds("dashboard-widget-revenue").is_none());
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 1);
    assert!(cx.update(act_on_latest_toast), "Undo");
    settle(cx);
    assert_eq!(
        order(&dashboard, cx),
        ["orders", "revenue", "late", "due", "stock"]
    );
    assert_eq!(events.borrow().len(), 2, "removed, then restored");
    // A removal the toast lets pass stays.
    cx.update(|window, cx| dashboard.update(cx, |d, cx| d.remove("due", window, cx)));
    settle(cx);
    cx.executor().advance_clock(Duration::from_secs(20));
    settle(cx);
    assert_eq!(
        order(&dashboard, cx),
        ["orders", "revenue", "late", "stock"]
    );
}

#[gpui::test]
fn alt_and_an_arrow_move_the_focused_widget(cx: &mut TestAppContext) {
    let (dashboard, events, cx) = open(1200., None, cx);
    cx.update(|window, cx| dashboard.update(cx, |d, cx| d.focus_widget("orders", window, cx)));
    settle(cx);
    cx.simulate_keystrokes("alt-right");
    settle(cx);
    assert_eq!(
        order(&dashboard, cx),
        ["revenue", "orders", "late", "due", "stock"]
    );
    cx.simulate_keystrokes("alt-down");
    settle(cx);
    // Under "orders" (column 1 to 2 of the first row) sits "stock".
    assert_eq!(
        order(&dashboard, cx),
        ["revenue", "late", "due", "stock", "orders"]
    );
    cx.simulate_keystrokes("alt-left");
    settle(cx);
    assert_eq!(
        order(&dashboard, cx),
        ["revenue", "late", "due", "orders", "stock"]
    );
    assert_eq!(events.borrow().len(), 3);
    let focused = cx.update(|window, cx| {
        dashboard.update(cx, |d, cx| d.handle("orders", cx).is_focused(window))
    });
    assert!(focused, "focus stays on the moved widget");
}

#[gpui::test]
fn adding_resizing_and_resetting(cx: &mut TestAppContext) {
    let (dashboard, events, cx) = open(1200., None, cx);
    dashboard.update(cx, |d, cx| {
        d.add("customers", cx);
        d.add("customers", cx);
        d.add("unknown", cx);
        d.resize("orders", Wide, cx);
        d.resize("orders", Tall, cx);
    });
    settle(cx);
    let a = dashboard.read_with(cx, |d, _| d.arrangement().clone());
    assert_eq!(a.size_of("customers"), Some(Small));
    assert_eq!(
        a.size_of("orders"),
        Some(Wide),
        "Tall is not one of its sizes"
    );
    assert_eq!(events.borrow().len(), 2);
    assert!(cx.debug_bounds("dashboard-widget-customers").is_some());
    dashboard.update(cx, |d, cx| d.reset(cx));
    settle(cx);
    assert_eq!(
        dashboard.read_with(cx, |d, _| d.arrangement().clone()),
        overview()
    );
    assert_eq!(events.borrow().len(), 3);
}

/// Every shape, as an app draws them: a figure, bars, a line, a next step, a shelf of
/// more rows than fit, and a widget whose data failed.
fn shapes() -> Vec<WidgetSpec> {
    use crate::format::{Better, Format};
    use crate::parts::{EmptyState, ListRow, Load, LoadState, Problem};
    let points = |f: Format| -> Vec<ChartPoint> {
        (0..12)
            .map(|i| ChartPoint::new(format!("P{i}"), 100. + i as f64, f.count(100 + i)))
            .collect()
    };
    vec![
        WidgetSpec::new("figure", "Orders", Small, |_, _, cx| {
            let f = Format::of(cx);
            FigureTile::new(f.count(23), "Open orders")
                .change(f.change(0.15, 0, Better::Up), Some("from last week".into()))
                .sparkline(vec![1., 3., 2., 4.])
                .into()
        }),
        WidgetSpec::new("bars", "Revenue", Wide, move |_, _, cx| {
            TimeChart::bars("bars-chart", "Revenue", points(Format::of(cx)))
                .axis(|v| v.to_string().into())
                .into()
        }),
        WidgetSpec::new("shelf", "Late orders", Tall, |_, _, _| {
            RowShelf::new("shelf-rows")
                .count("8")
                .rows((0..8).map(|i| {
                    ListRow::new(format!("late-{i}"), format!("Order {i}")).detail("Customer")
                }))
                .on_show_all(|_, _, _| {})
                .empty(EmptyState::all_done("shelf-empty", "No late orders"))
                .into()
        }),
        WidgetSpec::new("step", "Deliveries", Small, |_, _, _| {
            NextStep::new(
                "step-action",
                "3 orders are due this week.",
                "Show them",
                |_, _, _| {},
            )
            .into()
        }),
        WidgetSpec::new("line", "Stock value", Wide, move |_, _, cx| {
            TimeChart::line("line-chart", "Stock value", points(Format::of(cx))).into()
        }),
        WidgetSpec::new("failed", "Customers", Small, |_, _, cx| {
            let state: LoadState<()> = LoadState::from_load(
                Load::Failed(Problem::failed("the server did not answer")),
                None,
            );
            WidgetContent::load(&state, "failed-load")
                .skeleton(FigureTile::skeleton)
                .data(|_| WidgetContent::new(div()), cx)
        }),
    ]
}

#[gpui::test]
fn every_shape_draws_and_a_shelf_shows_the_rows_that_fit(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let default = arrangement(&[
        ("figure", Small),
        ("bars", Wide),
        ("shelf", Tall),
        ("step", Small),
        ("line", Wide),
        ("failed", Small),
    ]);
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let dashboard = cx.new(|cx| Dashboard::new("shapes", shapes(), default, cx));
        Root::new(dashboard, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(900.)));
    settle(cx);
    for id in ["figure", "bars", "shelf", "step", "line", "failed"] {
        let selector: &'static str = Box::leak(format!("dashboard-widget-{id}").into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some(), "{id} draws");
    }
    // A tall card at the compact density has room for five two-line rows and Show all.
    assert!(cx.debug_bounds("list-row-title-late-0").is_some());
    assert!(cx.debug_bounds("list-row-title-late-4").is_some());
    assert!(cx.debug_bounds("list-row-title-late-5").is_none());
}

#[test]
fn a_right_to_left_grid_is_mirrored() {
    use super::container::mirrored_column;
    // Four columns: the first cell sits at the right edge, a wide one ends there.
    assert_eq!(mirrored_column(cell(0, 0, 1, 1), 4), 3);
    assert_eq!(mirrored_column(cell(0, 0, 2, 1), 4), 2);
    assert_eq!(mirrored_column(cell(3, 0, 1, 1), 4), 0);
    assert_eq!(mirrored_column(cell(0, 0, 1, 1), 1), 0);
    let rtl = |tag: &str| crate::l10n::Locale::from_tag(tag).unwrap().right_to_left();
    assert!(rtl("ar") && rtl("he-IL") && rtl("fa"));
    assert!(!rtl("en") && !rtl("de-AT"));
}

#[gpui::test]
fn alt_and_an_arrow_follow_what_is_seen_right_to_left(cx: &mut TestAppContext) {
    let (dashboard, _, cx) = open(1200., None, cx);
    cx.update(|_, cx| {
        crate::l10n::set_locale(crate::l10n::Locale::from_tag("ar").unwrap(), cx);
    });
    dashboard.update(cx, |_, cx| cx.notify());
    settle(cx);
    // Orders reads first: it sits at the right edge, Revenue to its left.
    let orders = cx.debug_bounds("dashboard-widget-orders").unwrap();
    let revenue = cx.debug_bounds("dashboard-widget-revenue").unwrap();
    assert!(orders.left() > revenue.left());
    cx.update(|window, cx| dashboard.update(cx, |d, cx| d.focus_widget("orders", window, cx)));
    settle(cx);
    // Left is later here.
    cx.simulate_keystrokes("alt-left");
    settle(cx);
    assert_eq!(
        order(&dashboard, cx),
        ["revenue", "orders", "late", "due", "stock"]
    );
}

#[gpui::test]
fn a_failed_refresh_in_a_widget_header_offers_try_again_as_an_icon(cx: &mut TestAppContext) {
    use crate::parts::{Load, LoadState, Problem};
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let spec = WidgetSpec::new("stock", "Below reorder", Small, |_, _, cx| {
        let state = LoadState::from_load(
            Load::RefreshFailed(
                (),
                Problem::failed("the server did not answer"),
                chrono::Utc::now(),
            ),
            Some(chrono::Utc::now()),
        );
        WidgetContent::load(&state, "stock-load")
            .on_retry(|_, _, _| {})
            .data(|_| WidgetContent::new(div()), cx)
    });
    let default = arrangement(&[("stock", Small)]);
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let dashboard = cx.new(|cx| Dashboard::new("retry", vec![spec], default, cx));
        Root::new(dashboard, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(900.)));
    settle(cx);
    let retry = cx.debug_bounds("refresh-failed-retry").expect("Try again");
    let control = cx.update(|_, cx| crate::tokens(cx).metrics.control);
    assert_eq!(
        retry.size.width, control,
        "an icon button, not a pill that clips"
    );
}

#[gpui::test]
fn a_narrow_shelf_puts_values_under_the_names(cx: &mut TestAppContext) {
    use crate::parts::ListRow;
    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, _| NarrowShelf);
    cx.simulate_resize(size(px(800.), px(600.)));
    settle(cx);
    let title = cx.debug_bounds("list-row-title-leather").expect("the name");
    let value = cx
        .debug_bounds("list-row-value-leather")
        .expect("its value");
    assert!(
        value.top() >= title.bottom(),
        "the value on the second line"
    );
    // The name has the row's width: it is not cut short by the value.
    let row = cx.debug_bounds("dashboard-card-narrow").unwrap();
    assert!(title.right() <= row.right());
    let _ = ListRow::new("x", "x");
}

/// A shelf in a card 220 px wide.
struct NarrowShelf;

impl Render for NarrowShelf {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<'_, Self>,
    ) -> impl IntoElement {
        use crate::parts::ListRow;
        div().w(px(220.)).h(px(300.)).child(
            div()
                .debug_selector(|| "dashboard-card-narrow".into())
                .size_full()
                .child(WidgetCard::new(
                    "narrow",
                    "Below reorder",
                    RowShelf::new("narrow-rows").rows([ListRow::new(
                        "leather",
                        "Leather offcuts, tan",
                    )
                    .detail("Saddlery Brandt")
                    .value("4 of 20")]),
                )),
        )
    }
}

#[gpui::test]
fn the_pages_actions_come_before_add_widget(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let dashboard = cx.new(|cx| {
            Dashboard::new("actions", catalog(), overview(), cx)
                .title("Overview")
                .actions(|_, _| {
                    div()
                        .debug_selector(|| "page-action".into())
                        .w(px(60.))
                        .h(px(20.))
                        .into_any_element()
                })
        });
        Root::new(dashboard, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(900.)));
    settle(cx);
    let action = cx.debug_bounds("page-action").expect("the action draws");
    let add = cx.debug_bounds("dashboard-add").expect("Add widget");
    assert!(action.right() <= add.left(), "before Add widget");
    assert!(
        (action.center().y - add.center().y).abs() < px(1.),
        "on its row"
    );
}

/// A dashboard `width` wide with one tall shelf of `rows`, settled.
fn tall_shelf(
    width: f32,
    rows: fn() -> Vec<crate::parts::ListRow>,
    cx: &mut TestAppContext,
) -> &mut VisualTestContext {
    let spec = WidgetSpec::new("shelf", "Wallet", Tall, move |_, _, _| {
        RowShelf::new("rows").max(30).rows(rows()).into()
    });
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let default = arrangement(&[("shelf", Tall)]);
        let dashboard = cx.new(|cx| Dashboard::new("shelf", vec![spec], default, cx));
        Root::new(dashboard, window, cx)
    });
    cx.simulate_resize(size(px(width), px(900.)));
    settle(cx);
    cx
}

/// How many of the thirty rows `row-0`.. a shelf draws.
fn rows_drawn(cx: &mut VisualTestContext) -> usize {
    (0..30)
        .filter(|i| {
            let selector: &'static str =
                Box::leak(format!("list-row-title-row-{i}").into_boxed_str());
            cx.debug_bounds(selector).is_some()
        })
        .count()
}

fn thirty(detail: bool) -> Vec<crate::parts::ListRow> {
    (0..30)
        .map(|i| {
            let row =
                crate::parts::ListRow::new(format!("row-{i}"), format!("Currency {i}")).value("12");
            if detail { row.detail("Held") } else { row }
        })
        .collect()
}

#[gpui::test]
fn a_shelf_counts_each_row_at_its_own_height(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let two_lines = rows_drawn(tall_shelf(1200., || thirty(true), cx));
    let one_line = rows_drawn(tall_shelf(1200., || thirty(false), cx));
    let (list_row, table_row) = cx.update(|cx| {
        let m = crate::tokens(cx).metrics;
        (f32::from(m.list_row), f32::from(m.table_row))
    });
    assert!(
        (1..30).contains(&two_lines),
        "the card's height cuts the rows"
    );
    // One-line rows fill the same room: about as many more as they are shorter.
    let expected = (two_lines as f32 * list_row / table_row).floor() as usize;
    assert!(
        one_line >= expected && one_line > two_lines,
        "{one_line} one-line rows where {two_lines} two-line ones fit"
    );
}

#[gpui::test]
fn a_narrow_shelf_keeps_a_short_row_on_one_line(cx: &mut TestAppContext) {
    use crate::parts::ListRow;
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    // Four columns in a window this narrow: a card under the stacking width.
    let cx = tall_shelf(
        1050.,
        || {
            vec![
                ListRow::new("short", "Ectoplasm").value("1,000"),
                ListRow::new("long", "Pile of Crystalline Dust from the Mists").value("1,000"),
            ]
        },
        cx,
    );
    let card = cx.debug_bounds("dashboard-widget-shelf").expect("the card");
    assert!(
        card.size.width < px(super::widgets::STACK_ROWS_BELOW),
        "{card:?}"
    );
    let title = cx.debug_bounds("list-row-title-short").expect("the name");
    let value = cx.debug_bounds("list-row-value-short").expect("its value");
    assert!(value.top() < title.bottom(), "the value beside the name");
    assert!(value.left() >= title.right(), "after it");
    let title = cx
        .debug_bounds("list-row-title-long")
        .expect("the long name");
    let value = cx.debug_bounds("list-row-value-long").expect("its value");
    assert!(
        value.top() >= title.bottom(),
        "a name that does not fit beside its value puts the value under it"
    );
}
