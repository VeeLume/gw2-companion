//! The app's keyboard: its shortcuts in the kit's registry (which lists them on the
//! Keyboard shortcuts page and offers them in the palette), and what the command
//! palette finds besides them: the pages, the records, and a few actions.

use veelume_kit::gpui::{App, actions};
use veelume_kit::keyboard::{
    self, ACTION, GENERAL, PaletteItem, Shortcut, add_palette_source, on_window_action,
    recent_items, set_shortcuts_opener,
};
use veelume_kit::parts::search::{FocusSearch, SCOPE};

use crate::app::{navigate, open_material, with_orders};
use crate::backend::{OrderFilter, backend, changed};
use crate::pages::{new_order, orders, settings};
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

/// The group of the shortcuts that go to a page.
const GO_TO: &str = "Go to";

/// The group of the orders' shortcuts.
const ORDERS: &str = "Orders";

/// Register the shortcuts and the palette's sources. Once per app, before a window.
pub fn init(cx: &mut App) {
    keyboard::bind(
        [
            Shortcut::new(NewOrder, "n", "New order")
                .group(ORDERS)
                .context(format!("{} && !Input", orders::CONTEXT))
                .description("Take an order for a customer, in a sheet beside the list."),
            Shortcut::new(DeleteOrder, "delete", "Delete the order")
                .group(ORDERS)
                .context(format!("{} && !Input", orders::TABLE_CONTEXT))
                .description(
                    "Delete the order selected in the table; Undo brings it back for a while.",
                )
                .palette(false),
            Shortcut::new(FocusSearch, "ctrl-f", "Search this page")
                .group(GENERAL)
                .context(SCOPE)
                .description("Put the cursor in the search of Orders, Customers or Suppliers.")
                .palette(false),
            Shortcut::new(Refresh, "f5", "Refresh")
                .group(GENERAL)
                .description("Load every page's data again."),
            // The palette lists the pages themselves.
            Shortcut::new(GoToOverview, "ctrl-1", "Go to the overview")
                .group(GO_TO)
                .palette(false),
            Shortcut::new(GoToOrders, "ctrl-2", "Go to the orders")
                .group(GO_TO)
                .palette(false),
            Shortcut::new(GoToMaterials, "ctrl-3", "Go to the materials")
                .group(GO_TO)
                .palette(false),
            Shortcut::new(GoToCustomers, "ctrl-4", "Go to the customers")
                .group(GO_TO)
                .palette(false),
            Shortcut::new(GoToSuppliers, "ctrl-5", "Go to the suppliers")
                .group(GO_TO)
                .palette(false),
            Shortcut::new(OpenSettings, "ctrl-,", "Open the settings")
                .group(GO_TO)
                .palette(false),
        ],
        cx,
    );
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
    let mut items = pages();
    items.extend(actions());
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

fn pages() -> Vec<PaletteItem> {
    let mut pages = vec![PaletteItem::page(
        "overview",
        "Overview",
        go(Route::Overview),
    )];
    pages.extend(
        [OrderFilter::All]
            .into_iter()
            .chain(ORDER_SUB_PAGES)
            .map(|filter| {
                let route = Route::Orders { filter, open: None };
                let label = match filter {
                    OrderFilter::All => "Orders".to_owned(),
                    other => format!("{} orders", other.label()),
                };
                PaletteItem::page(route.path(), label, go(route)).keywords(["orders"])
            }),
    );
    pages.extend([
        PaletteItem::page(
            "materials",
            "Materials",
            go(Route::Materials(MaterialsView::Table)),
        )
        .keywords(["stock"]),
        PaletteItem::page(
            "materials/tiles",
            "Shelves",
            go(Route::Materials(MaterialsView::Tiles)),
        )
        .detail("Materials")
        .keywords(["stock", "categories"]),
        PaletteItem::page("customers", "Customers", go(Route::Customers(None))),
        PaletteItem::page("suppliers", "Suppliers", go(Route::Suppliers(None))),
    ]);
    pages.extend(SettingsPage::all().into_iter().map(|page| {
        PaletteItem::page(
            Route::Settings(page).path(),
            settings::label(page),
            go(Route::Settings(page)),
        )
        .detail("Settings")
        .keywords(["settings"])
    }));
    pages
}

/// Actions without a shortcut of their own.
fn actions() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(ACTION, "action:late", "Show late orders", |_, cx| {
            orders::show_late(cx)
        })
        .detail("Orders past their due date and not delivered."),
        PaletteItem::new(
            ACTION,
            "action:delete-stale",
            "Delete delivered orders older than a year",
            |window, cx| with_orders(window, cx, |page, window, cx| page.delete_stale(window, cx)),
        )
        .detail("Asks first, naming how many."),
    ]
}

/// The records the app's index holds: orders, customers, suppliers, materials.
fn records(cx: &App) -> Vec<PaletteItem> {
    let index = backend(cx).index();
    let mut items = Vec::new();
    items.extend(index.orders.into_iter().map(|(number, customer, status)| {
        PaletteItem::new(
            "Order",
            format!("order:{number}"),
            format!("Order {number}"),
            go(Route::Orders {
                filter: OrderFilter::All,
                open: Some(number),
            }),
        )
        .detail(customer.clone())
        .keywords([customer, status.label().to_owned()])
    }));
    items.extend(index.customers.into_iter().map(|(id, name, town)| {
        PaletteItem::new(
            "Customer",
            format!("customer:{id}"),
            name,
            go(Route::Customers(Some((id, CustomerView::Overview)))),
        )
        .detail(town)
    }));
    items.extend(index.suppliers.into_iter().map(|(id, name, town)| {
        PaletteItem::new(
            "Supplier",
            format!("supplier:{id}"),
            name,
            go(Route::Suppliers(Some(id))),
        )
        .detail(town)
    }));
    items.extend(index.materials.into_iter().map(|(id, name, category)| {
        PaletteItem::new("Material", format!("material:{id}"), name, move |_, cx| {
            open_material(id, cx)
        })
        .detail(category.name())
    }));
    items
}
