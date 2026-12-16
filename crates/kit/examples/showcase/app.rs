//! The app's root: the nav rail, the page the route names, settings beside their list.
//! Pages are built on first visit and kept; a route change tells the page which sub
//! page or record to show.

use std::collections::HashMap;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, AnyView, App, Context, Entity, Global, SharedString, WeakEntity, Window, div, px,
};
use veelume_kit::parts::{Icon, NavItem, NavRail, SettingsList, TypeScale as _};
use veelume_kit::{Appearance, space, theme, tokens};

use crate::pages::customers::CustomersPage;
use crate::pages::materials::MaterialsPage;
use crate::pages::orders::OrdersPage;
use crate::pages::overview::OverviewPage;
use crate::pages::suppliers::SuppliersPage;
use crate::pages::{pending, settings};
use crate::route::{Route, Section, SettingsPage};

/// Window widths from which the rail shows its labels.
const LABELS_FROM: f32 = 1200.;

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

pub struct Workbench {
    route: Route,
    overview: Option<Entity<OverviewPage>>,
    orders: Option<Entity<OrdersPage>>,
    materials: Option<Entity<MaterialsPage>>,
    customers: Option<Entity<CustomersPage>>,
    suppliers: Option<Entity<SuppliersPage>>,
    settings: HashMap<SettingsPage, AnyView>,
}

impl Workbench {
    pub fn new(route: Route, cx: &mut Context<'_, Self>) -> Self {
        cx.set_global(Navigator(cx.entity().downgrade()));
        Self {
            route,
            overview: None,
            orders: None,
            materials: None,
            customers: None,
            suppliers: None,
            settings: HashMap::new(),
        }
    }

    #[cfg(test)]
    pub fn route(&self) -> &Route {
        &self.route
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
            Route::Overview | Route::Suppliers | Route::Settings(_) => {}
        }
        tracing::debug!(page = %route.path(), "navigate");
        self.route = route;
        cx.notify();
    }

    /// The page the route names, built on first visit.
    fn page(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyView {
        match self.route.clone() {
            Route::Overview => self
                .overview
                .get_or_insert_with(|| cx.new(OverviewPage::new))
                .clone()
                .into(),
            Route::Orders { filter, open } => self
                .orders
                .get_or_insert_with(|| cx.new(|cx| OrdersPage::new(filter, open, cx)))
                .clone()
                .into(),
            Route::Materials(view) => self
                .materials
                .get_or_insert_with(|| cx.new(|cx| MaterialsPage::new(view, cx)))
                .clone()
                .into(),
            Route::Customers(open) => self
                .customers
                .get_or_insert_with(|| cx.new(|cx| CustomersPage::new(open, cx)))
                .clone()
                .into(),
            Route::Suppliers => self
                .suppliers
                .get_or_insert_with(|| cx.new(SuppliersPage::new))
                .clone()
                .into(),
            Route::Settings(page) => self
                .settings
                .entry(page)
                .or_insert_with(|| settings::build(page, window, cx))
                .clone(),
        }
    }

    fn settings_frame(
        &self,
        page: SettingsPage,
        view: AnyView,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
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
                    .w(px(320.))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(border)
                    .child(list),
            )
            .child(div().flex_1().min_w_0().h_full().child(view))
            .into_any_element()
    }
}

fn nav_items() -> Vec<NavItem> {
    vec![
        NavItem::new(Section::Overview.id(), "Overview", Icon::Dashboard),
        NavItem::new(Section::Orders.id(), "Orders", Icon::Document),
        NavItem::new(Section::Materials.id(), "Materials", Icon::Stock),
        NavItem::new(Section::Customers.id(), "Customers", Icon::Person),
        NavItem::new(Section::Suppliers.id(), "Suppliers", Icon::Company),
    ]
}

fn section(id: &str) -> Option<Section> {
    [
        Section::Overview,
        Section::Orders,
        Section::Materials,
        Section::Customers,
        Section::Suppliers,
        Section::Settings,
    ]
    .into_iter()
    .find(|s| s.id() == id)
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let show_labels = f32::from(window.viewport_size().width) >= LABELS_FROM;
        let view = self.page(window, cx);
        let body = match self.route {
            Route::Settings(page) => self.settings_frame(page, view, cx),
            _ => div().size_full().child(view).into_any_element(),
        };
        let brand = div()
            .px(space::S12)
            .truncate()
            .type_label()
            .text_color(c.role.accent)
            .child("Workbench");
        let chrome = pending(
            "Window chrome: title bar with back, forward, search and the window buttons; \
             a bottom bar instead of the rail at phone widths",
            cx,
        )
        .map(|p| {
            p.flex_row()
                .overflow_hidden()
                .gap(space::S8)
                .min_h(px(0.))
                .h(t.metrics.title_bar + space::S8)
                .rounded(px(0.))
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .type_root(cx)
            .bg(c.role.ground)
            .text_color(c.role.text)
            .children(chrome)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        NavRail::new(nav_items())
                            .footer(vec![NavItem::new(
                                Section::Settings.id(),
                                "Settings",
                                Icon::Settings,
                            )])
                            .active(self.route.section().id())
                            .show_labels(show_labels)
                            .header(brand)
                            .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                                let Some(section) = section(id) else {
                                    return;
                                };
                                // The rail opens the section; already there, it stays put.
                                if this.route.section() != section {
                                    this.navigate(section.route(), cx);
                                }
                            })),
                    )
                    .child(div().flex_1().min_w_0().h_full().child(body)),
            )
    }
}
