//! The app's root: the kit's frame (title bar with the breadcrumb and the bell, the
//! sidebar or on a phone the bottom bar) around the page the route names, settings
//! beside their list. Pages are built on first visit and kept; a route change tells
//! the page which sub page or record to show. The language the user picked (or the
//! system's) is kept here too.

use std::collections::HashMap;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, Context, Entity, FocusHandle, Global, SharedString,
    Subscription, WeakEntity, Window, div, px,
};
use veelume_kit::l10n::{self, Locale, Texts};
use veelume_kit::notify::Bell;
use veelume_kit::parts::{
    AppFrame, Backdrop, Breadcrumb, Crumb, CrumbItem, Form, Icon, NavItem, OfflineBanner,
    SettingsList,
};
use veelume_kit::{Appearance, Breakpoint, theme, tokens};

use crate::backend::{OrderFilter, Revision, simulate};
use crate::keys::{
    GoToCustomers, GoToMaterials, GoToOrders, GoToOverview, GoToSuppliers, OpenSettings,
};
use crate::model::MaterialId;
use crate::pages::customers::CustomersPage;
use crate::pages::materials::MaterialsPage;
use crate::pages::order_name;
use crate::pages::orders::OrdersPage;
use crate::pages::overview::OverviewPage;
use crate::pages::settings;
use crate::pages::suppliers::SuppliersPage;
use crate::route::{MaterialsView, ORDER_SUB_PAGES, Route, SettingsPage};

/// The appearance the user picked (System included), kept for the Appearance page.
struct Prefs(Appearance);

impl Global for Prefs {}

/// The language the app speaks: the system's, or one the user picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    System,
    Fixed(Locale),
}

impl Language {
    /// The locale it stands for now.
    pub fn locale(self) -> Locale {
        match self {
            Language::System => Locale::from_system(),
            Language::Fixed(locale) => locale,
        }
    }
}

struct LanguagePref(Language);

impl Global for LanguagePref {}

/// The language the user picked (System unless they picked one).
pub fn language(cx: &App) -> Language {
    cx.try_global::<LanguagePref>()
        .map(|l| l.0)
        .unwrap_or_default()
}

/// Speak `language` from now on: the kit's words, the app's and every format follow,
/// and views that keep text they built rebuild it ([`l10n::observe`]).
pub fn set_language(language: Language, cx: &mut App) {
    cx.set_global(LanguagePref(language));
    l10n::set_locale(language.locale(), cx);
}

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

/// Go to `route`. Deferred, so a page may call it while it is being updated. Leaving
/// a form with unsaved changes asks first.
pub fn navigate(route: Route, cx: &mut App) {
    let Some(root) = cx.try_global::<Navigator>().map(|n| n.0.clone()) else {
        return;
    };
    cx.defer(move |cx| {
        let guard = root
            .upgrade()
            .and_then(|r| r.read(cx).leave_guard(&route, cx));
        match guard {
            Some((form, window)) => {
                window
                    .update(cx, |_, window, cx| {
                        Form::leave(
                            &form,
                            move |_, cx| {
                                root.update(cx, |root, cx| root.navigate(route.clone(), cx))
                                    .ok();
                            },
                            window,
                            cx,
                        )
                    })
                    .ok();
            }
            None => {
                root.update(cx, |root, cx| root.navigate(route, cx)).ok();
            }
        }
    });
}

/// A material to select once the materials table shows it.
pub struct OpenMaterial(pub Option<MaterialId>);

impl Global for OpenMaterial {}

/// Open the materials table on a material.
pub fn open_material(id: MaterialId, cx: &mut App) {
    cx.set_global(OpenMaterial(Some(id)));
    navigate(Route::Materials(MaterialsView::Table), cx);
}

/// Go to the orders and act on their page (an action from the palette).
pub fn with_orders(
    window: &mut Window,
    cx: &mut App,
    act: impl FnOnce(&mut OrdersPage, &mut Window, &mut Context<'_, OrdersPage>) + 'static,
) {
    let Some(root) = root(cx) else {
        return;
    };
    let page = root.update(cx, |root, cx| root.orders_page(cx));
    page.update(cx, |page, cx| act(page, window, cx));
    navigate(
        Route::Orders {
            filter: OrderFilter::All,
            open: None,
        },
        cx,
    );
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
    /// The window it draws in, for the dialogs navigation may ask.
    window: Option<AnyWindowHandle>,
    /// The bell's focus, to open the center from `--open`.
    bell: FocusHandle,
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
            window: None,
            bell: cx.focus_handle(),
            // Simulate's switches show at once (the offline banner).
            _pages: vec![cx.observe_global::<Revision>(|_, cx| cx.notify())],
        }
    }

    /// The form that must be asked about before leaving for `route`, with the window
    /// to ask in: the workshop profile's, while it shows.
    fn leave_guard(&self, route: &Route, cx: &App) -> Option<(Entity<Form>, AnyWindowHandle)> {
        if *route == self.route || self.route != Route::Settings(SettingsPage::Profile) {
            return None;
        }
        let page = self
            .settings
            .get(&SettingsPage::Profile)?
            .clone()
            .downcast::<settings::ProfilePage>()
            .ok()?;
        Some((page.read(cx).form()?, self.window?))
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

    #[cfg(test)]
    pub fn customers(&self) -> Option<Entity<CustomersPage>> {
        self.customers.clone()
    }

    #[cfg(test)]
    pub fn profile(&self) -> Option<Entity<settings::ProfilePage>> {
        self.settings
            .get(&SettingsPage::Profile)?
            .clone()
            .downcast()
            .ok()
    }

    #[cfg(test)]
    pub fn pricing(&self) -> Option<Entity<settings::PricingPage>> {
        self.settings
            .get(&SettingsPage::Pricing)?
            .clone()
            .downcast()
            .ok()
    }

    #[cfg(test)]
    pub fn suppliers(&self) -> Option<Entity<SuppliersPage>> {
        self.suppliers.clone()
    }

    /// The breadcrumb's labels.
    #[cfg(test)]
    pub fn crumb_labels(&self, cx: &App) -> Vec<String> {
        self.crumbs(cx)
            .into_iter()
            .map(|c| c.label.to_string())
            .collect()
    }

    /// Where a record's pane goes Back to, when it has Back.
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

    /// Open an overlay or put a page in a state as a user would (`--open`, see
    /// `main.rs`); `query` is typed in the palette.
    pub fn open_overlay(
        &mut self,
        name: &str,
        query: Option<&str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match name {
            "delete-toast" => {
                let orders = self.orders_page(cx);
                orders.update(cx, |p, cx| p.delete_open_or_first(window, cx))
            }
            "delete-old" => {
                let orders = self.orders_page(cx);
                orders.update(cx, |p, cx| p.delete_stale(window, cx))
            }
            "filters" => {
                let orders = self.orders_page(cx);
                orders.update(cx, |p, cx| p.show_filters(window, cx))
            }
            "new-order" => {
                crate::pages::new_order::open(None, window, cx);
            }
            // The connection drops once the data is in: what was loaded stays.
            "go-offline" => crate::backend::set_simulate(cx, |s| s.offline = true),
            "palette" => {
                veelume_kit::keyboard::open_palette(window, cx);
                if let Some(query) = query.map(str::to_owned) {
                    window.defer(cx, move |window, cx| {
                        for key in query.chars() {
                            let stroke = veelume_kit::gpui::Keystroke {
                                modifiers: Default::default(),
                                key: if key == ' ' {
                                    "space".into()
                                } else {
                                    key.to_string()
                                },
                                key_char: Some(key.to_string()),
                            };
                            window.dispatch_keystroke(stroke, cx);
                        }
                    });
                }
            }
            "profile-changed" => {
                if let Some(page) = self
                    .settings
                    .get(&SettingsPage::Profile)
                    .cloned()
                    .and_then(|v| v.downcast::<settings::ProfilePage>().ok())
                {
                    page.update(cx, |p, cx| p.demonstrate(window, cx));
                }
            }
            "price-overridden" => {
                if let Some(page) = self
                    .settings
                    .get(&SettingsPage::Pricing)
                    .cloned()
                    .and_then(|v| v.downcast::<settings::PricingPage>().ok())
                {
                    page.update(cx, |p, cx| p.demonstrate(window, cx));
                }
            }
            "order-menu" => {
                let orders = self.orders_page(cx);
                orders.update(cx, |p, cx| p.open_menu(window, cx))
            }
            "center" => self.open_center(window, cx),
            // A sync running, its progress showing.
            "sync" => {
                crate::jobs::run_sync(cx);
                self.open_center_later(1_500, window, cx);
            }
            // A sync that fails part way (its error in the log), then another running.
            "sync-failed" => {
                crate::jobs::run_sync(cx);
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(900))
                        .await;
                    cx.update(|_, cx| {
                        // On the backend only: the pages do not reload and use it up.
                        let backend = crate::backend::backend(cx);
                        let mut switches = backend.simulate();
                        switches.fail_next = true;
                        backend.set_simulate(switches);
                    })
                    .ok();
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(600))
                        .await;
                    cx.update(|_, cx| crate::jobs::run_sync(cx)).ok();
                    this.update_in(cx, |this, window, cx| {
                        this.open_center_later(1_200, window, cx)
                    })
                    .ok();
                })
                .detach();
            }
            "rename" => {
                if let Some(page) = &self.suppliers {
                    page.update(cx, |p, cx| p.rename(window, cx));
                }
            }
            // The orders' area fails from now on: their refresh fails, the data stays.
            "refresh-failed" => crate::backend::set_simulate(cx, |s| {
                s.failing.insert(crate::backend::Area::Orders);
            }),
            // A press and release at a point of the window, as a user's click: what
            // opens a menu or popover the way a user does.
            other if other.starts_with("click:") => {
                let mut at = other["click:".len()..]
                    .split(',')
                    .filter_map(|n| n.trim().parse::<f32>().ok());
                if let (Some(x), Some(y)) = (at.next(), at.next()) {
                    click(window, cx, x, y);
                }
            }
            other => eprintln!(
                "--open: no overlay {other}; there are delete-toast, delete-old, filters, \
                 go-offline, new-order, palette, profile-changed, price-overridden, \
                 order-menu, center, sync, sync-failed, rename, refresh-failed and \
                 click:<x>,<y>"
            ),
        }
    }

    /// Open the notification center as a user would: focus the bell, press Enter.
    fn open_center(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        veelume_kit::overlay::dismiss_toasts(window, cx);
        self.bell.focus(window, cx);
        window.defer(cx, |window, cx| press(window, cx, "enter"));
    }

    fn open_center_later(&mut self, ms: u64, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(ms))
                .await;
            this.update_in(cx, |this, window, cx| this.open_center(window, cx))
                .ok();
        })
        .detach();
    }

    pub fn orders_page(&mut self, cx: &mut Context<'_, Self>) -> Entity<OrdersPage> {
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
        let list = SettingsList::new(tr!(cx, "nav-settings"), settings::categories(cx))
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
        let t = Texts::of(cx);
        let sections: Vec<CrumbItem> = nav_items(t)
            .into_iter()
            .chain(footer_items(t))
            .map(|item| CrumbItem::new(item.id, item.label))
            .collect();
        let section = |id: &str, label: String| Crumb::new(id, label).siblings(sections.clone());
        match &self.route {
            Route::Overview => vec![section("overview", tr!(t, "nav-overview"))],
            Route::Materials(view) => {
                let views = [
                    ("materials/stock", tr!(t, "materials-stock")),
                    ("materials/tiles", tr!(t, "materials-shelves")),
                ];
                let siblings = views
                    .iter()
                    .map(|(id, label)| CrumbItem::new(*id, label.clone()))
                    .collect();
                let (id, label) = views[usize::from(*view == MaterialsView::Tiles)].clone();
                vec![
                    section("materials", tr!(t, "nav-materials")),
                    Crumb::new(id, label).siblings(siblings),
                ]
            }
            Route::Orders { filter, open } => {
                let all = [OrderFilter::All]
                    .into_iter()
                    .chain(ORDER_SUB_PAGES)
                    .map(|f| CrumbItem::new(orders_path(f, None), f.label(t)))
                    .collect();
                let mut crumbs = vec![
                    section("orders/all", tr!(t, "nav-orders")),
                    Crumb::new(orders_path(*filter, None), filter.label(t)).siblings(all),
                ];
                if let Some(number) = *open {
                    let numbers = self
                        .orders
                        .as_ref()
                        .map(|p| p.read(cx).crumb_orders(cx))
                        .unwrap_or_default();
                    let orders = numbers
                        .into_iter()
                        .map(|n| CrumbItem::new(orders_path(*filter, Some(n)), order_name(n, t)))
                        .collect();
                    crumbs.push(
                        Crumb::new(orders_path(*filter, Some(number)), order_name(number, t))
                            .siblings(orders),
                    );
                }
                crumbs
            }
            Route::Customers(open) => {
                let mut crumbs = vec![section("customers", tr!(t, "nav-customers"))];
                if let Some((id, view)) = *open {
                    let page = self.customers.as_ref().map(|p| p.read(cx));
                    let name = page
                        .and_then(|p| p.name_of(id))
                        .unwrap_or_else(|| tr!(t, "customer-name", id = id.to_string()));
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
                let mut crumbs = vec![section("suppliers", tr!(t, "nav-suppliers"))];
                if let Some(id) = *open {
                    let page = self.suppliers.as_ref().map(|p| p.read(cx));
                    let name = page
                        .and_then(|p| p.name_of(id))
                        .unwrap_or_else(|| tr!(t, "supplier-name", id = id.to_string()));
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
                let pages = settings::categories(cx)
                    .into_iter()
                    .map(|c| CrumbItem::new(format!("settings/{}", c.id), c.label))
                    .collect();
                vec![
                    section("settings", tr!(t, "nav-settings")),
                    Crumb::new(Route::Settings(*page).path(), settings::label(*page, t))
                        .siblings(pages),
                ]
            }
        }
    }

    /// Where a record's pane goes Back to while it shows alone on a narrow window
    /// (the pane has the button; the title bar has none, so there is one Back).
    #[cfg(test)]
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

/// A key pressed and released, as a user would.
/// A left click at `x`, `y` (the window's logical pixels): the pointer moves there, then
/// presses and releases.
pub fn click(window: &mut Window, cx: &mut App, x: f32, y: f32) {
    use veelume_kit::gpui::{
        Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point,
        px,
    };
    let position = point(px(x), px(y));
    window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Modifiers::default(),
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
        }),
        cx,
    );
}

pub fn press(window: &mut Window, cx: &mut App, key: &'static str) {
    use veelume_kit::gpui::{KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput};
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

fn orders_path(filter: OrderFilter, open: Option<u32>) -> String {
    Route::Orders { filter, open }.path()
}

/// The app's pages; Orders nests its sub pages. Ids are the paths they open.
fn nav_items(t: Texts) -> Vec<NavItem> {
    let sub_pages = ORDER_SUB_PAGES
        .into_iter()
        .map(|filter| {
            let icon = match filter {
                OrderFilter::Ready => Icon::Done,
                OrderFilter::Delivered => Icon::Success,
                _ => Icon::Clock,
            };
            NavItem::new(orders_path(filter, None), filter.label(t), icon)
        })
        .collect();
    vec![
        NavItem::new("overview", tr!(t, "nav-overview"), Icon::Dashboard).shortcut(GoToOverview),
        NavItem::new("orders/all", tr!(t, "nav-orders"), Icon::Document)
            .sub_pages(sub_pages)
            .shortcut(GoToOrders),
        NavItem::new("materials", tr!(t, "nav-materials"), Icon::Stock)
            .sub_pages(vec![
                NavItem::new("materials/stock", tr!(t, "materials-stock"), Icon::Menu),
                NavItem::new(
                    "materials/tiles",
                    tr!(t, "materials-shelves"),
                    Icon::Dashboard,
                ),
            ])
            .shortcut(GoToMaterials),
        NavItem::new("customers", tr!(t, "nav-customers"), Icon::Person).shortcut(GoToCustomers),
        NavItem::new("suppliers", tr!(t, "nav-suppliers"), Icon::Company).shortcut(GoToSuppliers),
    ]
}

fn footer_items(t: Texts) -> Vec<NavItem> {
    vec![NavItem::new("settings", tr!(t, "nav-settings"), Icon::Settings).shortcut(OpenSettings)]
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        let view = self.page(window, cx);
        let body = match self.route {
            Route::Settings(page) => self.settings_frame(page, view, window, cx),
            _ => div().size_full().child(view).into_any_element(),
        };
        let offline = simulate(cx).offline;
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .when(offline, |el| el.child(OfflineBanner::new()))
            .child(div().flex_1().min_h_0().child(body));
        let t = Texts::of(cx);
        AppFrame::new("workbench")
            .backdrop(self.backdrop)
            .breadcrumb(
                Breadcrumb::new("crumbs", self.crumbs(cx)).on_select(|_, id, _, cx| go(id, cx)),
            )
            .bell(Bell::new().track_focus(&self.bell))
            .nav(nav_items(t), footer_items(t))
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
