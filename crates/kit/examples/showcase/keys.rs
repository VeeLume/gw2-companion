//! The app's keyboard: its shortcuts in the kit's registry (which lists them on the
//! Keyboard shortcuts page and offers them in the palette), and what the command
//! palette finds besides them: the pages, the records, and a few actions.

use veelume_kit::gpui::{App, actions};
use veelume_kit::keyboard::{
    self, ACTION, GENERAL, PaletteItem, Shortcut, add_palette_source, on_window_action,
    recent_items, set_shortcuts_opener,
};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::parts::search::{FocusSearch, SCOPE};

use crate::app::{navigate, open_material, with_orders};
use crate::backend::{OrderFilter, backend, changed};
use crate::pages::{new_order, order_name, orders, settings};
use crate::route::{CustomerView, MaterialsView, ORDER_SUB_PAGES, Route, SettingsPage};

actions!(
    workbench,
    [
        /// Take a new order (N on the orders page).
        NewOrder,
        /// Delete the order selected in the table (Delete).
        DeleteOrder,
        /// Load every page's data again (F5).
        Refresh,
        /// Go to the overview (Ctrl+1).
        GoToOverview,
        /// Go to the orders (Ctrl+2).
        GoToOrders,
        /// Go to the materials (Ctrl+3).
        GoToMaterials,
        /// Go to the customers (Ctrl+4).
        GoToCustomers,
        /// Go to the suppliers (Ctrl+5).
        GoToSuppliers,
        /// Open the settings (Ctrl+,).
        OpenSettings,
    ]
);

/// The app's shortcuts, in `t`'s words.
fn shortcuts(t: Texts) -> Vec<Shortcut> {
    let go_to = tr!(t, "keys-group-go-to");
    let orders = tr!(t, "keys-group-orders");
    vec![
        Shortcut::new(NewOrder, "n", tr!(t, "keys-new-order"))
            .group(orders.clone())
            .context(format!("{} && !Input", orders::CONTEXT))
            .description(tr!(t, "keys-new-order-description")),
        Shortcut::new(DeleteOrder, "delete", tr!(t, "keys-delete-order"))
            .group(orders)
            .context(format!("{} && !Input", orders::TABLE_CONTEXT))
            .description(tr!(t, "keys-delete-order-description"))
            .palette(false),
        Shortcut::new(FocusSearch, "ctrl-f", tr!(t, "keys-search"))
            .group(GENERAL)
            .context(SCOPE)
            .description(tr!(t, "keys-search-description"))
            .palette(false),
        Shortcut::new(Refresh, "f5", tr!(t, "keys-refresh"))
            .group(GENERAL)
            .description(tr!(t, "keys-refresh-description")),
        // The palette lists the pages themselves.
        Shortcut::new(GoToOverview, "ctrl-1", tr!(t, "keys-go-overview"))
            .group(go_to.clone())
            .palette(false),
        Shortcut::new(GoToOrders, "ctrl-2", tr!(t, "keys-go-orders"))
            .group(go_to.clone())
            .palette(false),
        Shortcut::new(GoToMaterials, "ctrl-3", tr!(t, "keys-go-materials"))
            .group(go_to.clone())
            .palette(false),
        Shortcut::new(GoToCustomers, "ctrl-4", tr!(t, "keys-go-customers"))
            .group(go_to.clone())
            .palette(false),
        Shortcut::new(GoToSuppliers, "ctrl-5", tr!(t, "keys-go-suppliers"))
            .group(go_to.clone())
            .palette(false),
        Shortcut::new(OpenSettings, "ctrl-,", tr!(t, "keys-open-settings"))
            .group(go_to)
            .palette(false),
    ]
}

/// Register the shortcuts and the palette's sources. Once per app, before a window.
pub fn init(cx: &mut App) {
    keyboard::bind(shortcuts(Texts::of(cx)), cx);
    // Their words follow the language.
    l10n::observe_app(cx, |cx| {
        for words in shortcuts(Texts::of(cx)) {
            keyboard::reword(words, cx);
        }
    })
    .detach();
    on_window_action::<GoToOverview>(go(Route::Overview), cx);
    on_window_action::<GoToOrders>(
        go(Route::Orders {
            filter: OrderFilter::All,
            open: None,
        }),
        cx,
    );
    on_window_action::<GoToMaterials>(go(Route::Materials(MaterialsView::Table)), cx);
    on_window_action::<GoToCustomers>(go(Route::Customers(None)), cx);
    on_window_action::<GoToSuppliers>(go(Route::Suppliers(None)), cx);
    on_window_action::<OpenSettings>(go(Route::Settings(SettingsPage::Profile)), cx);
    // Wherever focus is: the palette runs these where no page handles them.
    on_window_action::<NewOrder>(
        |window, cx| {
            new_order::open(None, window, cx);
        },
        cx,
    );
    on_window_action::<Refresh>(|_, cx| changed(cx), cx);
    // Ctrl+/ opens the shortcuts among the settings, not in a sheet.
    set_shortcuts_opener(
        |_, cx| navigate(Route::Settings(SettingsPage::Shortcuts), cx),
        cx,
    );
    add_palette_source(palette, cx);
}

/// What the palette offers for `query`: the pages and actions always; the records
/// once something is typed, or when used lately.
fn palette(query: &str, cx: &App) -> Vec<PaletteItem> {
    let t = Texts::of(cx);
    let mut items = pages(t);
    items.extend(actions(t));
    let recent = recent_items(cx);
    let typing = !query.trim().is_empty();
    items.extend(
        records(cx)
            .into_iter()
            .filter(|item| typing || recent.contains(item.id())),
    );
    items
}

fn go(route: Route) -> impl Fn(&mut veelume_kit::gpui::Window, &mut App) + 'static {
    move |_, cx| navigate(route.clone(), cx)
}

fn pages(t: Texts) -> Vec<PaletteItem> {
    let mut pages = vec![PaletteItem::page(
        "overview",
        tr!(t, "nav-overview"),
        go(Route::Overview),
    )];
    pages.extend(
        [OrderFilter::All]
            .into_iter()
            .chain(ORDER_SUB_PAGES)
            .map(|filter| {
                let route = Route::Orders { filter, open: None };
                let label = tr!(t, "palette-orders", filter = filter.id());
                PaletteItem::page(route.path(), label, go(route))
                    .keywords([tr!(t, "palette-orders-keyword")])
            }),
    );
    pages.extend([
        PaletteItem::page(
            "materials",
            tr!(t, "nav-materials"),
            go(Route::Materials(MaterialsView::Table)),
        )
        .keywords([tr!(t, "palette-stock-keyword")]),
        PaletteItem::page(
            "materials/tiles",
            tr!(t, "materials-shelves"),
            go(Route::Materials(MaterialsView::Tiles)),
        )
        .detail(tr!(t, "nav-materials"))
        .keywords([
            tr!(t, "palette-stock-keyword"),
            tr!(t, "palette-categories-keyword"),
        ]),
        PaletteItem::page(
            "customers",
            tr!(t, "nav-customers"),
            go(Route::Customers(None)),
        ),
        PaletteItem::page(
            "suppliers",
            tr!(t, "nav-suppliers"),
            go(Route::Suppliers(None)),
        ),
    ]);
    pages.extend(SettingsPage::all().into_iter().map(|page| {
        PaletteItem::page(
            Route::Settings(page).path(),
            settings::label(page, t),
            go(Route::Settings(page)),
        )
        .detail(tr!(t, "nav-settings"))
        .keywords([tr!(t, "nav-settings")])
    }));
    pages
}

/// Actions without a shortcut of their own.
fn actions(t: Texts) -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(ACTION, "action:late", tr!(t, "palette-late"), |_, cx| {
            orders::show_late(cx)
        })
        .detail(tr!(t, "palette-late-detail")),
        PaletteItem::new(
            ACTION,
            "action:delete-stale",
            tr!(t, "palette-delete-stale"),
            |window, cx| with_orders(window, cx, |page, window, cx| page.delete_stale(window, cx)),
        )
        .detail(tr!(t, "palette-delete-stale-detail")),
    ]
}

/// The records the app's index holds: orders, customers, suppliers, materials.
fn records(cx: &App) -> Vec<PaletteItem> {
    let t = Texts::of(cx);
    let index = backend(cx).index();
    let mut items = Vec::new();
    let (order, customer_kind, supplier_kind, material_kind) = (
        tr!(t, "kind-order"),
        tr!(t, "kind-customer"),
        tr!(t, "kind-supplier"),
        tr!(t, "kind-material"),
    );
    items.extend(index.orders.into_iter().map(|(number, customer, status)| {
        PaletteItem::new(
            order.clone(),
            format!("order:{number}"),
            order_name(number, t),
            go(Route::Orders {
                filter: OrderFilter::All,
                open: Some(number),
            }),
        )
        .detail(customer.clone())
        .keywords([customer, status.label(t)])
    }));
    items.extend(index.customers.into_iter().map(|(id, name, town)| {
        PaletteItem::new(
            customer_kind.clone(),
            format!("customer:{id}"),
            name,
            go(Route::Customers(Some((id, CustomerView::Overview)))),
        )
        .detail(town)
    }));
    items.extend(index.suppliers.into_iter().map(|(id, name, town)| {
        PaletteItem::new(
            supplier_kind.clone(),
            format!("supplier:{id}"),
            name,
            go(Route::Suppliers(Some(id))),
        )
        .detail(town)
    }));
    items.extend(index.materials.into_iter().map(|(id, name, category)| {
        PaletteItem::new(
            material_kind.clone(),
            format!("material:{id}"),
            name,
            move |_, cx| open_material(id, cx),
        )
        .detail(category.name(t))
    }));
    items
}
