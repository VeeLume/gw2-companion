//! Settings → API key: save a key (validated first) and test the saved one.

use gw2_core::key::{KeyCheck, WANTED, permission_name};
use veelume_kit::gpui::component::input::{InputEvent, InputState};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, AsyncApp, Context, Entity, Subscription, WeakEntity, Window, div, px,
};
use veelume_kit::parts::{
    Button, ButtonSize, ButtonVariant, TextField, Tone, settings_page, settings_row,
    settings_section, status_text, text_field_state,
};

use crate::core;

/// What is running, so its button can show it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Saving,
    Testing,
}

enum Status {
    Idle,
    Busy(Action),
    Checked(KeyCheck, &'static str),
    Failed(String),
}

pub struct ApiKeyPage {
    key: Entity<InputState>,
    status: Status,
    _key_events: Subscription,
}

impl ApiKeyPage {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let placeholder = if core(cx).has_key() {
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
        Self {
            key,
            status: Status::Idle,
            _key_events: key_events,
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let value = self.key.read(cx).value().to_string();
        if value.trim().is_empty() || matches!(self.status, Status::Busy(_)) {
            return;
        }
        self.status = Status::Busy(Action::Saving);
        let saving = core(cx).set_api_key(value);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let result = saving.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(check) => {
                        this.key.update(cx, |key, cx| {
                            key.set_value("", window, cx);
                            key.set_placeholder("Replace the saved key", window, cx);
                        });
                        this.status = Status::Checked(check, "API key validated and saved.");
                    }
                    Err(error) => this.status = Status::Failed(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn test(&mut self, cx: &mut Context<'_, Self>) {
        self.status = Status::Busy(Action::Testing);
        let testing = core(cx).test_connection();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = testing.await;
            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(check) => Status::Checked(check, "The saved key works."),
                    Err(error) => Status::Failed(error.to_string()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn status(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        match &self.status {
            Status::Idle if core(cx).has_key() => {
                vec![status_text(Tone::Muted, "A key is saved.", cx).into_any_element()]
            }
            Status::Idle => Vec::new(),
            Status::Busy(_) => Vec::new(),
            Status::Failed(message) => {
                vec![status_text(Tone::Destructive, message.clone(), cx).into_any_element()]
            }
            Status::Checked(check, headline) => {
                let mut lines = vec![
                    status_text(Tone::Success, *headline, cx).into_any_element(),
                    status_text(
                        Tone::Muted,
                        format!(
                            "The key \"{}\" belongs to {}.",
                            check.key_name, check.account
                        ),
                        cx,
                    )
                    .into_any_element(),
                ];
                if !check.missing.is_empty() {
                    let missing: Vec<String> = check.missing.iter().map(permission_name).collect();
                    lines.push(
                        status_text(
                            Tone::Warning,
                            format!(
                                "The key lacks {}; those parts of the app stay empty.",
                                missing.join(", ")
                            ),
                            cx,
                        )
                        .into_any_element(),
                    );
                }
                lines
            }
        }
    }
}

impl Render for ApiKeyPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let busy = matches!(self.status, Status::Busy(_));
        let running = |action| matches!(self.status, Status::Busy(a) if a == action);
        let empty = self.key.read(cx).value().trim().is_empty();
        let field = div()
            .flex()
            .gap(px(8.))
            .w(px(384.))
            .child(TextField::new(&self.key))
            .child(
                Button::new("save-key", "Save")
                    .size(ButtonSize::Field)
                    .loading(running(Action::Saving))
                    .disabled(busy || empty)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let section = settings_section(None, None, true, cx)
            .child(settings_row(
                "API key",
                Some(permissions_hint().into()),
                field,
                cx,
            ))
            .child(settings_row(
                "Connection",
                Some("Check the saved key against the GW2 API.".into()),
                Button::new("test-key", "Test connection")
                    .variant(ButtonVariant::Outline)
                    .loading(running(Action::Testing))
                    .disabled(busy || !core(cx).has_key())
                    .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
                cx,
            ));
        settings_page(
            "API key",
            None,
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(section)
                .children(self.status(cx)),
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
