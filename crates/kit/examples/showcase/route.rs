//! Where the app is: a page, its sub page, and the record open on it. `--page` takes
//! the same paths [`Route::path`] writes.

use crate::backend::OrderFilter;
use crate::model::{CustomerId, OrderNumber, SupplierId};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Overview,
    /// The orders list on a sub page, with an order open in the detail pane.
    Orders {
        filter: OrderFilter,
        open: Option<OrderNumber>,
    },
    Materials(MaterialsView),
    /// The customer list, or one customer's record on one of its views.
    Customers(Option<(CustomerId, CustomerView)>),
    /// The supplier list, with a supplier open in the detail pane.
    Suppliers(Option<SupplierId>),
    Settings(SettingsPage),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MaterialsView {
    /// Every material, stock editable.
    #[default]
    Table,
    /// One tile per category.
    Tiles,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CustomerView {
    #[default]
    Overview,
    Orders,
    Notes,
}

impl CustomerView {
    pub const ALL: [CustomerView; 3] = [
        CustomerView::Overview,
        CustomerView::Orders,
        CustomerView::Notes,
    ];

    /// The view's id, in a route and in the catalogue.
    pub fn id(self) -> &'static str {
        match self {
            CustomerView::Overview => "overview",
            CustomerView::Orders => "orders",
            CustomerView::Notes => "notes",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    #[default]
    Profile,
    Pricing,
    Shortcuts,
    Appearance,
    /// The backend's switches: debug builds only.
    Simulate,
}

impl SettingsPage {
    pub fn id(self) -> &'static str {
        match self {
            SettingsPage::Profile => "profile",
            SettingsPage::Pricing => "pricing",
            SettingsPage::Shortcuts => "shortcuts",
            SettingsPage::Appearance => "appearance",
            SettingsPage::Simulate => "simulate",
        }
    }

    /// The pages this build offers, in the order the list shows them.
    pub fn all() -> Vec<SettingsPage> {
        let mut pages = vec![
            SettingsPage::Profile,
            SettingsPage::Pricing,
            SettingsPage::Shortcuts,
            SettingsPage::Appearance,
        ];
        if cfg!(debug_assertions) {
            pages.push(SettingsPage::Simulate);
        }
        pages
    }

    pub fn parse(id: &str) -> Option<SettingsPage> {
        SettingsPage::all().into_iter().find(|p| p.id() == id)
    }
}

/// The top-level pages, as the sidebar lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Overview,
    Orders,
    Materials,
    Customers,
    Suppliers,
    Settings,
}

impl Section {
    /// The route the navigation opens.
    pub fn route(self) -> Route {
        match self {
            Section::Overview => Route::Overview,
            Section::Orders => Route::Orders {
                filter: OrderFilter::Open,
                open: None,
            },
            Section::Materials => Route::Materials(MaterialsView::Table),
            Section::Customers => Route::Customers(None),
            Section::Suppliers => Route::Suppliers(None),
            Section::Settings => Route::Settings(SettingsPage::Profile),
        }
    }
}

impl Route {
    pub fn section(&self) -> Section {
        match self {
            Route::Overview => Section::Overview,
            Route::Orders { .. } => Section::Orders,
            Route::Materials(_) => Section::Materials,
            Route::Customers(_) => Section::Customers,
            Route::Suppliers(_) => Section::Suppliers,
            Route::Settings(_) => Section::Settings,
        }
    }

    /// `overview`, `orders[/open|ready|delivered|all][/<number>]`,
    /// `materials[/stock|tiles]`, `customers[/<id>[/overview|orders|notes]]`,
    /// `suppliers[/<id>]`, `settings[/<page>]`.
    pub fn parse(path: &str) -> Option<Route> {
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        Some(match parts.as_slice() {
            ["overview"] | [""] => Route::Overview,
            ["orders", rest @ ..] => {
                let (filter, rest) = match rest.first().and_then(|f| filter(f)) {
                    Some(filter) => (filter, &rest[1..]),
                    None if rest.is_empty() => (OrderFilter::Open, rest),
                    None => (OrderFilter::All, rest),
                };
                let open = match rest {
                    [] => None,
                    [number] => Some(number.parse().ok()?),
                    _ => return None,
                };
                Route::Orders { filter, open }
            }
            // Materials alone opens its first view, Stock.
            ["materials"] | ["materials", "stock"] => Route::Materials(MaterialsView::Table),
            ["materials", "tiles"] => Route::Materials(MaterialsView::Tiles),
            ["customers"] => Route::Customers(None),
            ["customers", id, rest @ ..] => {
                let view = match rest {
                    [] | ["overview"] => CustomerView::Overview,
                    ["orders"] => CustomerView::Orders,
                    ["notes"] => CustomerView::Notes,
                    _ => return None,
                };
                Route::Customers(Some((id.parse().ok()?, view)))
            }
            ["suppliers"] => Route::Suppliers(None),
            ["suppliers", id] => Route::Suppliers(Some(id.parse().ok()?)),
            ["settings"] => Route::Settings(SettingsPage::default()),
            ["settings", page] => Route::Settings(SettingsPage::parse(page)?),
            _ => return None,
        })
    }

    /// The route as `--page` takes it.
    pub fn path(&self) -> String {
        match self {
            Route::Overview => "overview".into(),
            Route::Orders { filter, open } => {
                let filter = match filter {
                    OrderFilter::All => "all",
                    OrderFilter::Open => "open",
                    OrderFilter::Ready => "ready",
                    OrderFilter::Delivered => "delivered",
                };
                match open {
                    Some(n) => format!("orders/{filter}/{n}"),
                    None => format!("orders/{filter}"),
                }
            }
            Route::Materials(MaterialsView::Table) => "materials/stock".into(),
            Route::Materials(MaterialsView::Tiles) => "materials/tiles".into(),
            Route::Customers(None) => "customers".into(),
            Route::Customers(Some((id, view))) => {
                let view = match view {
                    CustomerView::Overview => "overview",
                    CustomerView::Orders => "orders",
                    CustomerView::Notes => "notes",
                };
                format!("customers/{id}/{view}")
            }
            Route::Suppliers(None) => "suppliers".into(),
            Route::Suppliers(Some(id)) => format!("suppliers/{id}"),
            Route::Settings(page) => format!("settings/{}", page.id()),
        }
    }
}

impl Route {
    /// The navigation item this route is under: the sub page for orders, the page
    /// otherwise. Navigation ids are the paths their items open.
    pub fn nav_id(&self) -> String {
        match self {
            Route::Orders { filter, .. } => Route::Orders {
                filter: *filter,
                open: None,
            }
            .path(),
            // Each view is a sub page of its own; Materials itself is their parent.
            Route::Materials(_) => self.path(),
            other => other.section().route().nav_root(),
        }
    }

    /// A section's own route as its navigation id: its path without sub parts.
    fn nav_root(&self) -> String {
        match self {
            Route::Settings(_) => "settings".into(),
            other => other.path(),
        }
    }
}

/// The orders' sub pages, as the sidebar nests them under Orders (which is all of
/// them).
pub const ORDER_SUB_PAGES: [OrderFilter; 3] = [
    OrderFilter::Open,
    OrderFilter::Ready,
    OrderFilter::Delivered,
];

impl OrderFilter {
    /// The sub page's name.
    pub fn label(self, t: veelume_kit::l10n::Texts) -> String {
        match self {
            OrderFilter::All => tr!(t, "orders-all"),
            OrderFilter::Open => tr!(t, "orders-open"),
            OrderFilter::Ready => tr!(t, "orders-ready"),
            OrderFilter::Delivered => tr!(t, "orders-delivered"),
        }
    }

    /// The id `--page` takes and messages select on.
    pub fn id(self) -> &'static str {
        match self {
            OrderFilter::All => "all",
            OrderFilter::Open => "open",
            OrderFilter::Ready => "ready",
            OrderFilter::Delivered => "delivered",
        }
    }
}

fn filter(text: &str) -> Option<OrderFilter> {
    match text {
        "all" => Some(OrderFilter::All),
        "open" => Some(OrderFilter::Open),
        "ready" => Some(OrderFilter::Ready),
        "delivered" => Some(OrderFilter::Delivered),
        _ => None,
    }
}

/// Every page once: each section, sub page and record view. Tests render them all.
#[cfg(test)]
pub fn every_page() -> Vec<Route> {
    let mut routes = vec![
        Route::Overview,
        Route::Orders {
            filter: OrderFilter::All,
            open: None,
        },
        Route::Orders {
            filter: OrderFilter::Open,
            open: None,
        },
        Route::Orders {
            filter: OrderFilter::Ready,
            open: None,
        },
        Route::Orders {
            filter: OrderFilter::Delivered,
            open: None,
        },
        Route::Orders {
            filter: OrderFilter::All,
            open: Some(1050),
        },
        Route::Materials(MaterialsView::Table),
        Route::Materials(MaterialsView::Tiles),
        Route::Customers(None),
        Route::Customers(Some((17, CustomerView::Overview))),
        Route::Customers(Some((17, CustomerView::Orders))),
        Route::Customers(Some((17, CustomerView::Notes))),
        Route::Suppliers(None),
        Route::Suppliers(Some(3)),
    ];
    routes.extend(SettingsPage::all().into_iter().map(Route::Settings));
    routes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip() {
        for route in every_page() {
            assert_eq!(
                Route::parse(&route.path()),
                Some(route.clone()),
                "{route:?}"
            );
        }
    }

    /// Each Materials view is its own sub page in the sidebar, apart from its parent:
    /// the selected item follows the view, and Materials alone opens Stock.
    #[test]
    fn materials_views_are_sub_pages_of_their_own() {
        let stock = Route::Materials(MaterialsView::Table);
        let shelves = Route::Materials(MaterialsView::Tiles);
        assert_eq!(stock.nav_id(), "materials/stock");
        assert_eq!(shelves.nav_id(), "materials/tiles");
        assert_ne!(stock.nav_id(), "materials", "not the parent's id");
        assert_eq!(Route::parse("materials"), Some(stock));
    }

    #[test]
    fn short_paths_pick_the_default_sub_page() {
        assert_eq!(
            Route::parse("orders"),
            Some(Route::Orders {
                filter: OrderFilter::Open,
                open: None
            })
        );
        assert_eq!(
            Route::parse("orders/1042"),
            Some(Route::Orders {
                filter: OrderFilter::All,
                open: Some(1042)
            })
        );
        assert_eq!(
            Route::parse("customers/17"),
            Some(Route::Customers(Some((17, CustomerView::Overview))))
        );
        assert_eq!(
            Route::parse("settings"),
            Some(Route::Settings(SettingsPage::Profile))
        );
        assert_eq!(Route::parse("customers/x/orders"), None);
        assert_eq!(Route::parse("attic"), None);
    }
}
