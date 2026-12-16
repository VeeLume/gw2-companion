//! The frame every shell app shares: the nav rail, the app's destinations, and the
//! settings section (the app's categories, then the shell's own).

use std::collections::HashMap;
use std::rc::Rc;

use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyView, Context, SharedString, Window, div, px};
use veelume_kit::parts::{NavItem, NavRail, SettingsCategory, SettingsList, TypeScale as _};
use veelume_kit::tokens;

use crate::{AppParts, pages};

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
            None if text == "settings" => Some(Self::settings("")),
            None if !text.is_empty() => Some(Self::destination(text.to_string())),
            None => None,
        }
    }
}

/// The rail id of the settings item; app ids cannot take it (see `AppParts::validate`).
pub(crate) const SETTINGS_ITEM: &str = "veelume-shell:settings";

/// Window widths from which the rail shows labels (the Svelte shell's `large` class).
const LABELS_FROM: f32 = 1200.;

pub struct Frame {
    parts: Rc<AppParts>,
    route: Route,
    views: HashMap<Route, AnyView>,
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
        }
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<'_, Self>) {
        self.route = route;
        cx.notify();
    }

    pub fn route(&self) -> &Route {
        &self.route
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
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let show_labels = f32::from(window.viewport_size().width) >= LABELS_FROM;
        let items: Vec<NavItem> = self
            .parts
            .destinations
            .iter()
            .map(|d| d.item.clone())
            .collect();
        let route = self.resolve(&self.route.clone());
        let page = self.view(&route, window, cx);
        let (active, body) = match route {
            Route::Destination(id) => (
                id,
                page.map(|v| div().size_full().child(v).into_any_element()),
            ),
            Route::Settings(category) => {
                let list = SettingsList::new("Settings", self.settings_categories())
                    .active(category)
                    .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                        this.navigate(Route::Settings(id.clone()), cx)
                    }));
                let body = div()
                    .flex()
                    .size_full()
                    .child(
                        div()
                            .w(px(320.))
                            .flex_none()
                            .h_full()
                            .border_r_1()
                            .border_color(c.border)
                            .child(list),
                    )
                    .child(div().flex_1().min_w_0().h_full().children(page))
                    .into_any_element();
                (SETTINGS_ITEM.into(), Some(body))
            }
        };
        let brand = div()
            .px(px(12.))
            .truncate()
            .type_sm()
            .semibold()
            .text_color(c.primary)
            .child(crate::spec(cx).name);
        div()
            .flex()
            .size_full()
            .type_root(cx)
            .bg(c.background)
            .text_color(c.foreground)
            .child(
                NavRail::new(items)
                    .footer(vec![NavItem::new(
                        SETTINGS_ITEM,
                        "Settings",
                        IconName::Settings,
                    )])
                    .active(active)
                    .show_labels(show_labels)
                    .header(brand)
                    .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                        let route = if id.as_ref() == SETTINGS_ITEM {
                            match &this.route {
                                Route::Settings(_) => return,
                                _ => Route::settings(""),
                            }
                        } else {
                            Route::Destination(id.clone())
                        };
                        this.navigate(route, cx);
                    })),
            )
            .child(div().flex_1().min_w_0().h_full().children(body))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use veelume_kit::gpui::{self, EmptyView, TestAppContext};
    use veelume_kit::parts::SettingsCategory;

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
