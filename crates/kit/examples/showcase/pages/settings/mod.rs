//! Settings: the category list and one small page per category.

mod appearance;
mod pricing;
mod profile;
mod shortcuts;
#[cfg(debug_assertions)]
mod simulate;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyView, App, Window};
use veelume_kit::parts::{Icon, SettingsCategory};

use crate::route::SettingsPage;

/// A settings page's name.
pub fn label(page: SettingsPage) -> &'static str {
    describe(page).0
}

/// The categories of this build, as the settings list shows them.
pub fn categories() -> Vec<SettingsCategory> {
    SettingsPage::all()
        .into_iter()
        .map(|page| {
            let (label, icon, description) = describe(page);
            SettingsCategory::new(page.id(), label, icon).description(description)
        })
        .collect()
}

/// A page's name, icon and what it holds.
fn describe(page: SettingsPage) -> (&'static str, Icon, &'static str) {
    match page {
        SettingsPage::Profile => ("Workshop profile", Icon::Company, "Name and address"),
        SettingsPage::Pricing => ("Pricing", Icon::Money, "Rates and suggested prices"),
        SettingsPage::Shortcuts => ("Keyboard shortcuts", Icon::Menu, "Every command's keys"),
        SettingsPage::Appearance => ("Appearance", Icon::Appearance, "Theme and density"),
        SettingsPage::Simulate => (
            "Simulate",
            Icon::Developer,
            "Latency, failures, permissions",
        ),
    }
}

/// The view for a settings page.
pub fn build(page: SettingsPage, window: &mut Window, cx: &mut App) -> AnyView {
    match page {
        SettingsPage::Profile => cx.new(|cx| profile::ProfilePage::new(window, cx)).into(),
        SettingsPage::Pricing => cx.new(|cx| pricing::PricingPage::new(window, cx)).into(),
        SettingsPage::Shortcuts => cx.new(|_| shortcuts::ShortcutsPage).into(),
        SettingsPage::Appearance => cx.new(|_| appearance::AppearancePage).into(),
        #[cfg(debug_assertions)]
        SettingsPage::Simulate => cx.new(simulate::SimulatePage::new).into(),
        // Release builds do not list it; `SettingsPage::parse` refuses it there.
        #[cfg(not(debug_assertions))]
        SettingsPage::Simulate => cx.new(|_| shortcuts::ShortcutsPage).into(),
    }
}
