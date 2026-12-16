//! Workshop profile: a form saved together. Save is offered once something changed;
//! Discard puts back what is saved.

use veelume_kit::gpui::component::input::{InputEvent, InputState};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AsyncWindowContext, Context, Entity, Subscription, Task, WeakEntity, Window, div,
};
use veelume_kit::parts::{
    Button, ButtonVariant, TextField, Tone, settings_page, settings_row, settings_section,
    skeleton_rows, status_text, text_field_state,
};
use veelume_kit::space;

use crate::backend::{backend, changed};
use crate::model::WorkshopProfile;
use crate::pages::{Load, failure, pending};

pub struct ProfilePage {
    saved: Load<WorkshopProfile>,
    name: Entity<InputState>,
    address: Entity<InputState>,
    email: Entity<InputState>,
    saving: bool,
    message: Option<(Tone, String)>,
    _load: Task<()>,
    _fields: Vec<Subscription>,
}

impl ProfilePage {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let name = text_field_state("The workshop's name", false, window, cx);
        let address = text_field_state("Street and town", false, window, cx);
        let email = text_field_state("Where customers write to", false, window, cx);
        // Re-render as the user types, so Save and Discard follow what changed.
        let fields = [&name, &address, &email]
            .into_iter()
            .map(|field| {
                cx.subscribe(field, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .collect();
        let mut page = Self {
            saved: Load::Loading,
            name,
            address,
            email,
            saving: false,
            message: None,
            _load: Task::ready(()),
            _fields: fields,
        };
        page.load(window, cx);
        page
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.saved = Load::Loading;
        let request = backend(cx).profile();
        self._load = cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = request.await;
                this.update_in(cx, |this, window, cx| {
                    if let Ok(profile) = &result {
                        this.fill(profile, window, cx);
                    }
                    this.saved = result.into();
                    cx.notify();
                })
                .ok();
            },
        );
        cx.notify();
    }

    /// Put `profile` into the fields.
    fn fill(&self, profile: &WorkshopProfile, window: &mut Window, cx: &mut Context<'_, Self>) {
        for (field, value) in [
            (&self.name, &profile.name),
            (&self.address, &profile.address),
            (&self.email, &profile.email),
        ] {
            field.update(cx, |field, cx| field.set_value(value.clone(), window, cx));
        }
    }

    /// The fields' values: name, address, email.
    fn values(&self, cx: &Context<'_, Self>) -> [String; 3] {
        [&self.name, &self.address, &self.email].map(|f| f.read(cx).value().trim().to_string())
    }

    fn dirty(&self, cx: &Context<'_, Self>) -> bool {
        self.saved.ready().is_some_and(|saved| {
            self.values(cx)
                != [
                    saved.name.clone(),
                    saved.address.clone(),
                    saved.email.clone(),
                ]
        })
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let [name, address, email] = self.values(cx);
        if !email.is_empty() && !email.contains('@') {
            self.message = Some((
                Tone::Destructive,
                "The email address needs an @, like hello@example.com.".into(),
            ));
            cx.notify();
            return;
        }
        self.saving = true;
        self.message = None;
        let request = backend(cx).update_profile(move |p| {
            p.name = name;
            p.address = address;
            p.email = email;
        });
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = request.await;
                this.update_in(cx, |this, window, cx| {
                    this.saving = false;
                    match result {
                        Ok(profile) => {
                            this.fill(&profile, window, cx);
                            this.saved = Load::Ready(profile);
                            this.message = Some((Tone::Success, "Profile saved.".into()));
                            changed(cx);
                        }
                        Err(error) => this.message = Some((Tone::Destructive, error.to_string())),
                    }
                    cx.notify();
                })
                .ok();
            },
        )
        .detach();
        cx.notify();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(saved) = self.saved.ready().cloned() {
            self.fill(&saved, window, cx);
        }
        self.message = None;
        cx.notify();
    }
}

impl Render for ProfilePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let dirty = self.dirty(cx);
        let actions = matches!(self.saved, Load::Ready(_)).then(|| {
            div()
                .flex()
                .gap(space::S8)
                .child(
                    Button::new("profile-discard", "Discard")
                        .variant(ButtonVariant::Ghost)
                        .disabled(!dirty || self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.discard(window, cx))),
                )
                .child(
                    Button::new("profile-save", "Save")
                        .disabled(!dirty)
                        .loading(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                )
                .into_any_element()
        });
        let content = match &self.saved {
            Load::Loading => div().child(skeleton_rows(3)).into_any_element(),
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                failure(
                    "profile",
                    error,
                    move |window, cx| {
                        page.update(cx, |this, cx| this.load(window, cx)).ok();
                    },
                    cx,
                )
            }
            Load::Ready(_) => settings_section(None, None, true, cx)
                .child(settings_row(
                    "Name",
                    Some("On quotes and invoices.".into()),
                    div()
                        .w(veelume_kit::gpui::px(280.))
                        .child(TextField::new(&self.name)),
                    cx,
                ))
                .child(settings_row(
                    "Address",
                    Some("Where customers collect their furniture.".into()),
                    div()
                        .w(veelume_kit::gpui::px(280.))
                        .child(TextField::new(&self.address)),
                    cx,
                ))
                .child(settings_row(
                    "Email",
                    None,
                    div()
                        .w(veelume_kit::gpui::px(280.))
                        .child(TextField::new(&self.email)),
                    cx,
                ))
                .children(
                    self.message
                        .as_ref()
                        .map(|(tone, text)| status_text(*tone, text.clone(), cx)),
                )
                .into_any_element(),
        };
        settings_page(
            "Workshop profile",
            actions,
            div()
                .flex()
                .flex_col()
                .gap(space::S12)
                .child(content)
                .children(pending(
                    "Form: labelled fields with hints and validation beside each field, \
                     and a save bar that appears while something changed (the rows and \
                     header buttons here are interim)",
                    cx,
                )),
            cx,
        )
    }
}
