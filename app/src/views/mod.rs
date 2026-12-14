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
use veelume_kit::gpui::{Context, Window, div};
use veelume_kit::parts::{empty_state, page, page_heading};

/// A destination that arrives with a later milestone, as the user sees it.
pub struct ComingSoon {
    pub title: &'static str,
    pub body: &'static str,
}

impl Render for ComingSoon {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(page(cx).child(page_heading(self.title)).child(empty_state(
                "Coming soon",
                self.body,
                cx,
            )))
    }
}
