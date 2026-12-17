//! Settings, API key: save a key (validated first), and what the saved one is: whose
//! account, by which name, and which permissions it lacks. That check runs when the
//! page opens with a key saved, after a save, and on Test connection.

use gw2_core::key::{KeyCheck, WANTED, permission_name};
use veelume_kit::format::{Format, Formatted};
use veelume_kit::gpui::component::input::{InputEvent, InputState};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AsyncApp, Context, Entity, Subscription, Task, WeakEntity, Window, div, px,
};
use veelume_kit::overlay::Toast;
use veelume_kit::parts::{
    Button, ButtonSize, ButtonVariant, Fact, LoadState, Problem, TextField, Tone, facts,
    settings_page, settings_row, settings_section, skeleton_facts, status_text, text_field_state,
};
use veelume_kit::space;

use crate::core;

pub struct ApiKeyPage {
    key: Entity<InputState>,
    saving: bool,
    /// Why the last save failed, in the error's words.
    save_error: Option<String>,
    /// The saved key's check; `None` until one runs.
    check: Option<LoadState<KeyCheck>>,
    _check: Task<()>,
    _key_events: Subscription,
}

impl ApiKeyPage {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let saved = core(cx).has_key();
        let placeholder = if saved {
            "Replace the saved key"
        } else {
            "Paste your API key"
        };
        let key = text_field_state(placeholder, true, window, cx);
        let key_events = cx.subscribe_in(
            &key,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.save(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        let mut page = Self {
            key,
            saving: false,
            save_error: None,
            check: None,
            _check: Task::ready(()),
            _key_events: key_events,
        };
        if saved {
            page.test(cx);
        }
        page
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let value = self.key.read(cx).value().to_string();
        if value.trim().is_empty() || self.saving {
            return;
        }
        self.saving = true;
        self.save_error = None;
        // A test of the old key still running (the one the page starts on opening)
        // would finish after this save and show the old key's name and account over
        // the new one's: drop it, and with it the check it was filling. (Not covered by
        // a test: a save validates the key against the live API.)
        self._check = Task::ready(());
        if self.check.as_ref().is_some_and(|c| c.load().is_waiting()) {
            self.check = None;
        }
        let saving = core(cx).set_api_key(value);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = saving.await;
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match result {
                    Ok(check) => {
                        this.key.update(cx, |key, cx| {
                            key.set_value("", window, cx);
                            key.set_placeholder("Replace the saved key", window, cx);
                        });
                        this.check = Some(LoadState::ready(check, Format::of(cx).now()));
                        Toast::new("API key validated and saved.").show(window, cx);
                    }
                    Err(error) => {
                        this.save_error = Some(error.to_string());
                        // The old key is still saved: check it again if its check was
                        // dropped for this save.
                        if this.check.is_none() && core(cx).has_key() {
                            this.test(cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn test(&mut self, cx: &mut Context<'_, Self>) {
        self.check.get_or_insert_with(LoadState::new).start(cx);
        let testing = core(cx).test_connection();
        self._check = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = testing.await;
            this.update(cx, |this, cx| {
                let result = result.map_err(|error| Problem::from_error(&error));
                if let Some(check) = &mut this.check {
                    check.finish(result, cx);
                }
            })
            .ok();
        });
    }

    /// The saved key: a row to test it, then what the last check found.
    fn saved_key(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let has_key = core(cx).has_key();
        let testing = self
            .check
            .as_ref()
            .is_some_and(|check| check.load().is_waiting());
        let section =
            settings_section(Some("Saved key".into()), None, false, cx).child(settings_row(
                "Connection",
                Some(
                    if has_key {
                        "Check the saved key against the GW2 API."
                    } else {
                        "No key is saved yet."
                    }
                    .into(),
                ),
                Button::new("test-key", "Test connection")
                    .variant(ButtonVariant::Outline)
                    .loading(testing)
                    .disabled(!has_key || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
                cx,
            ));
        let Some(check) = self.check.as_ref().filter(|_| has_key) else {
            return section;
        };
        let parts = check
            .view("key-check")
            .data(|check| facts(check_facts(check, &Format::of(cx)), cx))
            .skeleton(|| skeleton_facts(3))
            .on_retry(cx.listener(|this, _, _, cx| this.test(cx)))
            .render_parts(cx);
        section.child(parts.body).children(parts.status)
    }
}

/// The key's name, its account, and the permissions it lacks (those parts of the app
/// stay empty) or that it has them all.
fn check_facts(check: &KeyCheck, f: &Format) -> Vec<Fact> {
    let permissions = if check.missing.is_empty() {
        let mut all = Formatted::from("All granted");
        all.tone = Tone::Good;
        Fact::new("Permissions", all)
    } else {
        let names: Vec<String> = check.missing.iter().map(permission_name).collect();
        let mut missing = f.list(&names);
        missing.tone = Tone::Warn;
        Fact::new("Missing permissions", missing)
    };
    vec![
        Fact::new("Key name", check.key_name.clone()),
        Fact::new("Account", check.account.clone()),
        permissions,
    ]
}

impl Render for ApiKeyPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let empty = self.key.read(cx).value().trim().is_empty();
        let field = div()
            .flex()
            .gap(space::S8)
            .w(px(384.))
            .child(TextField::new(&self.key))
            .child(
                Button::new("save-key", "Save")
                    .size(ButtonSize::Field)
                    .loading(self.saving)
                    .disabled(self.saving || empty)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let key = settings_section(None, None, true, cx)
            .child(settings_row(
                "API key",
                Some(permissions_hint().into()),
                field,
                cx,
            ))
            .children(
                self.save_error
                    .clone()
                    .map(|message| status_text(Tone::Bad, message, cx)),
            );
        let saved = self.saved_key(cx);
        settings_page(
            "API key",
            None,
            div().flex().flex_col().child(key).child(saved),
            cx,
        )
    }
}

/// Where to create a key, and with which permissions (from [`WANTED`]).
fn permissions_hint() -> String {
    let names: Vec<String> = WANTED.iter().map(permission_name).collect();
    let (last, rest) = names.split_last().expect("WANTED is not empty");
    format!(
        "Create one at account.arena.net/applications with the permissions {} and {last}.",
        rest.join(", ")
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_hint_names_every_wanted_permission() {
        assert_eq!(
            super::permissions_hint(),
            "Create one at account.arena.net/applications with the permissions account, \
             characters, inventories, progression, tradingpost, unlocks and wallet."
        );
    }
}
