//! The app's screens.

mod api_key;
mod dashboard;

/// The ids of pages other code links to.
pub mod ids {
    pub const DASHBOARD: &str = "dashboard";
    pub const API_KEY: &str = "api-key";
}

pub use api_key::ApiKeyPage;
pub use dashboard::DashboardView;

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{Context, Window};
use veelume_kit::parts::{EmptyState, PageWidth, page_of, scroll_area};

/// A destination that arrives with a later milestone, as the user sees it.
pub struct ComingSoon {
    pub body: &'static str,
}

impl Render for ComingSoon {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        scroll_area("coming-soon").child(
            page_of(PageWidth::Centred, cx)
                .child(EmptyState::nothing_yet("coming-soon", "Coming soon").body(self.body)),
        )
    }
}
