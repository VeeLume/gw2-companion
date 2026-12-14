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
use veelume_kit::parts::{page, page_heading, placeholder};

/// A destination that arrives with a later milestone.
pub struct Placeholder {
    pub title: &'static str,
    pub body: &'static str,
}

impl Render for Placeholder {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(page(cx).child(page_heading(self.title)).child(placeholder(
                "Coming soon",
                self.body,
                cx,
            )))
    }
}
