//! The frame every shell app shares: the nav rail, the app's destinations, and the
//! settings section (the app's categories, then the shell's own).

use std::collections::HashMap;
use std::rc::Rc;

use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyView, Context, SharedString, Subscription, Window, div, px};
use veelume_kit::parts::{NavItem, NavRail, SettingsCategory, SettingsList, TypeScale as _};
use veelume_kit::tokens;

use crate::{AppParts, pages};

/// Where the frame is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// One of the app's destinations, by id.
    Destination(SharedString),
    /// The settings section, on a category by id.
    Settings(SharedString),
}

/// Window widths from which the rail shows labels (the Svelte shell's `large` class).
const LABELS_FROM: f32 = 1200.;

pub struct Frame {
    parts: Rc<AppParts>,
    route: Route,
    views: HashMap<SharedString, AnyView>,
    _appearance: Subscription,
}

impl Frame {
    pub fn new(parts: Rc<AppParts>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let first = parts
            .destinations
            .first()
            .map(|d| d.item.id.clone())
            .unwrap_or_default();
        // A `System` scheme follows the OS while the window is open.
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            crate::apply_appearance(Some(window), cx);
        });
        Self {
            parts,
            route: Route::Destination(first),
            views: HashMap::new(),
            _appearance: appearance,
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

    /// The view for `key`, built on first visit and kept while the frame lives.
    fn view(
        &mut self,
        key: SharedString,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyView> {
        if let Some(view) = self.views.get(&key) {
            return Some(view.clone());
        }
        let view = if let Some(id) = key.strip_prefix("settings/") {
            match self
                .parts
                .settings
                .iter()
                .find(|p| p.category.id.as_ref() == id)
            {
                Some(page) => (page.build)(window, cx),
                None => pages::build(id, window, cx)?,
            }
        } else {
            let destination = self.parts.destinations.iter().find(|d| d.item.id == key)?;
            (destination.build)(window, cx)
        };
        self.views.insert(key, view.clone());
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
        let (active, body) = match self.route.clone() {
            Route::Destination(id) => {
                let view = self.view(id.clone(), window, cx);
                (
                    id,
                    view.map(|v| div().size_full().child(v).into_any_element()),
                )
            }
            Route::Settings(category) => {
                let categories = self.settings_categories();
                let category = if categories.iter().any(|c| c.id == category) {
                    category
                } else {
                    categories.first().map(|c| c.id.clone()).unwrap_or_default()
                };
                let page = self.view(format!("settings/{category}").into(), window, cx);
                let list = SettingsList::new("Settings", categories)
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
                ("settings".into(), Some(body))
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
            .bg(c.background)
            .text_color(c.foreground)
            .child(
                NavRail::new(items)
                    .footer(vec![NavItem::new(
                        "settings",
                        "Settings",
                        IconName::Settings,
                    )])
                    .active(active)
                    .show_labels(show_labels)
                    .header(brand)
                    .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                        let route = if id.as_ref() == "settings" {
                            match &this.route {
                                Route::Settings(_) => return,
                                _ => Route::Settings(SharedString::default()),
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
