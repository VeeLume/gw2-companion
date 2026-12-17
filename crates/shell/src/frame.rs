//! The frame every shell app shares: the kit's [`AppFrame`] (the title bar with the
//! breadcrumb, the sidebar, on a phone's width the bottom bar) around the app's
//! destinations and the settings section (the app's categories, then the shell's own,
//! listed beside the page).

use std::collections::HashMap;
use std::rc::Rc;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, AnyView, App, Context, SharedString, Window, div, px};
use veelume_kit::parts::{
    AppFrame, Backdrop, Breadcrumb, Crumb, CrumbItem, Icon, NavItem, SettingsCategory, SettingsList,
};
use veelume_kit::{Breakpoint, tokens};

use crate::{AppParts, pages, settings_snapshot, update_settings};

/// Where the frame is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    /// One of the app's destinations, by id.
    Destination(SharedString),
    /// The settings section, on a category by id (an unknown or empty id: the first).
    Settings(SharedString),
}

impl Route {
    pub fn destination(id: impl Into<SharedString>) -> Self {
        Self::Destination(id.into())
    }

    pub fn settings(id: impl Into<SharedString>) -> Self {
        Self::Settings(id.into())
    }

    /// `<destination>`, `settings` or `settings/<category>`, as `--route` takes it.
    pub fn parse(text: &str) -> Option<Self> {
        match text.split_once('/') {
            Some(("settings", category)) if !category.contains('/') => {
                Some(Self::settings(category.to_string()))
            }
            Some(_) => None,
            None if text == SETTINGS_ITEM => Some(Self::settings("")),
            None if !text.is_empty() => Some(Self::destination(text.to_string())),
            None => None,
        }
    }

    /// The route as [`Route::parse`] reads it: the sidebar's and the breadcrumb's ids.
    pub fn path(&self) -> String {
        match self {
            Route::Destination(id) => id.to_string(),
            Route::Settings(id) if id.is_empty() => SETTINGS_ITEM.to_string(),
            Route::Settings(id) => format!("{SETTINGS_ITEM}/{id}"),
        }
    }
}

/// The sidebar id of the settings item, also its route; app ids cannot take it (see
/// `AppParts::validate`).
pub(crate) const SETTINGS_ITEM: &str = "settings";

/// The settings list's width beside a settings page.
const SETTINGS_LIST_WIDTH: f32 = 300.;

pub struct Frame {
    parts: Rc<AppParts>,
    route: Route,
    views: HashMap<Route, AnyView>,
    backdrop: Backdrop,
}

impl Frame {
    /// On the app's first destination.
    pub fn new(parts: Rc<AppParts>) -> Self {
        let first = parts
            .destinations
            .first()
            .map(|d| d.item.id.clone())
            .unwrap_or_default();
        Self {
            parts,
            route: Route::Destination(first),
            views: HashMap::new(),
            backdrop: Backdrop::Ground,
        }
    }

    /// What shows behind the title bar and sidebar; the window was opened with it.
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<'_, Self>) {
        self.route = route;
        cx.notify();
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    /// Go where a sidebar item or a crumb points (their ids are route paths). The
    /// Settings item keeps the category shown, if settings already show.
    fn go(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        let Some(route) = Route::parse(id) else {
            tracing::warn!(%id, "no page for this id");
            return;
        };
        if route == Route::settings("") && matches!(self.route, Route::Settings(_)) {
            return;
        }
        self.navigate(route, cx);
    }

    fn settings_categories(&self) -> Vec<SettingsCategory> {
        self.parts
            .settings
            .iter()
            .map(|page| page.category.clone())
            .chain(pages::categories())
            .collect()
    }

    /// `route` with a settings category that exists (the first for an unknown one).
    fn resolve(&self, route: &Route) -> Route {
        match route {
            Route::Settings(id) => {
                let categories = self.settings_categories();
                if categories.iter().any(|c| &c.id == id) {
                    route.clone()
                } else {
                    Route::Settings(categories.first().map(|c| c.id.clone()).unwrap_or_default())
                }
            }
            Route::Destination(_) => route.clone(),
        }
    }

    /// The view for `route` (resolved), built on first visit and kept while the frame
    /// lives; `None` for a destination the app does not have.
    pub fn view(
        &mut self,
        route: &Route,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyView> {
        let route = self.resolve(route);
        if let Some(view) = self.views.get(&route) {
            return Some(view.clone());
        }
        let view = match &route {
            Route::Settings(id) => {
                match self.parts.settings.iter().find(|p| &p.category.id == id) {
                    Some(page) => (page.build)(window, cx),
                    None => pages::build(id, window, cx)?,
                }
            }
            Route::Destination(id) => {
                let destination = self.parts.destinations.iter().find(|d| &d.item.id == id)?;
                (destination.build)(window, cx)
            }
        };
        self.views.insert(route, view.clone());
        Some(view)
    }

    fn nav_items(&self) -> Vec<NavItem> {
        self.parts
            .destinations
            .iter()
            .map(|d| d.item.clone())
            .collect()
    }

    fn footer_items() -> Vec<NavItem> {
        vec![NavItem::new(SETTINGS_ITEM, "Settings", Icon::Settings)]
    }

    /// Where you are, each crumb switching to its siblings: the destination; or
    /// Settings and its category.
    fn crumbs(&self, route: &Route) -> Vec<Crumb> {
        let sections: Vec<CrumbItem> = self
            .nav_items()
            .into_iter()
            .chain(Self::footer_items())
            .map(|item| CrumbItem::new(item.id, item.label))
            .collect();
        let section = |id: &str, label: SharedString| {
            Crumb::new(id.to_string(), label).siblings(sections.clone())
        };
        match route {
            Route::Destination(id) => {
                let label = self
                    .parts
                    .destinations
                    .iter()
                    .find(|d| &d.item.id == id)
                    .map_or_else(|| id.clone(), |d| d.item.label.clone());
                vec![section(id, label)]
            }
            Route::Settings(id) => {
                let categories = self.settings_categories();
                let label = categories
                    .iter()
                    .find(|c| &c.id == id)
                    .map(|c| c.label.clone())
                    .unwrap_or_default();
                let siblings = categories
                    .into_iter()
                    .map(|c| CrumbItem::new(Route::Settings(c.id).path(), c.label))
                    .collect();
                vec![
                    section(SETTINGS_ITEM, "Settings".into()),
                    Crumb::new(route.path(), label).siblings(siblings),
                ]
            }
        }
    }

    /// Settings: their list beside the page; on a phone's width the page alone (the
    /// title bar's crumb switches it).
    fn settings_body(
        &self,
        category: &SharedString,
        page: Option<AnyView>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if Breakpoint::of(window) == Breakpoint::Compact {
            return div().size_full().children(page).into_any_element();
        }
        let list = SettingsList::new("Settings", self.settings_categories())
            .active(category.clone())
            .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                this.navigate(Route::Settings(id.clone()), cx)
            }));
        div()
            .flex()
            .size_full()
            .child(
                div()
                    .w(px(SETTINGS_LIST_WIDTH))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(tokens(cx).color.role.divider)
                    .child(list),
            )
            .child(div().flex_1().min_w_0().h_full().children(page))
            .into_any_element()
    }
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let route = self.resolve(&self.route.clone());
        let page = self.view(&route, window, cx);
        let (selected, body) = match &route {
            Route::Destination(id) => (
                id.clone(),
                div().size_full().children(page).into_any_element(),
            ),
            Route::Settings(category) => (
                SETTINGS_ITEM.into(),
                self.settings_body(category, page, window, cx),
            ),
        };
        let frame = cx.entity().downgrade();
        let crumbs = Breadcrumb::new("crumbs", self.crumbs(&route)).on_select(
            move |_, id: &SharedString, _, cx: &mut App| {
                frame.update(cx, |frame, cx| frame.go(id, cx)).ok();
            },
        );
        AppFrame::new("shell-frame")
            .backdrop(self.backdrop)
            .breadcrumb(crumbs)
            .nav(self.nav_items(), Self::footer_items())
            .selected(selected)
            .collapsed(settings_snapshot(cx).sidebar_collapsed)
            .on_select(cx.listener(|this, id: &SharedString, _, cx| this.go(id, cx)))
            .on_collapse(|collapsed: &bool, window, cx| {
                let collapsed = *collapsed;
                update_settings(Some(window), cx, |s| s.sidebar_collapsed = collapsed);
            })
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use veelume_kit::gpui::assets::IconName;
    use veelume_kit::gpui::{self, EmptyView, TestAppContext};

    use super::*;
    use crate::{Destination, SettingsPage};

    #[test]
    fn routes_parse() {
        assert_eq!(
            Route::parse("dashboard"),
            Some(Route::destination("dashboard"))
        );
        assert_eq!(Route::parse("settings"), Some(Route::settings("")));
        assert_eq!(
            Route::parse("settings/api-key"),
            Some(Route::settings("api-key"))
        );
        assert_eq!(
            Route::parse("settingsfoo"),
            Some(Route::destination("settingsfoo"))
        );
        assert_eq!(Route::parse("settings/a/b"), None);
        assert_eq!(Route::parse("other/x"), None);
        assert_eq!(Route::parse(""), None);
    }

    #[test]
    fn paths_parse_back_to_their_routes() {
        for route in [
            Route::destination("dashboard"),
            Route::settings(""),
            Route::settings("api-key"),
        ] {
            assert_eq!(Route::parse(&route.path()), Some(route));
        }
    }

    #[gpui::test]
    fn views_are_built_once_per_route_and_unknown_categories_fall_back(cx: &mut TestAppContext) {
        let built = Rc::new(Cell::new(0));
        let counter = built.clone();
        let parts = Rc::new(AppParts {
            destinations: vec![Destination::new(
                NavItem::new("home", "Home", IconName::House),
                move |_, cx| {
                    counter.set(counter.get() + 1);
                    cx.new(|_| EmptyView).into()
                },
            )],
            settings: vec![SettingsPage::new(
                SettingsCategory::new("account", "Account", IconName::KeyRound),
                |_, cx| cx.new(|_| EmptyView).into(),
            )],
        });
        let frame = cx.new(|_| Frame::new(parts));
        let window = cx.add_window(|_, _| EmptyView);
        window
            .update(cx, |_, window, cx| {
                frame.update(cx, |frame, cx| {
                    assert_eq!(frame.route(), &Route::destination("home"));
                    assert!(
                        frame
                            .view(&Route::destination("home"), window, cx)
                            .is_some()
                    );
                    assert!(
                        frame
                            .view(&Route::destination("home"), window, cx)
                            .is_some()
                    );
                    assert!(
                        frame
                            .view(&Route::destination("nowhere"), window, cx)
                            .is_none()
                    );
                    // An unknown category resolves to the first one, the app's.
                    assert!(frame.view(&Route::settings("gone"), window, cx).is_some());
                    assert!(frame.views.contains_key(&Route::settings("account")));
                    // The shell's own pages come after the app's.
                    assert!(
                        frame
                            .view(&Route::settings("desktop"), window, cx)
                            .is_some()
                    );
                });
            })
            .unwrap();
        assert_eq!(built.get(), 1, "a visited destination is kept, not rebuilt");
    }
}
