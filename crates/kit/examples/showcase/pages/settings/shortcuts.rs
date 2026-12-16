//! Keyboard shortcuts: every command and its keys, once the keyboard part exists.

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{Context, Window, div};
use veelume_kit::parts::{empty_state, settings_page};

use crate::pages::pending;

pub struct ShortcutsPage;

impl Render for ShortcutsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let content = match pending(
            "Keyboard shortcuts: every command with its keys, grouped by page, from the \
             keyboard and command palette part",
            cx,
        ) {
            Some(placeholder) => placeholder.min_h(veelume_kit::gpui::px(240.)),
            None => empty_state(
                "No shortcuts yet",
                "Commands and their keys are listed here.",
                cx,
            ),
        };
        settings_page("Keyboard shortcuts", None, div().child(content), cx)
    }
}
