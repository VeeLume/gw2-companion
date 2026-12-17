//! The Keyboard shortcuts page: every registered shortcut, grouped, its keystroke in
//! key caps, with a search over names, descriptions, groups and keys. Built from the
//! registry, so it lists what is bound. A settings page: an app (or the shell) lists
//! [`shortcuts_category`] with [`shortcuts_view`] beside its other settings pages.

use super::key_caps;
use super::keys::KeyNames;
use super::keys::binding_keys;
use super::registry::{Shortcut, group_title, shortcuts};
use crate::gpui::assets::IconName;
use crate::gpui::component::input::{InputEvent, InputState};
use crate::gpui::prelude::*;
use crate::gpui::{AnyView, App, Context, Entity, SharedString, Subscription, Window, div};
#[cfg(test)]
use crate::l10n::Texts;
use crate::l10n::kt;
use crate::parts::{
    SettingsCategory, TextField, empty_state, settings_page, settings_row, settings_section,
};
use crate::space;

/// The page's id among the settings pages (`settings/keyboard`).
pub const SHORTCUTS_PAGE: &str = "keyboard";

/// The page's entry in a settings list, in the locale's words: build the list in a
/// render, or again when the locale changes.
pub fn shortcuts_category(cx: &App) -> SettingsCategory {
    SettingsCategory::new(
        SHORTCUTS_PAGE,
        kt!(cx, "kit-shortcuts-title"),
        IconName::Keyboard,
    )
    .description(kt!(cx, "kit-shortcuts-description"))
}

/// The page's view, for a settings page's factory.
pub fn shortcuts_view(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ShortcutsPage::new(window, cx)).into()
}

/// The shortcuts grouped as the page lists them: groups in the order they were first
/// registered, shortcuts in registration order, only those matching `query` (in
/// their name, description, group or keystroke text, ignoring case). Groups are named
/// by their heading in `names`' locale ([`group_title`]).
pub fn shortcut_groups(
    all: &[Shortcut],
    query: &str,
    names: &KeyNames,
) -> Vec<(SharedString, Vec<Shortcut>)> {
    let t = names.texts();
    let query = query.trim().to_lowercase();
    let mut groups: Vec<(SharedString, Vec<Shortcut>)> = Vec::new();
    for shortcut in all {
        let matches = query.is_empty()
            || [
                Some(shortcut.name().clone()),
                shortcut.description_text().cloned(),
                Some(group_title(shortcut.group_name(), t)),
                Some(shortcut.keystroke_text(names)),
            ]
            .into_iter()
            .flatten()
            .any(|text| text.to_lowercase().contains(&query));
        if !matches {
            continue;
        }
        let title = group_title(shortcut.group_name(), t);
        match groups.iter_mut().find(|(g, _)| *g == title) {
            Some((_, list)) => list.push(shortcut.clone()),
            None => groups.push((title, vec![shortcut.clone()])),
        }
    }
    groups
}

/// The Keyboard shortcuts page.
pub struct ShortcutsPage {
    search: Entity<InputState>,
    titled: bool,
    _search: Subscription,
}

impl ShortcutsPage {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let placeholder = kt!(cx, "kit-shortcuts-search");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            search,
            titled: true,
            _search: subscription,
        }
    }

    /// Without its own title, where its container names it (the side sheet Ctrl+/
    /// opens has the title already).
    pub fn without_title(mut self) -> Self {
        self.titled = false;
        self
    }

    /// Search for `query`, as if typed.
    pub fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.search
            .update(cx, |s, cx| s.set_value(query.to_string(), window, cx));
        cx.notify();
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        crate::l10n::sync_placeholder(&self.search, kt!(cx, "kit-shortcuts-search"), window, cx);
        let query = self.search.read(cx).value();
        let names = KeyNames::of(cx);
        let groups = shortcut_groups(&shortcuts(cx), &query, &names);
        let empty = groups.is_empty();
        let sections: Vec<_> = groups
            .into_iter()
            .enumerate()
            .map(|(ix, (group, list))| {
                settings_section(Some(group), None, ix == 0, cx).children(list.iter().map(|s| {
                    let caps = binding_keys(s.typed_keystrokes(), &names)
                        .map(|strokes| key_caps(&strokes).into_any_element())
                        .unwrap_or_else(|| div().child(s.keystrokes().clone()).into_any_element());
                    settings_row(s.name().clone(), s.description_text().cloned(), caps, cx)
                }))
            })
            .collect();
        let content = div()
            .flex()
            .flex_col()
            .gap(space::S16)
            .child(TextField::new(&self.search))
            .when(empty, |el| {
                el.child(empty_state(
                    kt!(cx, "kit-shortcuts-none-title"),
                    kt!(cx, "kit-shortcuts-none-body"),
                    cx,
                ))
            })
            .children(sections);
        if self.titled {
            settings_page(kt!(cx, "kit-shortcuts-title"), None, content, cx)
                .debug_selector(|| "shortcuts-page-titled".into())
                .into_any_element()
        } else {
            div()
                .id("shortcuts-page")
                .debug_selector(|| "shortcuts-page-untitled".into())
                .size_full()
                .overflow_y_scroll()
                .child(content)
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::actions;

    actions!(shortcuts_page_test, [Search, Next, Previous, Rename]);

    fn sample() -> Vec<Shortcut> {
        vec![
            Shortcut::new(Search, "ctrl-k", "Search everything"),
            Shortcut::new(Next, "f6", "Next region")
                .group("Navigation")
                .description("Move focus to the next part of the window."),
            Shortcut::new(Previous, "shift-f6", "Previous region").group("Navigation"),
            Shortcut::new(Rename, "f2", "Rename the order").group("Orders"),
        ]
    }

    fn names(groups: &[(SharedString, Vec<Shortcut>)]) -> Vec<(String, Vec<String>)> {
        groups
            .iter()
            .map(|(g, l)| {
                (
                    g.to_string(),
                    l.iter().map(|s| s.name().to_string()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn groups_keep_registration_order() {
        let groups = shortcut_groups(&sample(), "", &KeyNames::plain(Texts::default()));
        let groups = names(&groups);
        assert_eq!(groups[0].0, "General");
        assert_eq!(
            groups[1],
            (
                "Navigation".into(),
                vec!["Next region".into(), "Previous region".into()]
            )
        );
        assert_eq!(groups[2].0, "Orders");
    }

    #[test]
    fn search_reads_names_descriptions_and_keys() {
        assert_eq!(
            names(&shortcut_groups(
                &sample(),
                "rename",
                &KeyNames::plain(Texts::default())
            ))[0]
                .1,
            vec!["Rename the order"]
        );
        assert_eq!(
            names(&shortcut_groups(
                &sample(),
                "focus",
                &KeyNames::plain(Texts::default())
            ))[0]
                .1,
            vec!["Next region"]
        );
        // The key as written on the page.
        assert_eq!(
            names(&shortcut_groups(
                &sample(),
                "shift+f6",
                &KeyNames::plain(Texts::default())
            ))[0]
                .1,
            vec!["Previous region"]
        );
        assert!(
            shortcut_groups(
                &sample(),
                "nothing like it",
                &KeyNames::plain(Texts::default())
            )
            .is_empty()
        );
    }
}
