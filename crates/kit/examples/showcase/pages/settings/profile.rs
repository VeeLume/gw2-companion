//! Workshop profile: a form saved together. Its bar counts the changes, with Discard
//! and Save; leaving the page with changes asks first. Deleting the workshop sits
//! apart at the end, behind a dialog naming what goes.

use veelume_kit::format::{Currency, Format};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{App, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::overlay::{Guard, Removal, Toast};
use veelume_kit::parts::{
    Button, ButtonVariant, Choice, Entry, FailedPage, Field, Form, LoadState, SaveError, Shown,
    Value, destructive_section, settings_page, skeleton_rows,
};
use veelume_kit::tokens;

use crate::backend::{Revision, backend, changed};
use crate::model::{COUNTRIES, WorkshopProfile, country_name};
use crate::pages::{count_of, load, open_settings, save_error};

pub struct ProfilePage {
    saved: LoadState<WorkshopProfile>,
    /// Made once the profile is in; made again in another language unless it holds
    /// changes.
    form: Option<Entity<Form>>,
    _load: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl ProfilePage {
    pub fn new(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            saved: LoadState::new(),
            form: None,
            _load: Task::ready(()),
            _subscriptions: vec![
                cx.observe_global::<Revision>(|this, cx| this.load(cx)),
                l10n::observe(cx, |this: &mut Self, cx| {
                    let unchanged = this
                        .form
                        .as_ref()
                        .is_none_or(|form| form.read(cx).changes(cx) == 0);
                    if unchanged {
                        this.form = None;
                        cx.notify();
                    }
                }),
            ],
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).profile();
        self._load = load(self, |p| &mut p.saved, request, |_, _| {}, cx);
    }

    /// The form, once the profile is in: what leaving the page asks about.
    pub fn form(&self) -> Option<Entity<Form>> {
        self.form.clone()
    }

    /// Change two fields as a user would, so the bar shows (`--open profile-changed`).
    pub fn demonstrate(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(form) = self.form_for(window, cx) else {
            return;
        };
        for (id, text) in [("name", "Workbench Furniture and Joinery"), ("rate", "56")] {
            let field = form.read(cx).field(id);
            field.update(cx, |f, cx| f.enter(text, window, cx));
        }
    }

    /// The form, made from the saved profile the first time it is asked for.
    fn form_for(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Entity<Form>> {
        if let Some(form) = &self.form {
            return Some(form.clone());
        }
        let profile = self.saved.data()?.clone();
        let fields = fields(&profile, Texts::of(cx));
        let form = cx.new(|cx| Form::save_together(fields, save, window, cx));
        self.form = Some(form.clone());
        Some(form)
    }

    /// Ask, naming what goes, then delete the workshop's records through the backend.
    fn delete_workshop(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let f = Format::of(cx);
        let t = Texts::of(cx);
        let index = backend(cx).index();
        let count = |n: usize, one: String, many: String| count_of(&f, n, one, many).text;
        let what = f.list(&[
            count(
                index.orders.len(),
                tr!(t, "noun-order"),
                tr!(t, "noun-orders"),
            ),
            count(
                index.customers.len(),
                tr!(t, "noun-customer"),
                tr!(t, "noun-customers"),
            ),
            count(
                index.materials.len(),
                tr!(t, "noun-material"),
                tr!(t, "noun-materials"),
            ),
            count(
                index.suppliers.len(),
                tr!(t, "noun-supplier"),
                tr!(t, "noun-suppliers"),
            ),
        ]);
        Removal::new(tr!(t, "profile-delete"), tr!(t, "profile-deleted"))
            .consequence(tr!(t, "profile-delete-consequence", what = what.text))
            .keep(tr!(t, "profile-delete-keep"))
            .on_commit(move |window, cx| {
                let request = backend(cx).delete_workshop();
                window
                    .spawn(cx, async move |cx| {
                        let result = request.await;
                        cx.update(|window, cx| match result {
                            Ok(()) => {
                                Toast::new(tr!(t, "profile-deleted")).show(window, cx);
                                changed(cx);
                            }
                            Err(error) => {
                                Toast::new(tr!(t, "profile-not-deleted", reason = error.message(t)))
                                    .show(window, cx)
                            }
                        })
                        .ok();
                    })
                    .detach();
            })
            .run(Guard::Confirm, window, cx);
    }
}

fn fields(p: &WorkshopProfile, t: Texts) -> Vec<Field> {
    let countries = COUNTRIES
        .iter()
        .map(|code| Choice::new(*code, country_name(code, t)))
        .collect();
    let email_expect = tr!(t, "profile-email-expect");
    vec![
        Field::text("name", tr!(t, "profile-name"))
            .value(p.name.clone())
            .expect(tr!(t, "profile-name-expect"))
            .hint(tr!(t, "profile-name-hint")),
        Field::text("address", tr!(t, "profile-address"))
            .value(p.address.clone())
            .hint(tr!(t, "profile-address-hint")),
        Field::text("email", tr!(t, "profile-email"))
            .value(p.email.clone())
            .check(move |value| match value.text() {
                Some(text) if !text.is_empty() && !text.contains('@') => {
                    Err(email_expect.clone().into())
                }
                _ => Ok(()),
            })
            .hint(tr!(t, "profile-email-hint")),
        Field::money("rate", tr!(t, "pricing-rate"), Currency::EUR)
            .unit(tr!(t, "pricing-rate-unit"))
            .value(Value::Money(Some(p.hourly_rate)))
            .range(Some(1.), None)
            .width(px(180.))
            .expect(tr!(t, "pricing-rate-expect"))
            .hint(tr!(t, "pricing-rate-hint")),
        Field::date("opened", tr!(t, "profile-opened"))
            .value(p.opened)
            .width(px(220.)),
        Field::select("country", tr!(t, "profile-country"), countries)
            .value(Value::Choice(Some(p.country.clone().into())))
            .width(px(240.)),
        Field::multi_line("notes", tr!(t, "profile-notes"))
            .optional()
            .value(p.notes.clone())
            .placeholder(tr!(t, "profile-notes-placeholder"))
            .hint(tr!(t, "profile-notes-hint")),
    ]
}

/// Store the form's values together, through the backend.
fn save(entries: Vec<Entry>, cx: &mut App) -> Task<Result<(), SaveError>> {
    let text = |id: &str| {
        entries
            .iter()
            .find(|e| e.id.as_ref() == id)
            .and_then(|e| e.value.text().map(|t| t.trim().to_owned()))
    };
    let value = |id: &str| {
        entries
            .iter()
            .find(|e| e.id.as_ref() == id)
            .map(|e| e.value.clone())
    };
    let (name, address, email, notes) =
        (text("name"), text("address"), text("email"), text("notes"));
    let rate = value("rate").and_then(|v| v.money());
    let opened = value("opened").and_then(|v| v.date());
    let country = value("country").and_then(|v| v.choice().map(ToString::to_string));
    let t = Texts::of(cx);
    let request = backend(cx).update_profile(move |p| {
        if let Some(name) = name {
            p.name = name;
        }
        if let Some(address) = address {
            p.address = address;
        }
        if let Some(email) = email {
            p.email = email;
        }
        if let Some(notes) = notes {
            p.notes = notes;
        }
        if let Some(rate) = rate {
            p.hourly_rate = rate;
        }
        if let Some(opened) = opened {
            p.opened = opened;
        }
        if let Some(country) = country {
            p.country = country;
        }
    });
    cx.spawn(async move |cx| {
        request.await.map_err(|e| save_error(e, t))?;
        cx.update(changed);
        Ok(())
    })
}

impl Render for ProfilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let shown = match self.saved.shown(cx) {
            Shown::Failed(problem) => Err(problem.clone()),
            Shown::Data { .. } => Ok(true),
            _ => Ok(false),
        };
        let content = match shown {
            Err(problem) => {
                let page = cx.entity().downgrade();
                return div()
                    .size_full()
                    .child(
                        FailedPage::new("profile-failed", tr!(cx, "settings-profile"), problem)
                            .on_retry(move |_, _, cx| {
                                page.update(cx, |this, cx| this.load(cx)).ok();
                            })
                            .on_settings(open_settings),
                    )
                    .into_any_element();
            }
            Ok(false) => div()
                .when(self.saved.data().is_none(), |el| el.child(skeleton_rows(7)))
                .into_any_element(),
            Ok(true) => {
                let form = self.form_for(window, cx);
                let gap = tokens(cx).metrics.gap;
                match form {
                    None => div().into_any_element(),
                    Some(form) => {
                        let fields = form.read(cx).fields().to_vec();
                        div()
                            .flex()
                            .flex_col()
                            .gap(gap)
                            .children(fields)
                            .child(form.clone())
                            .child(destructive_section(
                                tr!(cx, "profile-delete"),
                                tr!(cx, "profile-delete-hint"),
                                Button::new("delete-workshop", tr!(cx, "profile-delete"))
                                    .variant(ButtonVariant::Destructive)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.delete_workshop(window, cx)
                                    })),
                                cx,
                            ))
                            .into_any_element()
                    }
                }
            }
        };
        settings_page(tr!(cx, "settings-profile"), None, content, cx).into_any_element()
    }
}
