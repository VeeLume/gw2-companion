//! Settings: the category list and one page per category: the workshop profile (a
//! form saved together), pricing (saved as you go), the kit's keyboard shortcuts
//! page, appearance, and in debug builds the backend's switches.

mod appearance;
mod pricing;
mod profile;
#[cfg(debug_assertions)]
mod simulate;

pub use pricing::PricingPage;
#[cfg(test)]
pub use pricing::price_id;
pub use profile::ProfilePage;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyView, App, Window};
use veelume_kit::l10n::Texts;
use veelume_kit::parts::{Icon, SettingsCategory};

use crate::route::SettingsPage;

/// A settings page's name.
pub fn label(page: SettingsPage, t: Texts) -> String {
    describe(page, t).0
}

/// The categories of this build, as the settings list shows them.
pub fn categories(cx: &App) -> Vec<SettingsCategory> {
    let t = Texts::of(cx);
    SettingsPage::all()
        .into_iter()
        .map(|page| {
            let (label, icon, description) = describe(page, t);
            SettingsCategory::new(page.id(), label, icon).description(description)
        })
        .collect()
}

/// A page's name, icon and what it holds.
fn describe(page: SettingsPage, t: Texts) -> (String, Icon, String) {
    match page {
        SettingsPage::Profile => (
            tr!(t, "settings-profile"),
            Icon::Company,
            tr!(t, "settings-profile-description"),
        ),
        SettingsPage::Pricing => (
            tr!(t, "settings-pricing"),
            Icon::Money,
            tr!(t, "settings-pricing-description"),
        ),
        SettingsPage::Shortcuts => (
            tr!(t, "settings-shortcuts"),
            Icon::Menu,
            tr!(t, "settings-shortcuts-description"),
        ),
        SettingsPage::Appearance => (
            tr!(t, "settings-appearance"),
            Icon::Appearance,
            tr!(t, "settings-appearance-description"),
        ),
        SettingsPage::Simulate => (
            tr!(t, "settings-simulate"),
            Icon::Developer,
            tr!(t, "settings-simulate-description"),
        ),
    }
}

/// The view for a settings page.
pub fn build(page: SettingsPage, window: &mut Window, cx: &mut App) -> AnyView {
    match page {
        SettingsPage::Profile => cx.new(|cx| profile::ProfilePage::new(window, cx)).into(),
        SettingsPage::Pricing => cx.new(|cx| pricing::PricingPage::new(window, cx)).into(),
        // The kit's page, built from the shortcut registry.
        SettingsPage::Shortcuts => veelume_kit::keyboard::shortcuts_view(window, cx),
        SettingsPage::Appearance => cx.new(|_| appearance::AppearancePage).into(),
        #[cfg(debug_assertions)]
        SettingsPage::Simulate => cx.new(simulate::SimulatePage::new).into(),
        // Release builds do not list it; `SettingsPage::parse` refuses it there.
        #[cfg(not(debug_assertions))]
        SettingsPage::Simulate => veelume_kit::keyboard::shortcuts_view(window, cx),
    }
}
