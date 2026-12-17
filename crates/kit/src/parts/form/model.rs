//! A form: its fields, how it saves, its bar.

use std::rc::Rc;

use super::field::{Entry, Field, FieldEvent, FormField, RowColumns};
use super::{SaveError, Value};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, SharedString, Subscription, Task, Window,
    div,
};
use crate::icons::{Icon, IconSize};
use crate::l10n::{Texts, kt};
use crate::overlay::{Dialog, Emphasis, OverlayAction};
use crate::parts::{Button, ButtonVariant, DONE_FOR, TypeScale as _, icon};
use crate::{space, tokens};

type SaveAll = Rc<dyn Fn(Vec<Entry>, &mut App) -> Task<Result<(), SaveError>>>;
type SaveOne = Rc<dyn Fn(Entry, &mut App) -> Task<Result<(), SaveError>>>;

enum Saver {
    Together(SaveAll),
    AsYouGo(SaveOne),
}

/// Where a save-together form is with saving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormStatus {
    Idle,
    /// The changes are on their way: Save shows it is running.
    Saving,
    /// They landed: Save says so for [`DONE_FOR`].
    Saved,
    /// They did not: the bar says why, and the edits stay.
    Failed(SharedString),
}

/// What a form tells the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormEvent {
    /// The user changed field `id` (recalculate what depends on it).
    Edited(SharedString),
    /// A save together landed.
    Saved,
}

/// A list of values edited in place: fields made with [`Field::row`], one row each,
/// label on the left and value on the right, an input only on the row being edited.
/// For a page of many values (prices, rates, limits) instead of a wall of inputs.
///
/// The rows share columns: each frame the list measures what its rows hold and gives
/// them one width for the calculation's hint, one slot for its reset, and one for the
/// values (right aligned, tabular figures), so the hints start and the values end at
/// one line whatever the values' widths.
///
/// ```ignore
/// let form = form.read(cx);
/// value_list(["markup", "hourly", "minimum"].map(|id| form.field(id)))
/// ```
pub fn value_list(fields: impl IntoIterator<Item = Entity<FormField>>) -> ValueList {
    ValueList {
        fields: fields.into_iter().collect(),
    }
}

/// A list of values ([`value_list`]).
#[derive(IntoElement)]
pub struct ValueList {
    fields: Vec<Entity<FormField>>,
}

impl RenderOnce for ValueList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let columns = self
            .fields
            .iter()
            .map(|field| field.read(cx).row_needs(window, cx))
            .fold(RowColumns::default(), RowColumns::max);
        for field in &self.fields {
            field.update(cx, |field, cx| field.set_columns(columns, cx));
        }
        div().flex().flex_col().w_full().children(self.fields)
    }
}

/// A form: its fields, made from [`Field`] specs, and how it saves (see the
/// [module](super)). Rendered, it is its bar: the change count with Discard and Save
/// for a form that saves together, nothing for one that saves as you go.
///
/// ```ignore
/// let form = cx.new(|cx| {
///     Form::save_together(fields, |entries, cx| store.save(entries, cx), window, cx)
/// });
/// // In render: each field where it belongs, then the bar.
/// div().child(form.read(cx).field("name")).child(form.clone())
/// ```
pub struct Form {
    saver: Saver,
    fields: Vec<Entity<FormField>>,
    /// The fields' ids, in the same order.
    ids: Vec<SharedString>,
    status: FormStatus,
    done: Option<Task<()>>,
    saving: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FormEvent> for Form {}

impl Form {
    /// A form saved as a whole: `save` gets every field's value (in the order of
    /// `fields`, which is the order they show in) and stores them together.
    pub fn save_together(
        fields: Vec<Field>,
        save: impl Fn(Vec<Entry>, &mut App) -> Task<Result<(), SaveError>> + 'static,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        Self::new(fields, Saver::Together(Rc::new(save)), window, cx)
    }

    /// A form whose fields save one by one: `save` stores one field's value.
    pub fn save_as_you_go(
        fields: Vec<Field>,
        save: impl Fn(Entry, &mut App) -> Task<Result<(), SaveError>> + 'static,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        Self::new(fields, Saver::AsYouGo(Rc::new(save)), window, cx)
    }

    fn new(
        fields: Vec<Field>,
        saver: Saver,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let autosave = matches!(saver, Saver::AsYouGo(_));
        let mut subscriptions = Vec::new();
        let ids = fields.iter().map(|f| f.id().clone()).collect();
        let fields = fields
            .into_iter()
            .map(|spec| {
                let field = cx.new(|cx| FormField::new(spec, autosave, window, cx));
                subscriptions.push(cx.subscribe_in(&field, window, Self::field_event));
                field
            })
            .collect();
        Self {
            saver,
            fields,
            ids,
            status: FormStatus::Idle,
            done: None,
            saving: None,
            _subscriptions: subscriptions,
        }
    }

    /// The view of field `id`, to place in the app's layout.
    ///
    /// # Panics
    /// When the form has no field `id`: a mistake in the app's code.
    pub fn field(&self, id: &str) -> Entity<FormField> {
        self.find(id)
            .unwrap_or_else(|| panic!("the form has no field {id:?}"))
    }

    /// Every field, in the order they show in.
    pub fn fields(&self) -> &[Entity<FormField>] {
        &self.fields
    }

    fn find(&self, id: &str) -> Option<Entity<FormField>> {
        let at = self.ids.iter().position(|i| i.as_ref() == id)?;
        self.fields.get(at).cloned()
    }

    /// Field `id`'s value; `None` while its text is not a value of its kind.
    pub fn value(&self, id: &str, cx: &App) -> Option<Value> {
        self.find(id).and_then(|f| f.read(cx).value(cx))
    }

    /// How many fields hold something other than what the store holds.
    pub fn changes(&self, cx: &App) -> usize {
        self.fields
            .iter()
            .filter(|f| f.read(cx).is_changed(cx))
            .count()
    }

    pub fn status(&self) -> &FormStatus {
        &self.status
    }

    /// Whether the form saves as you go (or together).
    pub fn saves_as_you_go(&self) -> bool {
        matches!(self.saver, Saver::AsYouGo(_))
    }

    /// The app's calculation for field `id` changed.
    pub fn set_calculated(
        &mut self,
        id: &str,
        value: impl Into<Value>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(field) = self.find(id) {
            let value = value.into();
            field.update(cx, |f, cx| f.set_calculated(value, window, cx));
            cx.notify();
        }
    }

    /// The store's values arrived after the form was built (a form made before its
    /// data loaded): each field counts its changes from its entry and shows it,
    /// unless the user has changed that field already. Fields without an entry keep
    /// theirs; an entry for a field the form lacks is ignored.
    pub fn set_saved(
        &mut self,
        entries: impl IntoIterator<Item = Entry>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        for entry in entries {
            if let Some(field) = self.find(&entry.id) {
                field.update(cx, |f, cx| {
                    f.set_saved(entry.value, entry.calculated, window, cx);
                });
            }
        }
        if self.status == FormStatus::Saved {
            self.status = FormStatus::Idle;
        }
        cx.notify();
    }

    /// Check every field, then save the changes together; with a wrong field, focus
    /// goes to the first one instead.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Saver::Together(save) = &self.saver else {
            return;
        };
        if self.status == FormStatus::Saving {
            return;
        }
        let save = save.clone();
        if let Some(first) = self.check_all(cx) {
            first.update(cx, |f, cx| f.focus(window, cx));
            return;
        }
        let entries: Vec<Entry> = self
            .fields
            .iter()
            .filter_map(|f| f.read(cx).entry(cx))
            .collect();
        self.status = FormStatus::Saving;
        self.done = None;
        cx.notify();
        let task = save(entries.clone(), cx);
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.landed(&entries, result, window, cx)
            })
            .ok();
        }));
    }

    /// Check every field, showing what is wrong; the first wrong field, if any.
    pub fn check_all(&mut self, cx: &mut Context<'_, Self>) -> Option<Entity<FormField>> {
        let mut first = None;
        for field in &self.fields {
            let right = field.update(cx, |f, cx| f.check(cx));
            if !right && first.is_none() {
                first = Some(field.clone());
            }
        }
        first
    }

    fn landed(
        &mut self,
        entries: &[Entry],
        result: Result<(), SaveError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.saving = None;
        match result {
            Ok(()) => {
                for entry in entries {
                    if let Some(field) = self.find(&entry.id) {
                        field.update(cx, |f, cx| f.commit(entry, cx));
                    }
                }
                self.status = FormStatus::Saved;
                self.done = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(DONE_FOR).await;
                    this.update(cx, |this, cx| {
                        if this.status == FormStatus::Saved {
                            this.status = FormStatus::Idle;
                            cx.notify();
                        }
                    })
                    .ok();
                }));
                cx.emit(FormEvent::Saved);
            }
            Err(error) => {
                let mut first = None;
                for (field, id) in self.fields.iter().zip(&self.ids) {
                    if let Some((_, message)) = error.fields.iter().find(|(f, _)| f == id) {
                        let message = message.clone();
                        field.update(cx, |f, cx| f.set_error(message, cx));
                        first.get_or_insert_with(|| field.clone());
                    }
                }
                if let Some(first) = first {
                    first.update(cx, |f, cx| f.focus(window, cx));
                }
                self.status = FormStatus::Failed(error.message);
            }
        }
        cx.notify();
    }

    /// Every field back to what the store holds.
    pub fn discard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        for field in &self.fields {
            field.update(cx, |f, cx| f.reset(window, cx));
        }
        self.status = FormStatus::Idle;
        cx.notify();
    }

    /// Leave the page the form is on: at once when nothing is unsaved, otherwise
    /// after asking ("Leave without saving?"); `leave` runs when the user leaves.
    /// It runs deferred, so the page that calls this from its own update (a button's
    /// listener) may update itself in `leave`.
    pub fn leave(
        form: &Entity<Form>,
        leave: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = form.read(cx);
        let changes = if this.saves_as_you_go() {
            0
        } else {
            this.changes(cx)
        };
        if changes == 0 {
            window.defer(cx, move |window, cx| leave(window, cx));
            return;
        }
        let body = kt!(cx, "kit-form-leave-body", count = changes);
        let form = form.clone();
        Dialog::new(kt!(cx, "kit-form-leave-title"))
            .body(body)
            .action(OverlayAction::new(
                kt!(cx, "kit-form-keep-editing"),
                Emphasis::Secondary,
            ))
            .action(
                OverlayAction::new(kt!(cx, "kit-form-discard-changes"), Emphasis::Destructive)
                    .on_press(move |window, cx| {
                        form.update(cx, |form, cx| form.discard(window, cx));
                        leave(window, cx);
                    }),
            )
            .open(window, cx);
    }

    fn field_event(
        &mut self,
        field: &Entity<FormField>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            FieldEvent::Edited => {
                if self.status == FormStatus::Saved {
                    self.status = FormStatus::Idle;
                }
                let id = self
                    .fields
                    .iter()
                    .position(|f| f == field)
                    .and_then(|at| self.ids.get(at).cloned())
                    .unwrap_or_default();
                cx.emit(FormEvent::Edited(id));
                cx.notify();
            }
            FieldEvent::Left | FieldEvent::Paused | FieldEvent::Committed | FieldEvent::Retry => {
                self.save_field(field, window, cx);
            }
        }
    }

    /// Save one field as you go.
    fn save_field(
        &mut self,
        field: &Entity<FormField>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Saver::AsYouGo(save) = &self.saver else {
            return;
        };
        let save = save.clone();
        let Some(entry) = field.update(cx, |f, cx| f.begin_save(cx)) else {
            return;
        };
        let task = save(entry.clone(), cx);
        let field = field.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let again = field.update(cx, |f, cx| f.finish_save(&entry, result, cx));
            if again {
                this.update_in(cx, |this, window, cx| this.save_field(&field, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn bar(&self, cx: &mut Context<'_, Self>) -> Option<Div> {
        if self.saves_as_you_go() {
            return None;
        }
        let changes = self.changes(cx);
        if changes == 0 && self.status == FormStatus::Idle {
            return None;
        }
        let t = tokens(cx);
        let role = t.color.role;
        let texts = Texts::of(cx);
        let saving = self.status == FormStatus::Saving;
        let said: AnyElement = match &self.status {
            FormStatus::Failed(message) => div()
                .flex()
                .items_center()
                .gap(space::S6)
                .min_w_0()
                .text_color(role.bad.text)
                .child(
                    icon(Icon::Failed)
                        .fill()
                        .size(IconSize::Text)
                        .color(role.bad.text),
                )
                .child(message.clone())
                .into_any_element(),
            _ if changes > 0 => div()
                .type_label()
                .child(kt!(texts, "kit-form-changes", count = changes))
                .into_any_element(),
            _ => div().into_any_element(),
        };
        let save = Button::new("kit-form-save", kt!(texts, "kit-form-save"))
            .loading(saving)
            .when(self.status == FormStatus::Saved, |b| {
                b.done(kt!(texts, "kit-form-saved"))
            })
            .disabled(changes == 0 && self.status != FormStatus::Saved)
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        let discard = Button::new("kit-form-discard", kt!(texts, "kit-form-discard"))
            .variant(ButtonVariant::Outline)
            .disabled(saving || changes == 0)
            .on_click(cx.listener(|this, _, window, cx| this.discard(window, cx)));
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(space::S12)
                .w_full()
                .px(t.metrics.padding)
                .py(space::S8)
                .rounded(t.radius_surface)
                .border_1()
                .border_color(role.divider)
                .bg(role.raised)
                .type_body()
                .child(div().flex_1().min_w_0().child(said))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(space::S8)
                        .child(discard)
                        .child(save),
                ),
        )
    }
}

impl Render for Form {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        match self.bar(cx) {
            Some(bar) => bar.into_any_element(),
            None => div().into_any_element(),
        }
    }
}

/// A destructive action set apart at the end of a page: a rule above, its title, a
/// sentence saying what is lost, and its button in the bad colour ("Delete
/// workshop"). Guard the action itself with [`crate::overlay::Removal`].
pub fn destructive_section(
    title: impl Into<SharedString>,
    explanation: impl Into<SharedString>,
    action: impl IntoElement,
    cx: &App,
) -> Div {
    let role = tokens(cx).color.role;
    div()
        .flex()
        .flex_col()
        .gap(space::S8)
        .mt(space::S24)
        .pt(space::S24)
        .border_t_1()
        .border_color(role.divider)
        .child(div().type_heading().child(title.into()))
        .child(
            div()
                .type_body()
                .text_color(role.muted)
                .child(explanation.into()),
        )
        .child(div().flex().child(action))
}
