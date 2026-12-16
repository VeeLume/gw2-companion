//! The app root opens and renders every page, with data and with every page failing.

use chrono::{TimeZone as _, Utc};
use veelume_kit::gpui::{self, Entity, TestAppContext, VisualTestContext};

use crate::app::{Workbench, navigate};
use crate::backend::{Area, Backend, Revision, Simulate};
use crate::model::Data;
use crate::route::{Route, every_page};

fn open(
    cx: &mut TestAppContext,
    simulate: Simulate,
) -> (Entity<Workbench>, &mut VisualTestContext) {
    cx.update(|cx| {
        veelume_kit::init(cx);
        veelume_kit::format::set_locale(veelume_kit::format::Locale::En, cx);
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
    cx.add_window_view(|_, cx| Workbench::new(Route::Overview, cx))
}

/// Go to `route` the way a page does, let its requests answer, and draw a frame.
fn show(route: &Route, cx: &mut VisualTestContext) {
    let route = route.clone();
    cx.update(|_, cx| navigate(route, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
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
    cx.update(|_, cx| crate::backend::set_simulate(cx, |s| s.offline = true));
    for route in every_page() {
        show(&route, cx);
    }
}
