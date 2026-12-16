//! The app's root: the kit's frame (title bar with the breadcrumb and a record's views,
//! the sidebar or on a phone the bottom bar) around the page the route names, settings
//! beside their list. Pages are built on first visit and kept; a route change tells
//! the page which sub page or record to show.

use std::collections::HashMap;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, AnyView, App, Context, Entity, Global, SharedString, Subscription, WeakEntity,
    Window, div, px,
};
use veelume_kit::parts::{
    AppFrame, Backdrop, Breadcrumb, Crumb, CrumbItem, Icon, NavItem, RecordView, RecordViews,
    SettingsList,
};
use veelume_kit::{Appearance, Breakpoint, theme, tokens};

use crate::backend::OrderFilter;
use crate::pages::customers::CustomersPage;
use crate::pages::materials::MaterialsPage;
use crate::pages::orders::OrdersPage;
use crate::pages::overview::OverviewPage;
use crate::pages::settings;
use crate::pages::suppliers::SuppliersPage;
use crate::route::{CustomerView, ORDER_SUB_PAGES, Route, SettingsPage};

/// The appearance the user picked (System included), kept for the Appearance page.
struct Prefs(Appearance);

impl Global for Prefs {}

/// The appearance in force.
pub fn appearance(cx: &App) -> Appearance {
    cx.try_global::<Prefs>().map(|p| p.0).unwrap_or_default()
}

/// Apply and keep an appearance.
pub fn set_appearance(appearance: Appearance, window: &mut Window, cx: &mut App) {
    cx.set_global(Prefs(appearance));
    theme::apply(appearance, Some(window), cx);
    cx.refresh_windows();
}

/// Install the starting appearance (before any window opens).
pub fn init_appearance(appearance: Appearance, cx: &mut App) {
    cx.set_global(Prefs(appearance));
    theme::apply(appearance, None, cx);
}

/// The root view, for [`navigate`].
struct Navigator(WeakEntity<Workbench>);

impl Global for Navigator {}

/// Go to `route`. Deferred, so a page may call it while it is being updated.
pub fn navigate(route: Route, cx: &mut App) {
    let Some(root) = cx.try_global::<Navigator>().map(|n| n.0.clone()) else {
        return;
    };
    cx.defer(move |cx| {
        root.update(cx, |root, cx| root.navigate(route, cx)).ok();
    });
}

/// The root view, for `--open`.
pub fn root(cx: &App) -> Option<Entity<Workbench>> {
    cx.try_global::<Navigator>()?.0.upgrade()
}

/// Go to the route a navigation id or crumb names (they are route paths).
fn go(id: &SharedString, cx: &mut App) {
    match Route::parse(id) {
        Some(route) => navigate(route, cx),
        None => tracing::warn!(%id, "no page for this id"),
    }
}

pub struct Workbench {
    route: Route,
    backdrop: Backdrop,
    /// Sidebar pages the user expanded.
    expanded: Vec<SharedString>,
    /// The user collapsed the sidebar.
    collapsed: bool,
    overview: Option<Entity<OverviewPage>>,
    orders: Option<Entity<OrdersPage>>,
    materials: Option<Entity<MaterialsPage>>,
    customers: Option<Entity<CustomersPage>>,
    suppliers: Option<Entity<SuppliersPage>>,
    settings: HashMap<SettingsPage, AnyView>,
    /// The pages' changes redraw the frame: its breadcrumb names their records.
    _pages: Vec<Subscription>,
}

impl Workbench {
    pub fn new(route: Route, cx: &mut Context<'_, Self>) -> Self {
        cx.set_global(Navigator(cx.entity().downgrade()));
        Self {
            route,
            backdrop: Backdrop::Ground,
            expanded: Vec::new(),
            collapsed: false,
            overview: None,
            orders: None,
            materials: None,
            customers: None,
            suppliers: None,
            settings: HashMap::new(),
            _pages: Vec::new(),
        }
    }

    /// What shows behind the title bar and sidebar; the window was opened with it.
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    #[cfg(test)]
    pub fn route(&self) -> &Route {
        &self.route
    }

    #[cfg(test)]
    pub fn orders(&self) -> Option<Entity<OrdersPage>> {
        self.orders.clone()
    }

    #[cfg(test)]
    pub fn materials(&self) -> Option<Entity<MaterialsPage>> {
        self.materials.clone()
    }

    /// The breadcrumb's labels.
    #[cfg(test)]
    pub fn crumb_labels(&self, cx: &App) -> Vec<String> {
        self.crumbs(cx)
            .into_iter()
            .map(|c| c.label.to_string())
            .collect()
    }

    /// Where the title bar's Back goes, when it has one.
    #[cfg(test)]
    pub fn back_route(&self, cx: &App) -> Option<Route> {
        self.back(cx)
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<'_, Self>) {
        match &route {
            Route::Orders { filter, open } => {
                let (filter, open) = (*filter, *open);
                if let Some(page) = &self.orders {
                    page.update(cx, |page, cx| page.show(filter, open, cx));
                }
            }
            Route::Materials(view) => {
                let view = *view;
                if let Some(page) = &self.materials {
                    page.update(cx, |page, cx| page.show(view, cx));
                }
            }
            Route::Customers(open) => {
                let open = *open;
                if let Some(page) = &self.customers {
                    page.update(cx, |page, cx| page.show(open, cx));
                }
            }
            Route::Suppliers(open) => {
                let open = *open;
                if let Some(page) = &self.suppliers {
                    page.update(cx, |page, cx| page.show(open, cx));
                }
            }
            Route::Overview | Route::Settings(_) => {}
        }
        tracing::debug!(page = %route.path(), "navigate");
        self.route = route;
        cx.notify();
    }

    /// Open an overlay as a user would (`--open`): `delete-toast` deletes the open
    /// order (or the first in the list) and shows its Undo toast, `delete-old` asks
    /// to delete the delivered orders older than a year.
    pub fn open_overlay(&mut self, name: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let orders = self.orders_page(cx);
        match name {
            "delete-toast" => orders.update(cx, |p, cx| p.delete_open_or_first(window, cx)),
            "delete-old" => orders.update(cx, |p, cx| p.delete_stale(window, cx)),
            other => eprintln!("--open: no overlay {other}; there are delete-toast and delete-old"),
        }
    }

    fn orders_page(&mut self, cx: &mut Context<'_, Self>) -> Entity<OrdersPage> {
        if let Some(page) = &self.orders {
            return page.clone();
        }
        let (filter, open) = match self.route {
            Route::Orders { filter, open } => (filter, open),
            _ => (OrderFilter::Open, None),
        };
        let page = cx.new(|cx| OrdersPage::new(filter, open, cx));
        self._pages.push(cx.observe(&page, |_, _, cx| cx.notify()));
        self.orders = Some(page.clone());
        page
    }

    /// The page the route names, built on first visit.
    fn page(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyView {
        fn kept<V: Render>(
            slot: &mut Option<Entity<V>>,
            pages: &mut Vec<Subscription>,
            cx: &mut Context<'_, Workbench>,
            build: impl FnOnce(&mut Context<'_, Workbench>) -> Entity<V>,
        ) -> AnyView {
            if let Some(page) = slot {
                return page.clone().into();
            }
            let page = build(cx);
            pages.push(cx.observe(&page, |_, _, cx| cx.notify()));
            *slot = Some(page.clone());
            page.into()
        }
        match self.route.clone() {
            Route::Overview => kept(&mut self.overview, &mut self._pages, cx, |cx| {
                cx.new(OverviewPage::new)
            }),
            Route::Orders { .. } => self.orders_page(cx).into(),
            Route::Materials(view) => kept(&mut self.materials, &mut self._pages, cx, |cx| {
                cx.new(|cx| MaterialsPage::new(view, window, cx))
            }),
            Route::Customers(open) => kept(&mut self.customers, &mut self._pages, cx, |cx| {
                cx.new(|cx| CustomersPage::new(open, cx))
            }),
            Route::Suppliers(open) => kept(&mut self.suppliers, &mut self._pages, cx, |cx| {
                cx.new(|cx| SuppliersPage::new(open, cx))
            }),
            Route::Settings(page) => self
                .settings
                .entry(page)
                .or_insert_with(|| settings::build(page, window, cx))
                .clone(),
        }
    }

    /// Settings: their list beside the page, or on a phone the page alone (the title
    /// bar's crumb switches it).
    fn settings_frame(
        &self,
        page: SettingsPage,
        view: AnyView,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if Breakpoint::of(window) == Breakpoint::Compact {
            return div().size_full().child(view).into_any_element();
        }
        let border = tokens(cx).color.role.divider;
        let list = SettingsList::new("Settings", settings::categories())
            .active(page.id())
            .on_select(|id: &SharedString, _, cx| {
                if let Some(page) = SettingsPage::parse(id) {
                    navigate(Route::Settings(page), cx);
                }
            });
        div()
            .flex()
            .size_full()
            .child(
                div()
                    .w(px(300.))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(border)
                    .child(list),
            )
            .child(div().flex_1().min_w_0().h_full().child(view))
            .into_any_element()
    }

    /// Where you are, each step switching to its siblings.
    fn crumbs(&self, cx: &App) -> Vec<Crumb> {
        let sections: Vec<CrumbItem> = nav_items()
            .into_iter()
            .chain(footer_items())
            .map(|item| CrumbItem::new(item.id, item.label))
            .collect();
        let section = |id: &str, label: &str| Crumb::new(id, label).siblings(sections.clone());
        match &self.route {
            Route::Overview => vec![section("overview", "Overview")],
            Route::Materials(_) => vec![section("materials", "Materials")],
            Route::Orders { filter, open } => {
                let all = [OrderFilter::All]
                    .into_iter()
                    .chain(ORDER_SUB_PAGES)
                    .map(|f| CrumbItem::new(orders_path(f, None), f.label()))
                    .collect();
                let mut crumbs = vec![
                    section("orders/all", "Orders"),
                    Crumb::new(orders_path(*filter, None), filter.label()).siblings(all),
                ];
                if let Some(number) = *open {
                    let numbers = self
                        .orders
                        .as_ref()
                        .map(|p| p.read(cx).crumb_orders(cx))
                        .unwrap_or_default();
                    let orders = numbers
                        .into_iter()
                        .map(|n| {
                            CrumbItem::new(orders_path(*filter, Some(n)), format!("Order {n}"))
                        })
                        .collect();
                    crumbs.push(
                        Crumb::new(
                            orders_path(*filter, Some(number)),
                            format!("Order {number}"),
                        )
                        .siblings(orders),
                    );
                }
                crumbs
            }
            Route::Customers(open) => {
                let mut crumbs = vec![section("customers", "Customers")];
                if let Some((id, view)) = *open {
                    let page = self.customers.as_ref().map(|p| p.read(cx));
                    let name = page
                        .and_then(|p| p.name_of(id))
                        .unwrap_or_else(|| format!("Customer {id}"));
                    let others = page
                        .map(CustomersPage::crumb_customers)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(id, name)| {
                            CrumbItem::new(Route::Customers(Some((id, view))).path(), name)
                        })
                        .collect();
                    crumbs.push(
                        Crumb::new(Route::Customers(Some((id, view))).path(), name)
                            .siblings(others),
                    );
                }
                crumbs
            }
            Route::Suppliers(open) => {
                let mut crumbs = vec![section("suppliers", "Suppliers")];
                if let Some(id) = *open {
                    let page = self.suppliers.as_ref().map(|p| p.read(cx));
                    let name = page
                        .and_then(|p| p.name_of(id))
                        .unwrap_or_else(|| format!("Supplier {id}"));
                    let others = page
                        .map(SuppliersPage::crumb_suppliers)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(id, name)| CrumbItem::new(Route::Suppliers(Some(id)).path(), name))
                        .collect();
                    crumbs
                        .push(Crumb::new(Route::Suppliers(Some(id)).path(), name).siblings(others));
                }
                crumbs
            }
            Route::Settings(page) => {
                let pages = settings::categories()
                    .into_iter()
                    .map(|c| CrumbItem::new(format!("settings/{}", c.id), c.label))
                    .collect();
                vec![
                    section("settings", "Settings"),
                    Crumb::new(Route::Settings(*page).path(), settings::label(*page))
                        .siblings(pages),
                ]
            }
        }
    }

    /// A customer's views, for the title bar.
    fn record_views(&self) -> Option<RecordViews> {
        let Route::Customers(Some((id, view))) = self.route else {
            return None;
        };
        let selected = match view {
            CustomerView::Overview => "overview",
            CustomerView::Orders => "orders",
            CustomerView::Notes => "notes",
        };
        Some(
            RecordViews::new(
                "customer-views",
                vec![
                    RecordView::new("overview", "Overview"),
                    RecordView::new("orders", "Orders"),
                    RecordView::new("notes", "Notes"),
                ],
            )
            .selected(selected)
            .on_select(move |view: &SharedString, _, cx| {
                let view = match view.as_ref() {
                    "orders" => CustomerView::Orders,
                    "notes" => CustomerView::Notes,
                    _ => CustomerView::Overview,
                };
                navigate(Route::Customers(Some((id, view))), cx)
            }),
        )
    }

    /// Where Back goes while a record shows alone on a narrow window.
    fn back(&self, cx: &App) -> Option<Route> {
        match &self.route {
            Route::Orders {
                filter,
                open: Some(_),
            } if self.orders.as_ref()?.read(cx).detail_alone(cx) => Some(Route::Orders {
                filter: *filter,
                open: None,
            }),
            Route::Customers(Some(_)) if self.customers.as_ref()?.read(cx).detail_alone(cx) => {
                Some(Route::Customers(None))
            }
            Route::Suppliers(Some(_)) if self.suppliers.as_ref()?.read(cx).detail_alone(cx) => {
                Some(Route::Suppliers(None))
            }
            _ => None,
        }
    }
}

fn orders_path(filter: OrderFilter, open: Option<u32>) -> String {
    Route::Orders { filter, open }.path()
}

/// The app's pages; Orders nests its sub pages. Ids are the paths they open.
fn nav_items() -> Vec<NavItem> {
    let sub_pages = ORDER_SUB_PAGES
        .into_iter()
        .map(|filter| {
            let icon = match filter {
                OrderFilter::Ready => Icon::Done,
                OrderFilter::Delivered => Icon::Success,
                _ => Icon::Clock,
            };
            NavItem::new(orders_path(filter, None), filter.label(), icon)
        })
        .collect();
    vec![
        NavItem::new("overview", "Overview", Icon::Dashboard),
        NavItem::new("orders/all", "Orders", Icon::Document).sub_pages(sub_pages),
        NavItem::new("materials", "Materials", Icon::Stock),
        NavItem::new("customers", "Customers", Icon::Person),
        NavItem::new("suppliers", "Suppliers", Icon::Company),
    ]
}

fn footer_items() -> Vec<NavItem> {
    vec![NavItem::new("settings", "Settings", Icon::Settings)]
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let view = self.page(window, cx);
        let body = match self.route {
            Route::Settings(page) => self.settings_frame(page, view, window, cx),
            _ => div().size_full().child(view).into_any_element(),
        };
        let back = self.back(cx);
        AppFrame::new("workbench")
            .backdrop(self.backdrop)
            .breadcrumb(
                Breadcrumb::new("crumbs", self.crumbs(cx)).on_select(|_, id, _, cx| go(id, cx)),
            )
            .when_some(self.record_views(), AppFrame::views)
            .when_some(back, |frame, back| {
                frame.on_back(move |_, _, cx| navigate(back.clone(), cx))
            })
            .nav(nav_items(), footer_items())
            .selected(self.route.nav_id())
            .expanded(self.expanded.clone())
            .collapsed(self.collapsed)
            .on_select(|id, _, cx| go(id, cx))
            .on_expand(cx.listener(|this, id: &SharedString, _, cx| {
                match this.expanded.iter().position(|e| e == id) {
                    Some(at) => {
                        this.expanded.remove(at);
                    }
                    None => this.expanded.push(id.clone()),
                }
                cx.notify();
            }))
            .on_collapse(cx.listener(|this, collapsed: &bool, _, cx| {
                this.collapsed = *collapsed;
                cx.notify();
            }))
            .child(body)
    }
}
