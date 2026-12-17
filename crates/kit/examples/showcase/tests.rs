//! The app root opens and renders every page, with data and with every page failing;
//! and the parts wired into the pages behave there: the table follows the route, a
//! delete offers Undo, a bulk delete asks first, a refused count shows at its cell,
//! and a phone's width gets the bottom bar and Back.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use chrono::{TimeZone as _, Utc};
use veelume_kit::gpui::component::{Root, WindowExt as _};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    self, Entity, Focusable as _, TestAppContext, VisualTestContext, px, size,
};
use veelume_kit::keyboard::{palette_items, rank};
use veelume_kit::overlay::{act_on_latest_toast, toast_count};
use veelume_kit::parts::search::Choice as FacetChoice;
use veelume_kit::parts::{FormStatus, Value};

use crate::app::{Workbench, navigate};
use crate::backend::{Area, Backend, OrderFilter, Revision, Simulate, set_simulate};
use crate::model::{ARCHIVED, Data, NEWCOMER};
use crate::pages::new_order;
use crate::route::{CustomerView, MaterialsView, Route, SettingsPage, every_page};

fn install(cx: &mut TestAppContext, simulate: Simulate) {
    cx.update(|cx| {
        veelume_kit::init(cx);
        veelume_kit::l10n::register::<crate::Text>(cx);
        veelume_kit::l10n::set_locale(veelume_kit::l10n::Locale::EN, cx);
        crate::keys::init(cx);
        veelume_kit::motion::set_enabled(false, cx);
        veelume_kit::format::set_locale(veelume_kit::format::Locale::EN, cx);
        crate::app::init_appearance(veelume_kit::Appearance::default(), cx);
        let now = Utc.with_ymd_and_hms(2026, 12, 16, 9, 30, 0).unwrap();
        let backend = Backend::new(
            Data::seed(now),
            simulate,
            now,
            cx.background_executor().clone(),
        );
        cx.set_global(backend);
        cx.set_global(Revision::default());
    });
}

fn open(
    cx: &mut TestAppContext,
    simulate: Simulate,
) -> (Entity<Workbench>, &mut VisualTestContext) {
    install(cx, simulate);
    cx.add_window_view(|_, cx| Workbench::new(Route::Overview, cx))
}

/// The app in a window with the component layers (dialogs, toasts), as the app's own
/// window has them.
fn open_with_layers(
    cx: &mut TestAppContext,
    simulate: Simulate,
) -> (Entity<Workbench>, &mut VisualTestContext) {
    install(cx, simulate);
    let slot = Rc::new(RefCell::new(None));
    let keep = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let root = cx.new(|cx| Workbench::new(Route::Overview, cx));
        *keep.borrow_mut() = Some(root.clone());
        Root::new(root, window, cx)
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    let root = slot.borrow().clone().expect("root built");
    (root, cx)
}

/// Draw a few frames and let every request answer.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }
    cx.run_until_parked();
}

/// Go to `route` the way a page does, let its requests answer, and draw.
fn show(route: &Route, cx: &mut VisualTestContext) {
    let route = route.clone();
    cx.update(|_, cx| navigate(route, cx));
    settle(cx);
}

#[gpui::test]
fn every_page_renders(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    for route in every_page() {
        show(&route, cx);
        root.read_with(cx, |root, _| assert_eq!(root.route(), &route));
    }
}

#[gpui::test]
fn every_page_renders_when_everything_fails(cx: &mut TestAppContext) {
    let mut simulate = Simulate::instant();
    simulate.failing.extend(Area::ALL);
    let (_, cx) = open(cx, simulate);
    for route in every_page() {
        show(&route, cx);
    }
}

#[gpui::test]
fn every_page_renders_offline_and_without_permission(cx: &mut TestAppContext) {
    let mut simulate = Simulate::instant();
    simulate.denied.extend(Area::ALL);
    let (_, cx) = open(cx, simulate);
    for route in every_page() {
        show(&route, cx);
    }
    cx.update(|_, cx| set_simulate(cx, |s| s.offline = true));
    for route in every_page() {
        show(&route, cx);
    }
}

#[gpui::test]
fn every_page_renders_on_a_phone(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Simulate::instant());
    cx.simulate_resize(size(px(390.), px(844.)));
    for route in every_page() {
        show(&route, cx);
        assert!(
            cx.debug_bounds("frame-bottom-bar").is_some(),
            "{route:?} has the bottom bar"
        );
        assert!(cx.debug_bounds("frame-sidebar").is_none());
    }
}

#[gpui::test]
fn an_open_order_is_selected_in_the_table_and_named_in_the_breadcrumb(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    show(
        &Route::Orders {
            filter: OrderFilter::All,
            open: Some(1050),
        },
        cx,
    );
    let orders = root.read_with(cx, |root, _| root.orders().expect("orders built"));
    orders.read_with(cx, |page, cx| assert_eq!(page.selected(cx), Some(1050)));
    root.read_with(cx, |root, cx| {
        assert_eq!(
            root.crumb_labels(cx),
            ["Orders", "All orders", "Order 1050"]
        );
        assert_eq!(root.back_route(cx), None, "a wide window has no Back");
    });

    // Another sub page keeps its own rows; the order closes with the list.
    show(
        &Route::Orders {
            filter: OrderFilter::Ready,
            open: None,
        },
        cx,
    );
    orders.read_with(cx, |page, cx| {
        assert_eq!(page.selected(cx), None);
        assert!(!page.crumb_orders(cx).is_empty());
    });
    root.read_with(cx, |root, cx| {
        assert_eq!(root.crumb_labels(cx), ["Orders", "Ready"]);
    });
}

/// A list page has two rows of controls, the title bar and the list's bar: no page
/// header between them. An open record's pane header sits on the bar's line, as
/// high; the count is in the list's foot, never the bar.
#[gpui::test]
fn list_pages_have_one_bar_beside_the_records_pane(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Simulate::instant());
    cx.simulate_resize(size(px(1400.), px(800.)));
    let title_bar = cx.update(|_, cx| veelume_kit::tokens(cx).metrics.title_bar);
    let pages = [
        Route::Orders {
            filter: OrderFilter::Open,
            open: None,
        },
        Route::Customers(None),
        Route::Suppliers(None),
    ];
    for route in pages {
        show(&route, cx);
        let bar = cx
            .debug_bounds("list-bar")
            .unwrap_or_else(|| panic!("{route:?} has the list's bar"));
        // Under the title bar and the page's top border, nothing else.
        assert_eq!(
            bar.top(),
            title_bar + px(1.),
            "{route:?}: no page header row"
        );
        let count = cx
            .debug_bounds("list-count")
            .unwrap_or_else(|| panic!("{route:?} counts its records"));
        assert!(
            count.top() > bar.bottom(),
            "{route:?}: the count is in the foot"
        );
    }
    for route in [
        Route::Orders {
            filter: OrderFilter::Open,
            open: Some(1110),
        },
        Route::Suppliers(Some(3)),
    ] {
        show(&route, cx);
        let bar = cx.debug_bounds("list-bar").unwrap();
        let header = cx.debug_bounds("pane-header").unwrap();
        assert_eq!(bar.top(), header.top(), "{route:?}");
        assert_eq!(bar.size.height, header.size.height, "{route:?}");
        assert!(bar.right() <= header.left(), "{route:?}: beside, not over");
    }
    // Materials has nothing to search, switch or do: no bar, its views are sub pages.
    for route in [
        Route::Materials(MaterialsView::Table),
        Route::Materials(MaterialsView::Tiles),
    ] {
        show(&route, cx);
        assert!(cx.debug_bounds("list-bar").is_none(), "{route:?}: no bar");
        assert!(
            cx.debug_bounds("list-count").is_some(),
            "{route:?} counts its records"
        );
    }
    // The table holds the foot beside its total.
    show(
        &Route::Orders {
            filter: OrderFilter::Open,
            open: None,
        },
        cx,
    );
    assert!(cx.debug_bounds("table-foot").is_some());
}

/// A customer opened from elsewhere (a link, the palette) far down the list comes
/// into view; one picked in the list does not move it; a refresh keeps the place.
#[gpui::test]
fn a_customer_opened_from_a_link_scrolls_into_view(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    cx.simulate_resize(size(px(1280.), px(600.)));
    show(&Route::Customers(None), cx);
    let page = root.read_with(cx, |root, _| root.customers().expect("customers built"));
    let scroll = page.read_with(cx, |page, cx| page.list_scroll(cx));
    assert_eq!(scroll.offset(), px(0.));
    // The last customer by name, opened as a link does.
    show(&Route::Customers(Some((35, CustomerView::Overview))), cx);
    assert!(scroll.offset() > px(0.), "scrolled to it");
    assert!(scroll.first_visible().is_some());
    let at = scroll.offset();
    // The data comes again: the view stays.
    cx.update(|_, cx| crate::backend::changed(cx));
    settle(cx);
    assert_eq!(scroll.offset(), at);
    // Away and back: the place is kept.
    show(
        &Route::Orders {
            filter: OrderFilter::Open,
            open: None,
        },
        cx,
    );
    show(&Route::Customers(Some((35, CustomerView::Overview))), cx);
    assert_eq!(scroll.offset(), at);
}

#[gpui::test]
fn a_customer_record_is_named_in_the_breadcrumb(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    show(&Route::Customers(Some((17, CustomerView::Notes))), cx);
    root.read_with(cx, |root, cx| {
        let crumbs = root.crumb_labels(cx);
        assert_eq!(crumbs.len(), 2);
        assert_eq!(crumbs[0], "Customers");
        assert_ne!(crumbs[1], "Customer 17", "named once the record is in");
    });
}

#[gpui::test]
fn a_record_alone_on_a_phone_has_back(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    cx.simulate_resize(size(px(390.), px(844.)));
    let order = Route::Orders {
        filter: OrderFilter::Open,
        open: Some(1110),
    };
    show(&order, cx);
    root.read_with(cx, |root, cx| {
        assert_eq!(
            root.back_route(cx),
            Some(Route::Orders {
                filter: OrderFilter::Open,
                open: None
            })
        );
    });
    show(&Route::Customers(Some((17, CustomerView::Overview))), cx);
    root.read_with(cx, |root, cx| {
        assert_eq!(root.back_route(cx), Some(Route::Customers(None)));
    });
}

#[gpui::test]
fn deleting_an_order_offers_undo(cx: &mut TestAppContext) {
    let (root, cx) = open_with_layers(cx, Simulate::instant());
    show(
        &Route::Orders {
            filter: OrderFilter::All,
            open: Some(1050),
        },
        cx,
    );
    let orders = root.read_with(cx, |root, _| root.orders().unwrap());
    cx.update(|window, cx| orders.update(cx, |page, cx| page.delete(1050, window, cx)));
    settle(cx);
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 1);
    orders.read_with(cx, |page, cx| {
        assert!(
            !page.crumb_orders(cx).contains(&1050),
            "gone from the table"
        );
    });
    root.read_with(cx, |root, _| {
        assert_eq!(
            root.route(),
            &Route::Orders {
                filter: OrderFilter::All,
                open: None
            },
            "its detail closed"
        );
    });

    assert!(cx.update(act_on_latest_toast));
    settle(cx);
    orders.read_with(cx, |page, cx| {
        assert!(page.crumb_orders(cx).contains(&1050), "back after Undo");
    });
    root.read_with(cx, |root, _| {
        assert_eq!(
            root.route(),
            &Route::Orders {
                filter: OrderFilter::All,
                open: Some(1050)
            },
            "and open again"
        );
    });
}

#[gpui::test]
fn deleting_old_delivered_orders_asks_first(cx: &mut TestAppContext) {
    let (root, cx) = open_with_layers(cx, Simulate::instant());
    let all = Route::Orders {
        filter: OrderFilter::All,
        open: None,
    };
    show(&all, cx);
    let orders = root.read_with(cx, |root, _| root.orders().unwrap());
    let count = |cx: &mut VisualTestContext| orders.read_with(cx, |p, cx| p.crumb_orders(cx).len());
    assert_eq!(count(cx), 120 + ARCHIVED);

    // Keep them: nothing goes.
    cx.update(|window, cx| orders.update(cx, |page, cx| page.delete_stale(window, cx)));
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    cx.simulate_keystrokes("enter");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(count(cx), 120 + ARCHIVED);

    // The action: they go.
    cx.update(|window, cx| orders.update(cx, |page, cx| page.delete_stale(window, cx)));
    settle(cx);
    cx.simulate_keystrokes("tab enter");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert_eq!(count(cx), 120);

    // None left: a toast says so, no dialog.
    cx.update(|window, cx| orders.update(cx, |page, cx| page.delete_stale(window, cx)));
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(cx.update(|window, cx| toast_count(window, cx)) >= 1);
}

#[gpui::test]
fn a_count_the_backend_refuses_stays_in_its_cell(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    show(&Route::Materials(crate::route::MaterialsView::Table), cx);
    let page = root.read_with(cx, |root, _| root.materials().unwrap());
    let table = page.read_with(cx, |page, _| page.table());
    let edit = |stock: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let focus = table.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.simulate_keystrokes("home enter ctrl-a");
        cx.simulate_input(stock);
        cx.simulate_keystrokes("enter");
        settle(cx);
    };

    // Offline for the write only: switched on the backend, the page does not reload.
    let offline = |on: bool, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let backend = crate::backend::backend(cx);
            let mut switches = backend.simulate();
            switches.offline = on;
            backend.set_simulate(switches);
        })
    };
    offline(true, cx);
    edit("7", cx);
    table.read_with(cx, |t, _| {
        let (_, column, error) = t.editing().expect("the editor is open again");
        assert_eq!(column.as_ref(), "stock");
        assert!(error.is_some_and(|e| e.contains("connection")), "{error:?}");
        let stock = t.selected_row().map(|r| r.material.stock);
        assert!(stock.is_some_and(|s| s != 7), "the stock is as it was");
    });

    cx.simulate_keystrokes("escape");
    offline(false, cx);
    edit("7", cx);
    table.read_with(cx, |t, _| {
        assert!(t.editing().is_none());
        assert_eq!(t.selected_row().map(|r| r.material.stock), Some(7));
    });
    page.read_with(cx, |page, _| {
        assert!(page.message().is_some_and(|(_, m)| m.ends_with("saved.")));
    });
}

#[gpui::test]
fn search_on_orders_filters_the_table(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    show(
        &Route::Orders {
            filter: OrderFilter::All,
            open: None,
        },
        cx,
    );
    let orders = root.read_with(cx, |root, _| root.orders().unwrap());
    let search = orders.read_with(cx, |page, _| page.search().expect("the search is drawn"));
    let count = |cx: &mut VisualTestContext| orders.read_with(cx, |p, cx| p.rows(cx).len());
    assert_eq!(count(cx), 120 + ARCHIVED);

    // Words: an order's number.
    cx.update(|window, cx| search.update(cx, |s, cx| s.focus_field(window, cx)));
    cx.simulate_input("1050");
    settle(cx);
    orders.read_with(cx, |page, cx| {
        let numbers: Vec<u32> = page.rows(cx).iter().map(|r| r.number).collect();
        assert_eq!(numbers, [1050]);
    });

    // Words that match nothing: an empty table.
    cx.simulate_input("9");
    settle(cx);
    assert_eq!(count(cx), 0);

    // Clear, then the Late filter: only late orders, every one of them.
    cx.update(|window, cx| search.update(cx, |s, cx| s.clear(window, cx)));
    settle(cx);
    assert_eq!(count(cx), 120 + ARCHIVED);
    cx.update(|_, cx| search.update(cx, |s, cx| s.toggle(3, &FacetChoice::Flag(true), cx)));
    settle(cx);
    orders.read_with(cx, |page, cx| {
        let rows = page.rows(cx);
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r.late), "only late orders");
    });
}

#[gpui::test]
fn leaving_the_profile_with_changes_asks_first(cx: &mut TestAppContext) {
    let (root, cx) = open_with_layers(cx, Simulate::instant());
    let profile_route = Route::Settings(SettingsPage::Profile);
    show(&profile_route, cx);
    let page = root.read_with(cx, |root, _| root.profile().expect("profile built"));
    let form = page.read_with(cx, |page, _| page.form().expect("the form is made"));
    let field = form.read_with(cx, |form, _| form.field("name"));
    cx.update(|window, cx| field.update(cx, |f, cx| f.enter("Workbench Joinery", window, cx)));
    settle(cx);
    assert_eq!(form.read_with(cx, |form, cx| form.changes(cx)), 1);

    // Leaving asks; Keep editing stays, with the change.
    show(&Route::Overview, cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    root.read_with(cx, |root, _| assert_eq!(root.route(), &profile_route));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    root.read_with(cx, |root, _| assert_eq!(root.route(), &profile_route));
    assert_eq!(form.read_with(cx, |form, cx| form.changes(cx)), 1);

    // Discard changes leaves, the change gone.
    show(&Route::Overview, cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    cx.simulate_keystrokes("tab enter");
    settle(cx);
    root.read_with(cx, |root, _| assert_eq!(root.route(), &Route::Overview));
    assert_eq!(form.read_with(cx, |form, cx| form.changes(cx)), 0);

    // Without changes, no question.
    show(&profile_route, cx);
    show(&Route::Overview, cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    root.read_with(cx, |root, _| assert_eq!(root.route(), &Route::Overview));
}

#[gpui::test]
fn a_new_order_saves_through_the_backend(cx: &mut TestAppContext) {
    let (root, cx) = open_with_layers(cx, Simulate::instant());
    show(
        &Route::Orders {
            filter: OrderFilter::Open,
            open: None,
        },
        cx,
    );
    let orders_now = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| crate::backend::backend(cx).index().orders.len())
    };
    let before = orders_now(cx);
    let sheet = cx.update(|window, cx| new_order::open(Some(17), window, cx));
    settle(cx);
    let form = sheet.read_with(cx, |sheet, _| sheet.form());
    let product = form.read_with(cx, |form, _| form.field("product-1"));
    cx.update(|window, cx| {
        product.update(cx, |f, cx| {
            f.set_value(&Value::Choice(Some("1".into())), window, cx)
        })
    });

    // The backend refuses once: the form says so and nothing is taken.
    // Switched on the backend: views do not reload and use it up first.
    cx.update(|_, cx| {
        let backend = crate::backend::backend(cx);
        let mut switches = backend.simulate();
        switches.fail_next = true;
        backend.set_simulate(switches);
    });
    cx.update(|window, cx| form.update(cx, |form, cx| form.save(window, cx)));
    settle(cx);
    assert!(matches!(
        form.read_with(cx, |form, _| form.status().clone()),
        FormStatus::Failed(_)
    ));
    assert_eq!(orders_now(cx), before);

    // Then it takes it: the order is stored and opens.
    cx.update(|window, cx| form.update(cx, |form, cx| form.save(window, cx)));
    settle(cx);
    assert_eq!(orders_now(cx), before + 1);
    let (number, customer, _) =
        cx.update(|_, cx| crate::backend::backend(cx).index().orders[0].clone());
    assert_eq!(number, 1121);
    assert!(!customer.is_empty());
    root.read_with(cx, |root, _| {
        assert_eq!(
            root.route(),
            &Route::Orders {
                filter: OrderFilter::Open,
                open: Some(1121)
            }
        );
    });
}

#[gpui::test]
fn the_palette_finds_an_order_and_a_customer(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Simulate::instant());
    cx.update(|_, cx| {
        let found = rank(palette_items("1050", cx), "1050", &[]);
        assert_eq!(found[0].label().as_ref(), "Order 1050");
        assert_eq!(found[0].kind().as_ref(), "Order");
        let found = rank(palette_items("nadia", cx), "nadia", &[]);
        assert_eq!(found[0].label().as_ref(), "Nadia Okafor");
        assert_eq!(found[0].kind().as_ref(), "Customer");
        // With nothing typed: pages and actions, not every record.
        let idle = palette_items("", cx);
        assert!(idle.iter().any(|i| i.label().as_ref() == "Overview"));
        assert!(idle.iter().any(|i| i.label().as_ref() == "New order"));
        assert!(idle.iter().all(|i| i.kind().as_ref() != "Order"));
    });
}

#[gpui::test]
fn customer_notes_save_as_you_go(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    show(&Route::Customers(Some((NEWCOMER, CustomerView::Notes))), cx);
    let page = root.read_with(cx, |root, _| root.customers().unwrap());
    let form = page.read_with(cx, |page, _| page.notes().expect("the notes form"));
    let field = form.read_with(cx, |form, _| form.field("notes"));
    cx.update(|window, cx| field.update(cx, |f, cx| f.enter("Collects on Saturdays.", window, cx)));
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    let stored = std::rc::Rc::new(std::cell::RefCell::new(None));
    let into = stored.clone();
    cx.update(|_, cx| {
        let request = crate::backend::backend(cx).customer(NEWCOMER);
        cx.spawn(async move |_| *into.borrow_mut() = Some(request.await))
            .detach();
    });
    settle(cx);
    let record = stored.borrow_mut().take().expect("answered").unwrap();
    assert_eq!(record.row.customer.notes, "Collects on Saturdays.");
}

#[gpui::test]
fn page_shortcuts_go_to_their_pages(cx: &mut TestAppContext) {
    let (root, cx) = open_with_layers(cx, Simulate::instant());
    settle(cx);
    let route = |cx: &mut VisualTestContext| root.read_with(cx, |root, _| root.route().clone());
    cx.simulate_keystrokes("ctrl-3");
    settle(cx);
    assert_eq!(route(cx), Route::Materials(MaterialsView::Table));
    cx.simulate_keystrokes("ctrl-2");
    settle(cx);
    assert_eq!(
        route(cx),
        Route::Orders {
            filter: OrderFilter::All,
            open: None
        }
    );
    cx.simulate_keystrokes("ctrl-,");
    settle(cx);
    assert_eq!(route(cx), Route::Settings(SettingsPage::Profile));
    cx.simulate_keystrokes("ctrl-1");
    settle(cx);
    assert_eq!(route(cx), Route::Overview);
}

/// Wait for a backend request's answer.
fn answer<T: 'static>(
    request: impl std::future::Future<Output = crate::backend::Result<T>> + 'static,
    cx: &mut VisualTestContext,
) -> T {
    let slot = Rc::new(RefCell::new(None));
    let into = slot.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |_| *into.borrow_mut() = Some(request.await))
            .detach();
    });
    settle(cx);
    let answer = slot.borrow_mut().take().expect("answered");
    answer.expect("the backend answered")
}

#[gpui::test]
fn switching_the_language_rewords_the_app(cx: &mut TestAppContext) {
    use veelume_kit::l10n::Locale;

    use crate::app::{Language, set_language};

    let (root, cx) = open(cx, Simulate::instant());
    show(
        &Route::Orders {
            filter: OrderFilter::Open,
            open: Some(1110),
        },
        cx,
    );
    let orders = root.read_with(cx, |root, _| root.orders().unwrap());
    let labels = |cx: &mut VisualTestContext| orders.read_with(cx, |p, cx| p.column_labels(cx));
    assert_eq!(labels(cx)[0], "Order");
    root.read_with(cx, |root, cx| {
        assert_eq!(root.crumb_labels(cx), ["Orders", "Open", "Order 1110"])
    });

    cx.update(|_, cx| set_language(Language::Fixed(Locale::DE), cx));
    settle(cx);
    assert_eq!(labels(cx)[0], "Auftrag");
    assert_eq!(labels(cx)[1], "Kunde");
    root.read_with(cx, |root, cx| {
        assert_eq!(root.crumb_labels(cx), ["Aufträge", "Offen", "Auftrag 1110"])
    });
    let search = orders.read_with(cx, |p, _| p.search().expect("drawn"));
    let placeholder = search.read_with(cx, |s, _| s.facets().placeholder().to_string());
    assert_eq!(placeholder, "Aufträge nach Nummer oder Kunde suchen");
    cx.update(|_, cx| {
        let idle = palette_items("", cx);
        assert!(idle.iter().any(|i| i.label().as_ref() == "Neuer Auftrag"));
    });

    // And back: the words follow again.
    cx.update(|_, cx| set_language(Language::Fixed(Locale::EN), cx));
    settle(cx);
    assert_eq!(labels(cx)[0], "Order");
}

#[gpui::test]
fn a_price_set_by_hand_saves_and_resets_to_the_calculation(cx: &mut TestAppContext) {
    use crate::pages::settings::price_id;

    let (root, cx) = open_with_layers(cx, Simulate::instant());
    show(&Route::Settings(SettingsPage::Pricing), cx);
    let page = root.read_with(cx, |root, _| root.pricing().unwrap());
    let (form, product) = page.read_with(cx, |p, _| {
        (p.form().expect("the form"), p.first_product().unwrap())
    });
    let field = form.read_with(cx, |form, _| form.field(&price_id(product)));
    assert!(field.read_with(cx, |f, _| f.uses_calculated()));
    let stored = |cx: &mut VisualTestContext| {
        let request = cx.update(|_, cx| crate::backend::backend(cx).pricing());
        let pricing = answer(request, cx);
        pricing
            .products
            .iter()
            .find(|(p, _)| p.id == product)
            .and_then(|(p, _)| p.price)
    };
    assert_eq!(stored(cx), None, "the seed follows the calculation");

    // Edit, a price, then leave the row: it is the user's, and stored as such.
    cx.update(|window, cx| field.update(cx, |f, cx| f.begin_edit(window, cx)));
    settle(cx);
    cx.update(|window, cx| field.update(cx, |f, cx| f.enter("1450", window, cx)));
    cx.update(|window, cx| cx.focus_handle().focus(window, cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(field.read_with(cx, |f, _| f.is_overridden()));
    assert_eq!(stored(cx), Some(145_000));

    // Its reset follows the calculation again, and stores no price of its own.
    cx.update(|window, cx| field.update(cx, |f, cx| f.use_calculated(window, cx)));
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(field.read_with(cx, |f, _| f.uses_calculated()));
    assert_eq!(stored(cx), None);
}

#[gpui::test]
fn a_supplier_renamed_in_place_saves_through_the_backend(cx: &mut TestAppContext) {
    let (root, cx) = open_with_layers(cx, Simulate::instant());
    show(&Route::Suppliers(Some(1)), cx);
    let page = root.read_with(cx, |root, _| root.suppliers().unwrap());
    let editor = page.read_with(cx, |p, _| p.open_name_editor().expect("drawn"));
    cx.update(|window, cx| page.update(cx, |p, cx| p.rename(window, cx)));
    settle(cx);
    assert!(editor.read_with(cx, |e, _| e.is_editing()));
    cx.simulate_input("Holzhandel Brandt");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(!editor.read_with(cx, |e, _| e.is_editing()));
    let request = cx.update(|_, cx| crate::backend::backend(cx).suppliers());
    let suppliers = answer(request, cx);
    let renamed = suppliers.iter().find(|s| s.id == 1).unwrap();
    assert_eq!(renamed.name, "Holzhandel Brandt");
    root.read_with(cx, |root, cx| {
        assert_eq!(root.crumb_labels(cx)[1], "Holzhandel Brandt")
    });
}

#[gpui::test]
fn an_accounting_sync_reports_progress_then_its_failure(cx: &mut TestAppContext) {
    use veelume_kit::notify::{self, Phase};

    let (_, cx) = open_with_layers(cx, Simulate::instant());
    settle(cx);
    cx.update(|_, cx| crate::jobs::run_sync(cx));
    cx.executor()
        .advance_clock(crate::backend::INVOICE_TIME * 2);
    settle(cx);
    let running = cx.update(|_, cx| notify::activities(cx));
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].title.as_ref(), "Sync with the accounting system");
    let Phase::Running {
        progress: Some((done, total)),
        ..
    } = running[0].phase.clone()
    else {
        panic!("a sync shows its progress: {:?}", running[0].phase);
    };
    assert!(done >= 1 && done < total, "{done} of {total}");

    // The next invoice fails: the activity ends and the log has the error, with
    // Try again.
    cx.update(|_, cx| {
        let backend = crate::backend::backend(cx);
        let mut switches = backend.simulate();
        switches.fail_next = true;
        backend.set_simulate(switches);
    });
    cx.executor()
        .advance_clock(crate::backend::INVOICE_TIME * 3);
    settle(cx);
    assert!(cx.update(|_, cx| notify::activities(cx)).is_empty());
    let entries = cx.update(|_, cx| notify::entries(cx));
    let failure = &entries[0].notification;
    assert_eq!(failure.level(), notify::Level::Error);
    assert_eq!(failure.title().as_ref(), "Sync failed");
    assert_eq!(
        failure.action_label().map(|l| l.to_string()),
        Some("Try again".into())
    );
}

#[test]
fn the_catalogue_is_complete() {
    let problems = veelume_kit::l10n::Catalogue::of::<crate::Text>().problems();
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Ctrl+F after a page was picked in the sidebar (focus stays there, outside the
/// page): the cursor lands in that page's search all the same.
#[gpui::test]
fn ctrl_f_reaches_the_search_from_the_sidebar(cx: &mut TestAppContext) {
    let (root, cx) = open(cx, Simulate::instant());
    cx.simulate_resize(size(px(1280.), px(800.)));
    settle(cx);
    let nav = cx
        .debug_bounds("nav-row-suppliers")
        .expect("Suppliers in the sidebar");
    cx.simulate_click(nav.center(), gpui::Modifiers::none());
    settle(cx);
    root.read_with(cx, |root, _| {
        assert_eq!(root.route(), &Route::Suppliers(None))
    });
    cx.simulate_keystrokes("ctrl-f");
    settle(cx);
    let search = root
        .read_with(cx, |root, cx| {
            root.suppliers().and_then(|p| p.read(cx).search_entity())
        })
        .expect("the suppliers' search");
    cx.update(|window, cx| {
        assert!(
            search.read(cx).focus_handle(cx).is_focused(window),
            "the cursor is in the search"
        );
    });
}
