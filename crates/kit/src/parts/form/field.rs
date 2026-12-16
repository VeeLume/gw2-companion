//! One field of a form: its spec ([`Field`]) and its view ([`FormField`]).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use chrono::{NaiveDate, NaiveTime, Timelike as _};

use super::calendar::{MonthGrid, MonthGridEvent};
use super::value::{
    Unreadable, Value, money_text, number_text, read_date, read_money, read_number, read_time,
    step_time, time_text,
};
use super::{SaveError, Words};
use crate::format::{Currency, Format, Formatted};
use crate::gpui::component::Selectable;
use crate::gpui::component::checkbox::Checkbox;
use crate::gpui::component::input::{Escape, InputEvent, InputState, Textarea, TextareaState};
use crate::gpui::component::popover::Popover;
use crate::gpui::component::select::{Select, SelectEvent, SelectItem, SelectState};
use crate::gpui::prelude::*;
use crate::gpui::{
    Anchor, Animation, AnimationExt as _, AnyElement, App, Bounds, Context, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable as _, KeyDownEvent, MouseButton, Pixels, SharedString,
    StyleRefinement, Subscription, Task, WeakEntity, Window, canvas, div, px,
};
use crate::icons::{Icon, IconSize};
use crate::keyboard::{FocusRing as _, focus_visible};
use crate::overlay::OverlayKind;
use crate::parts::field::field_frame;
use crate::parts::{Button, TextField, Tone, TypeScale as _, icon, spinner, value_text};
use crate::{motion, radius, space, tokens};

/// How long a save-as-you-go field waits after the last keystroke before it saves.
pub const PAUSE: Duration = Duration::from_millis(800);
/// How long the Saved mark stays before it fades.
pub const SAVED_FOR: Duration = Duration::from_secs(2);
/// The minutes a time picker lists and the arrow keys move by, unless the field sets
/// its own step.
pub const TIME_STEP: u32 = 5;
/// The narrowest a value row's value column gets (the input it is edited in is this
/// and the Edit button's slot wide), unless the field sets its width.
const ROW_VALUE_MIN_WIDTH: f32 = 72.;
/// A value row's select or picker, which shows as its control, unless the field sets
/// its width.
const ROW_CONTROL_WIDTH: f32 = 160.;
/// The widest a value row's value gets; a longer one is cut short.
const ROW_VALUE_MAX_WIDTH: f32 = 320.;

/// One option of a select field: the value the app stores and the label it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: SharedString,
    pub label: SharedString,
}

impl Choice {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl SelectItem for Choice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &SharedString {
        &self.value
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Text,
    MultiLine,
    Number { decimals: u8 },
    Money(Currency),
    Date,
    Time { step: u32 },
    DateTime { step: u32 },
    Select(Vec<Choice>),
    Checkbox,
}

type Check = Rc<dyn Fn(&Value) -> Result<(), SharedString>>;
type Pick = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a form field is: built by kind, refined, then handed to the form, which makes
/// its view ([`FormField`]).
///
/// ```ignore
/// Field::number("rate", "Hourly rate")
///     .unit("€/h")
///     .hint("What an hour of work costs the customer.")
///     .expect("Enter a whole number of euros, like 48")
///     .value(48.)
/// ```
///
/// A field is required unless it is [`Field::optional`]; an empty required field,
/// text that is not a value of its kind, a number outside its range, or the app's
/// own [`Field::check`] makes it wrong, and the field then says what would be right:
/// the app's [`Field::expect`] sentence, or the kit's for the kind ("Enter a whole
/// number, like 12"). Never just "Invalid".
#[derive(Clone)]
pub struct Field {
    id: SharedString,
    label: SharedString,
    kind: Kind,
    optional: bool,
    hint: Option<SharedString>,
    placeholder: Option<SharedString>,
    unit: Option<SharedString>,
    expect: Option<SharedString>,
    range: (Option<f64>, Option<f64>),
    check: Option<Check>,
    value: Option<Value>,
    calculated: Option<Value>,
    width: Option<Pixels>,
    row: bool,
}

impl Field {
    fn of(id: impl Into<SharedString>, label: impl Into<SharedString>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            optional: false,
            hint: None,
            placeholder: None,
            unit: None,
            expect: None,
            range: (None, None),
            check: None,
            value: None,
            calculated: None,
            width: None,
            row: false,
        }
    }

    /// One line of text.
    pub fn text(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Text)
    }

    /// Several lines of text (notes); the field grows with them.
    pub fn multi_line(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::MultiLine)
    }

    /// A whole number unless [`Field::decimals`] allows places; its [`Field::unit`]
    /// sits inside on the right. Grouped by locale ("1,234") while not focused.
    pub fn number(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Number { decimals: 0 })
    }

    /// Money in whole minor units of `currency`, its sign beside the field.
    pub fn money(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        currency: Currency,
    ) -> Self {
        Self::of(id, label, Kind::Money(currency))
    }

    /// A calendar day: typed in the locale's order ("16 Dec 2026", "16.12.2026") or
    /// picked in a calendar (arrows move by day, Page Up and Page Down by month,
    /// Enter picks).
    pub fn date(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Date)
    }

    /// A time of day, to the minute: typed ("14:30", "1430") or picked by hour and
    /// minute; Up and Down move it by the [`Field::step`].
    pub fn time(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Time { step: TIME_STEP })
    }

    /// A day and a time on it: a date and a time control side by side.
    pub fn date_time(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::DateTime { step: TIME_STEP })
    }

    /// One of `choices`, in gpui-component's select.
    pub fn select(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        choices: Vec<Choice>,
    ) -> Self {
        Self::of(id, label, Kind::Select(choices))
    }

    /// A checkbox, its label beside the box. It is part of what the form saves; a
    /// setting that acts at once is a [`crate::parts::Switch`] instead.
    pub fn checkbox(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Checkbox)
    }

    /// Up to `decimals` places for a number field.
    pub fn decimals(mut self, decimals: u8) -> Self {
        if let Kind::Number { decimals: d } = &mut self.kind {
            *d = decimals;
        }
        self
    }

    /// The minutes a time picker lists and Up and Down move by ([`TIME_STEP`] unless
    /// set).
    pub fn step(mut self, minutes: u32) -> Self {
        if let Kind::Time { step } | Kind::DateTime { step } = &mut self.kind {
            *step = minutes.clamp(1, 60);
        }
        self
    }

    /// The unit of a number ("h", "%"), inside the field on the right, muted; for
    /// money, in place of the currency's sign ("€/h").
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The smallest and largest number the field takes.
    pub fn range(mut self, min: Option<f64>, max: Option<f64>) -> Self {
        self.range = (min, max);
        self
    }

    /// The field may stay empty: "Optional" is written beside its label.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// A line under the control, muted: what the value is for or how it is used.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Text in the empty control: an example value, never the label again.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// What the field says when its value is wrong: what would be right ("Enter a
    /// whole number of hours, like 6").
    pub fn expect(mut self, expect: impl Into<SharedString>) -> Self {
        self.expect = Some(expect.into());
        self
    }

    /// The app's own check of a value that is otherwise right: `Err` says what would
    /// be right instead.
    pub fn check(mut self, check: impl Fn(&Value) -> Result<(), SharedString> + 'static) -> Self {
        self.check = Some(Rc::new(check));
        self
    }

    /// The value the store holds. For a calculated field, the value the user typed
    /// over the calculation.
    pub fn value(mut self, value: impl Into<Value>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// The app calculates this field's value (update it with
    /// [`super::Form::set_calculated`]). The field shows it with a "Calculated" badge
    /// until the user types over it; then a "Use calculated" button brings it back.
    pub fn calculated(mut self, value: impl Into<Value>) -> Self {
        self.calculated = Some(value.into());
        self
    }

    /// The widest the control gets (a short number need not span the form).
    /// Show the field as a value row in a list of values ([`super::value_list`]): its
    /// label on the left, its value as text on the right, an input only while it is
    /// edited. A click on the row, or Enter on its Edit button, edits it; Enter keeps
    /// the value (and saves it, in a form that saves as you go), Esc puts back what it
    /// held. For text, numbers and money; other kinds show their control in the row.
    pub fn row(mut self) -> Self {
        self.row = true;
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }

    fn empty_value(&self) -> Value {
        match &self.kind {
            Kind::Text | Kind::MultiLine => Value::Text(SharedString::default()),
            Kind::Number { .. } => Value::Number(None),
            Kind::Money(_) => Value::Money(None),
            Kind::Date => Value::Date(None),
            Kind::Time { .. } => Value::Time(None),
            Kind::DateTime { .. } => Value::DateTime(None),
            Kind::Select(_) => Value::Choice(None),
            Kind::Checkbox => Value::Flag(false),
        }
    }

    fn numeric(&self) -> bool {
        matches!(self.kind, Kind::Number { .. } | Kind::Money(_))
    }

    fn step_minutes(&self) -> u32 {
        match self.kind {
            Kind::Time { step } | Kind::DateTime { step } => step,
            _ => TIME_STEP,
        }
    }
}

/// One field's value as the form saves it, and as the store gives it back
/// ([`super::Form::set_saved`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: SharedString,
    pub value: Value,
    /// The value is the app's calculation, not one the user typed: store that the
    /// field follows the calculation.
    pub calculated: bool,
}

impl Entry {
    /// Field `id` holds `value`, set by the user.
    pub fn new(id: impl Into<SharedString>, value: impl Into<Value>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            calculated: false,
        }
    }

    /// Field `id` follows the app's calculation, which is `value` now.
    pub fn calculated(id: impl Into<SharedString>, value: impl Into<Value>) -> Self {
        Self {
            calculated: true,
            ..Self::new(id, value)
        }
    }
}

/// Where a save-as-you-go field is with saving its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveMark {
    /// Nothing to say.
    Idle,
    /// Its value is on its way: a spinner beside the label.
    Saving,
    /// Saved: a Done mark beside the label, for [`SAVED_FOR`].
    Saved,
    /// The Saved mark leaving (with motion only).
    Fading,
    /// The save failed: the reason stays under the field with Try again, and the
    /// typed value stays in it.
    Failed(SharedString),
}

/// What a field tells its form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    /// The user changed the value.
    Edited,
    /// The user left the field (it has been checked).
    Left,
    /// The user stopped typing for [`PAUSE`] (save-as-you-go fields only).
    Paused,
    /// A value was picked at once: a choice, a date, a time, a tick, the calculation.
    Committed,
    /// The user asked to save again after a failure.
    Retry,
}

/// The date part of a date or date-and-time control: typed text and the calendar.
struct DatePart {
    input: Entity<InputState>,
    calendar: Entity<MonthGrid>,
    button: FocusHandle,
}

/// The time part of a time or date-and-time control: typed text and the picker.
struct TimePart {
    input: Entity<InputState>,
    button: FocusHandle,
    /// The picker's own focus, so Esc closes it.
    panel: FocusHandle,
}

enum Editor {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
    Select(Entity<SelectState<Vec<Choice>>>),
    Date(DatePart),
    Time(TimePart),
    DateTime(DatePart, TimePart),
    Check { value: bool, focus: FocusHandle },
}

/// Which picker of a field is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picker {
    Date,
    Time,
}

/// The view of one form field: the label above the control ("Optional" beside it
/// for an optional field; the "Calculated" badge or "Use calculated" for a calculated
/// one; Saving and Saved for a field that saves as you go), the control, what is wrong
/// with the value in the bad status's colour, the hint, muted.
///
/// A form makes its fields from [`Field`] specs; the app places each one
/// ([`super::Form::field`]) where it belongs in its layout.
pub struct FormField {
    spec: Field,
    editor: Editor,
    autosave: bool,
    /// What the store holds: the value, and whether it follows the calculation.
    saved: (Value, bool),
    overridden: bool,
    /// The input shows instead of the value's text: a row being edited, or a
    /// calculated value being set by hand.
    editing: bool,
    /// What the input held and whether the value was set by hand before editing
    /// began: Esc puts it back.
    before_edit: Option<(SharedString, bool)>,
    /// The Edit button of a value shown as text.
    edit_focus: FocusHandle,
    error: Option<SharedString>,
    mark: SaveMark,
    /// A save was asked for while one was on its way: save again when it lands.
    again: bool,
    picker: Option<Picker>,
    action_focus: FocusHandle,
    retry_focus: FocusHandle,
    pause: Option<Task<()>>,
    mark_task: Option<Task<()>>,
    /// A value row's column widths, given by its list ([`super::value_list`]).
    columns: Option<RowColumns>,
    _subscriptions: Vec<Subscription>,
}

/// The widths a list of values gives the columns of its rows: the widest of what each
/// row needs, so their hints, resets and values line up whatever their text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RowColumns {
    /// The calculation's hint, icon included, as wide as its wider wording
    /// ("Calculated", "Set by you"); zero when no row has one.
    pub hint: Pixels,
    /// The value, right aligned; at least as wide as the input a row is edited in,
    /// less the Edit button beside it, so editing moves nothing.
    pub value: Pixels,
}

impl RowColumns {
    pub fn max(self, other: Self) -> Self {
        Self {
            hint: self.hint.max(other.hint),
            value: self.value.max(other.value),
        }
    }
}

/// The reset beside a hint ("Use calculated"): its slot is kept on every row of a
/// list with hints, empty where there is nothing to reset.
const RESET_SLOT: f32 = 20.;

impl EventEmitter<FieldEvent> for FormField {}

impl FormField {
    pub(crate) fn new(
        spec: Field,
        autosave: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let placeholder = spec.placeholder.clone();
        let line = |placeholder: Option<SharedString>,
                    subscriptions: &mut Vec<Subscription>,
                    window: &mut Window,
                    cx: &mut Context<'_, Self>| {
            let input = cx.new(|cx| {
                let state = InputState::new(window, cx);
                match placeholder {
                    Some(p) => state.placeholder(p),
                    None => state,
                }
            });
            subscriptions.push(
                cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                    this.input_event(event, window, cx);
                }),
            );
            input
        };
        let editor = match &spec.kind {
            Kind::Text | Kind::Number { .. } | Kind::Money(_) => {
                Editor::Line(line(placeholder, &mut subscriptions, window, cx))
            }
            Kind::MultiLine => {
                let area = cx.new(|cx| {
                    let state = TextareaState::new(window, cx).auto_grow(3, 10);
                    match placeholder {
                        Some(p) => state.placeholder(p),
                        None => state,
                    }
                });
                subscriptions.push(
                    cx.subscribe_in(&area, window, |this, _, event, window, cx| {
                        this.input_event(event, window, cx);
                    }),
                );
                Editor::Area(area)
            }
            Kind::Select(choices) => {
                let choices = choices.clone();
                let select = cx.new(|cx| SelectState::new(choices, None, window, cx));
                subscriptions.push(cx.subscribe_in(
                    &select,
                    window,
                    |this, _, _: &SelectEvent<Vec<Choice>>, _, cx| this.committed(cx),
                ));
                Editor::Select(select)
            }
            Kind::Date | Kind::DateTime { .. } => {
                let example = Format::of(cx).full_date(Format::of(cx).now().date_naive());
                let hint = placeholder.clone().or(Some(example.text.into()));
                let input = line(hint, &mut subscriptions, window, cx);
                let calendar = cx.new(MonthGrid::new);
                subscriptions.push(cx.subscribe_in(
                    &calendar,
                    window,
                    |this, _, event: &MonthGridEvent, window, cx| {
                        let MonthGridEvent::Picked(day) = *event;
                        this.date_picked(Some(day), window, cx);
                    },
                ));
                let date = DatePart {
                    input,
                    calendar,
                    button: cx.focus_handle(),
                };
                if matches!(spec.kind, Kind::DateTime { .. }) {
                    let time = TimePart {
                        input: line(Some("14:30".into()), &mut subscriptions, window, cx),
                        button: cx.focus_handle(),
                        panel: cx.focus_handle(),
                    };
                    Editor::DateTime(date, time)
                } else {
                    Editor::Date(date)
                }
            }
            Kind::Time { .. } => Editor::Time(TimePart {
                input: line(
                    placeholder.or(Some("14:30".into())),
                    &mut subscriptions,
                    window,
                    cx,
                ),
                button: cx.focus_handle(),
                panel: cx.focus_handle(),
            }),
            Kind::Checkbox => Editor::Check {
                value: false,
                focus: cx.focus_handle(),
            },
        };
        let overridden = spec.calculated.is_some() && spec.value.is_some();
        let calculated = spec.calculated.is_some() && !overridden;
        let shown = match (&spec.value, &spec.calculated) {
            (Some(v), _) | (None, Some(v)) => v.clone(),
            (None, None) => spec.empty_value(),
        };
        let mut field = Self {
            saved: (shown.clone(), calculated),
            spec,
            editor,
            autosave,
            overridden,
            editing: false,
            before_edit: None,
            edit_focus: cx.focus_handle(),
            error: None,
            mark: SaveMark::Idle,
            again: false,
            picker: None,
            action_focus: cx.focus_handle(),
            retry_focus: cx.focus_handle(),
            pause: None,
            mark_task: None,
            columns: None,
            _subscriptions: subscriptions,
        };
        field.write(&shown, window, cx);
        field
    }

    pub fn id(&self) -> &SharedString {
        &self.spec.id
    }

    pub fn label(&self) -> &SharedString {
        &self.spec.label
    }

    /// The value in the control; `None` while its text is not a value of its kind
    /// ("6,5" in an English whole-number field, "31.02." in a date field, a date
    /// without its time).
    pub fn value(&self, cx: &App) -> Option<Value> {
        let format = Format::of(cx);
        let text = |input: &Entity<InputState>| input.read(cx).value();
        let read = match &self.editor {
            Editor::Line(input) => match &self.spec.kind {
                Kind::Number { decimals } => {
                    read_number(&text(input), format.locale, *decimals).map(Value::Number)
                }
                Kind::Money(currency) => {
                    read_money(&text(input), format.locale, currency.minor_digits).map(Value::Money)
                }
                _ => Ok(Value::Text(text(input))),
            },
            Editor::Area(area) => Ok(Value::Text(area.read(cx).value())),
            Editor::Select(select) => Ok(Value::Choice(select.read(cx).selected_value().cloned())),
            Editor::Date(date) => read_date(&text(&date.input), &format).map(Value::Date),
            Editor::Time(time) => read_time(&text(&time.input)).map(Value::Time),
            Editor::DateTime(date, time) => {
                match (
                    read_date(&text(&date.input), &format),
                    read_time(&text(&time.input)),
                ) {
                    (Ok(Some(day)), Ok(Some(at))) => Ok(Value::DateTime(Some(day.and_time(at)))),
                    (Ok(None), Ok(None)) => Ok(Value::DateTime(None)),
                    _ => Err(Unreadable),
                }
            }
            Editor::Check { value, .. } => Ok(Value::Flag(*value)),
        };
        read.ok()
    }

    /// The field's value as the form saves it; `None` while it is not readable.
    pub fn entry(&self, cx: &App) -> Option<Entry> {
        self.state(cx).map(|(value, calculated)| Entry {
            id: self.spec.id.clone(),
            value,
            calculated,
        })
    }

    /// What the field says is wrong with its value, if it says anything.
    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    /// Where saving its value stands (save-as-you-go fields).
    pub fn mark(&self) -> &SaveMark {
        &self.mark
    }

    /// The value differs from what the store holds.
    pub fn is_changed(&self, cx: &App) -> bool {
        self.state(cx)
            .is_none_or(|state| !same(&state, &self.saved))
    }

    /// A calculated field showing the calculation (the user has not typed over it).
    pub fn uses_calculated(&self) -> bool {
        self.spec.calculated.is_some() && !self.overridden
    }

    /// The user typed over the calculation.
    pub fn is_overridden(&self) -> bool {
        self.overridden
    }

    /// A value row ([`Field::row`]).
    pub fn is_row(&self) -> bool {
        self.spec.row
    }

    /// The input shows: the field is being edited ([`Self::begin_edit`]).
    pub fn is_editing(&self) -> bool {
        self.editing
    }

    /// The value shows as text, not in an input: a value row not being edited, or a
    /// calculated value the field follows. Editing it is an explicit step.
    pub fn shows_text(&self) -> bool {
        matches!(self.editor, Editor::Line(_))
            && !self.editing
            && (self.spec.row || self.uses_calculated())
    }

    /// Show the input in place of the value's text and put focus in it (the Edit
    /// button, a click on the value, Enter on the row). For a calculated value this is
    /// how the user sets one by hand: typing over it makes it the user's.
    pub fn begin_edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Editor::Line(input) = &self.editor else {
            return;
        };
        if self.editing {
            return;
        }
        let input = input.clone();
        self.before_edit = Some((input.read(cx).value(), self.overridden));
        self.editing = true;
        if let Some(value) = self.value(cx) {
            // Edit the digits without their group separators.
            let text = self.line_text(&value, true, cx);
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        // The input is drawn in the next frame: focus it there.
        window.on_next_frame(move |window, cx| {
            input.update(cx, |s, cx| s.focus(window, cx));
        });
        cx.notify();
    }

    /// Esc while editing: the value the field held before, as text again.
    pub fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.editing {
            return;
        }
        let (text, overridden) = self.before_edit.take().unwrap_or_default();
        self.editing = false;
        self.overridden = overridden;
        self.error = None;
        self.pause = None;
        if let Editor::Line(input) = &self.editor {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        self.refocus_edit(window);
        cx.emit(FieldEvent::Edited);
        cx.notify();
    }

    /// Enter while editing, or leaving the input: a right value is kept and shows as
    /// text again; a wrong one keeps the input, saying what would be right.
    fn end_edit(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if !self.editing || self.problem(cx).is_some() {
            return false;
        }
        self.editing = false;
        self.before_edit = None;
        true
    }

    /// Focus back on the Edit button once it is drawn again.
    fn refocus_edit(&self, window: &mut Window) {
        let focus = self.edit_focus.clone();
        window.on_next_frame(move |window, cx| focus.focus(window, cx));
    }

    /// Focus is in the field: its control, a picker's button, or an open picker.
    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.picker.is_some()
            || self
                .focus_handles(cx)
                .iter()
                .any(|f| f.contains_focused(window, cx))
    }

    fn focus_handles(&self, cx: &App) -> Vec<FocusHandle> {
        match &self.editor {
            Editor::Line(input) => vec![input.focus_handle(cx)],
            Editor::Area(area) => vec![area.focus_handle(cx)],
            Editor::Select(select) => vec![select.focus_handle(cx)],
            Editor::Date(date) => vec![date.input.focus_handle(cx), date.button.clone()],
            Editor::Time(time) => vec![time.input.focus_handle(cx), time.button.clone()],
            Editor::DateTime(date, time) => vec![
                date.input.focus_handle(cx),
                date.button.clone(),
                time.input.focus_handle(cx),
                time.button.clone(),
            ],
            Editor::Check { focus, .. } => vec![focus.clone()],
        }
    }

    /// Put focus in the control (the first wrong field after a failed save).
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(first) = self.focus_handles(cx).first() {
            first.focus(window, cx);
        }
    }

    /// Check the value and show what is wrong with it, if anything: `true` when it is
    /// right.
    pub fn check(&mut self, cx: &mut Context<'_, Self>) -> bool {
        self.error = self.problem(cx);
        cx.notify();
        self.error.is_none()
    }

    /// Show `message` under the field as what is wrong (an error the store reported).
    pub fn set_error(&mut self, message: impl Into<SharedString>, cx: &mut Context<'_, Self>) {
        self.error = Some(message.into());
        cx.notify();
    }

    /// Put `value` in the control as the app's, not the user's: no edit is reported.
    pub fn set_value(&mut self, value: &Value, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.write(value, window, cx);
        cx.notify();
    }

    /// Replace the text of the field's (first) text control as the user would type
    /// it: an edit is reported. For tests and demonstrations.
    pub fn enter(&mut self, text: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let text = SharedString::from(text.to_owned());
        match &self.editor {
            Editor::Line(input) | Editor::Date(DatePart { input, .. }) => {
                input.update(cx, |s, cx| s.replace_all(text, window, cx));
            }
            Editor::Time(time) | Editor::DateTime(_, time) => {
                time.input
                    .update(cx, |s, cx| s.replace_all(text, window, cx));
            }
            Editor::Area(area) => area.update(cx, |s, cx| s.replace_all(text, window, cx)),
            Editor::Select(_) | Editor::Check { .. } => {}
        }
    }

    /// The text of the field's first text control.
    #[cfg(test)]
    pub(crate) fn editor_text(&self, cx: &App) -> Option<SharedString> {
        match &self.editor {
            Editor::Line(input) | Editor::Date(DatePart { input, .. }) => {
                Some(input.read(cx).value())
            }
            Editor::Time(time) | Editor::DateTime(_, time) => Some(time.input.read(cx).value()),
            Editor::Area(area) => Some(area.read(cx).value()),
            Editor::Select(_) | Editor::Check { .. } => None,
        }
    }

    /// Open the field's date picker (its time picker for a time field), as its button
    /// does.
    pub fn open_picker(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let picker = match &self.editor {
            Editor::Date(_) | Editor::DateTime(..) => Picker::Date,
            Editor::Time(_) => Picker::Time,
            _ => return,
        };
        self.set_picker_open(picker, true, window, cx);
    }

    /// The app's calculation changed: a field showing the calculation shows the new
    /// value; one the user typed over keeps the typed value.
    pub fn set_calculated(
        &mut self,
        value: impl Into<Value>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let value = value.into();
        self.spec.calculated = Some(value.clone());
        if !self.overridden {
            self.write(&value, window, cx);
            if self.saved.1 {
                // The store follows the calculation: it holds the new value as well.
                self.saved.0 = value;
            }
        }
        cx.notify();
    }

    /// Give up the typed value and follow the calculation again ("Use calculated").
    pub fn use_calculated(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(value) = self.spec.calculated.clone() else {
            return;
        };
        self.overridden = false;
        self.editing = false;
        self.before_edit = None;
        self.error = None;
        self.write(&value, window, cx);
        cx.emit(FieldEvent::Edited);
        cx.emit(FieldEvent::Committed);
        cx.notify();
    }

    /// The store's value arrived after the field was built (a form made before its
    /// data loaded): what the field counts changes from. The field shows it unless
    /// the user has changed the field already. `calculated` says the store follows
    /// the calculation, which `value` then is (and the field's calculation becomes).
    pub fn set_saved(
        &mut self,
        value: Value,
        calculated: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let changed = self.is_changed(cx);
        if calculated {
            // The store's word on the calculation is the latest one.
            self.spec.calculated = Some(value.clone());
        }
        self.saved = (value.clone(), calculated);
        if !changed {
            self.overridden = self.spec.calculated.is_some() && !calculated;
            self.editing = false;
            self.before_edit = None;
            self.error = None;
            let shown = if calculated {
                self.spec.calculated.clone().unwrap_or(value)
            } else {
                value
            };
            self.write(&shown, window, cx);
        }
        cx.notify();
    }

    /// Back to what the store holds (Discard).
    pub fn reset(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (value, calculated) = self.saved.clone();
        self.overridden = self.spec.calculated.is_some() && !calculated;
        self.editing = false;
        self.before_edit = None;
        let shown = if calculated {
            self.spec.calculated.clone().unwrap_or(value)
        } else {
            value
        };
        self.write(&shown, window, cx);
        self.error = None;
        self.mark = SaveMark::Idle;
        self.pause = None;
        cx.notify();
    }

    /// The store now holds `entry` (a save landed).
    pub(crate) fn commit(&mut self, entry: &Entry, cx: &mut Context<'_, Self>) {
        self.saved = (entry.value.clone(), entry.calculated);
        cx.notify();
    }

    /// Start saving the value as you go: `None` when there is nothing to save, or the
    /// value is wrong (which the field then says), or a save is on its way (this one
    /// follows it).
    pub(crate) fn begin_save(&mut self, cx: &mut Context<'_, Self>) -> Option<Entry> {
        if self.mark == SaveMark::Saving {
            self.again = true;
            return None;
        }
        if !self.check(cx) {
            return None;
        }
        let entry = self.entry(cx)?;
        if same(&(entry.value.clone(), entry.calculated), &self.saved) {
            if matches!(self.mark, SaveMark::Failed(_)) {
                self.mark = SaveMark::Idle;
                cx.notify();
            }
            return None;
        }
        self.mark = SaveMark::Saving;
        self.mark_task = None;
        cx.notify();
        Some(entry)
    }

    /// A save as you go landed. `true` when the value should be saved again (it was
    /// asked for while this one was on its way).
    pub(crate) fn finish_save(
        &mut self,
        entry: &Entry,
        result: Result<(), SaveError>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        match result {
            Ok(()) => {
                self.commit(entry, cx);
                self.mark = SaveMark::Saved;
                self.mark_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SAVED_FOR).await;
                    let fade = this
                        .update(cx, |this, cx| this.fade_mark(cx))
                        .unwrap_or_default();
                    if let Some(fade) = fade {
                        cx.background_executor().timer(fade).await;
                        this.update(cx, |this, cx| {
                            if this.mark == SaveMark::Fading {
                                this.mark = SaveMark::Idle;
                                cx.notify();
                            }
                        })
                        .ok();
                    }
                }));
            }
            Err(error) => {
                self.mark = SaveMark::Failed(error.message_for(&self.spec.id));
            }
        }
        cx.notify();
        std::mem::take(&mut self.again)
    }

    /// The Saved mark's time is up: it fades with motion, or goes at once without.
    /// Returns how long the fade takes.
    fn fade_mark(&mut self, cx: &mut Context<'_, Self>) -> Option<Duration> {
        if self.mark != SaveMark::Saved {
            return None;
        }
        let motion = motion::motion(cx);
        cx.notify();
        if motion.enabled {
            self.mark = SaveMark::Fading;
            Some(motion.toast())
        } else {
            self.mark = SaveMark::Idle;
            None
        }
    }

    /// The value and whether it follows the calculation.
    fn state(&self, cx: &App) -> Option<(Value, bool)> {
        if self.uses_calculated() {
            return self.spec.calculated.clone().map(|v| (v, true));
        }
        self.value(cx).map(|v| (v, false))
    }

    /// What is wrong with the value, said as what would be right.
    fn problem(&self, cx: &App) -> Option<SharedString> {
        if self.uses_calculated() {
            return None;
        }
        let Some(value) = self.value(cx) else {
            return Some(self.expected(cx));
        };
        if value.is_empty() {
            return (!self.spec.optional).then(|| self.expected(cx));
        }
        let number = match (&value, &self.spec.kind) {
            (Value::Number(n), _) => *n,
            (Value::Money(Some(m)), Kind::Money(c)) => {
                Some(*m as f64 / 10f64.powi(i32::from(c.minor_digits)))
            }
            _ => None,
        };
        let (min, max) = self.spec.range;
        if let Some(n) = number
            && (min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max))
        {
            return Some(self.expected(cx));
        }
        self.spec
            .check
            .as_ref()
            .and_then(|check| check(&value).err())
    }

    /// The app's sentence for a wrong value, or the kit's for the kind.
    fn expected(&self, cx: &App) -> SharedString {
        if let Some(expect) = &self.spec.expect {
            return expect.clone();
        }
        let format = Format::of(cx);
        let w = Words::of(&format);
        let today = || format.full_date(format.now().date_naive()).text;
        let text = match &self.spec.kind {
            Kind::Text | Kind::MultiLine => w.fill_in(),
            Kind::Date => w.enter_date(&today()),
            Kind::Time { .. } => w.enter_time("14:30"),
            Kind::DateTime { .. } => w.enter_date_time(&today(), "14:30"),
            Kind::Select(_) => w.pick_one(),
            Kind::Checkbox => w.tick(),
            Kind::Money(currency) => {
                w.enter_amount(&money_text(1250, currency.minor_digits, &format, false))
            }
            Kind::Number { decimals } => {
                let show = |n: f64| number_text(n, *decimals, &format, false);
                match self.spec.range {
                    (Some(min), Some(max)) => w.number_between(&show(min), &show(max)),
                    (Some(min), None) => w.number_at_least(&show(min)),
                    (None, Some(max)) => w.number_at_most(&show(max)),
                    (None, None) if *decimals == 0 => w.whole_number(&show(12.)),
                    (None, None) => w.decimal_number(*decimals, &show(12.5)),
                }
            }
        };
        text.into()
    }

    /// The text a line control shows for `value`: grouped numbers unless editing.
    fn line_text(&self, value: &Value, editing: bool, cx: &App) -> SharedString {
        let format = Format::of(cx);
        match (value, &self.spec.kind) {
            (Value::Number(Some(n)), Kind::Number { decimals }) => {
                number_text(*n, *decimals, &format, editing).into()
            }
            (Value::Money(Some(m)), Kind::Money(currency)) => {
                money_text(*m, currency.minor_digits, &format, editing).into()
            }
            (Value::Text(text), _) => text.clone(),
            _ => SharedString::default(),
        }
    }

    /// Put `value` in the control without reporting an edit.
    fn write(&mut self, value: &Value, window: &mut Window, cx: &mut Context<'_, Self>) {
        let format = Format::of(cx);
        let editing = self
            .focus_handles(cx)
            .first()
            .is_some_and(|f| f.is_focused(window));
        let text = self.line_text(value, editing, cx);
        let set =
            |input: &Entity<InputState>, text: SharedString, window: &mut Window, cx: &mut App| {
                input.update(cx, |s, cx| s.set_value(text, window, cx));
            };
        let day = match value {
            Value::Date(d) => *d,
            Value::DateTime(d) => d.map(|d| d.date()),
            _ => None,
        };
        let at = match value {
            Value::Time(t) => *t,
            Value::DateTime(d) => d.map(|d| d.time()),
            _ => None,
        };
        match &mut self.editor {
            Editor::Line(input) => set(input, text, window, cx),
            Editor::Area(area) => area.update(cx, |s, cx| s.set_value(text, window, cx)),
            Editor::Select(select) => {
                let choice = value.choice().cloned();
                select.update(cx, |s, cx| match choice {
                    Some(choice) => s.set_selected_value(&choice, window, cx),
                    None => s.set_selected_index(None, window, cx),
                });
            }
            Editor::Date(date) => write_date(date, day, &format, window, cx),
            Editor::Time(time) => set(&time.input, time_value_text(at, &format), window, cx),
            Editor::DateTime(date, time) => {
                write_date(date, day, &format, window, cx);
                set(&time.input, time_value_text(at, &format), window, cx);
            }
            Editor::Check { value: on, .. } => *on = value.flag().unwrap_or_default(),
        }
    }

    fn input_event(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        match event {
            InputEvent::Change => self.edited(window, cx),
            InputEvent::Focus => {
                if self.spec.numeric()
                    && let Some(value) = self.value(cx)
                {
                    // Edit the digits without their group separators.
                    let text = self.line_text(&value, true, cx);
                    if let Editor::Line(input) = &self.editor {
                        input.update(cx, |s, cx| s.set_value(text, window, cx));
                    }
                }
            }
            // Focus may only be moving within the field (date to time, into a
            // picker): decide once it has landed.
            InputEvent::Blur => cx.defer_in(window, |this, window, cx| this.left(window, cx)),
            InputEvent::PressEnter { .. } => self.entered(window, cx),
        }
    }

    /// Enter in a line: the value is kept as typed, shown in its own form ("1450"
    /// becomes "1450.00"), checked, and saved at once in a form that saves as you go.
    /// A field being edited shows its value as text again.
    fn entered(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !matches!(self.editor, Editor::Line(_)) {
            return;
        }
        if !self.check(cx) {
            return;
        }
        self.pause = None;
        if let Some(value) = self.value(cx).filter(|_| !self.uses_calculated()) {
            self.write(&value, window, cx);
        }
        if self.end_edit(cx) {
            self.refocus_edit(window);
        }
        cx.emit(FieldEvent::Committed);
        cx.notify();
    }

    /// Focus may have left the field: if it did, show the value in its own form,
    /// check it, and tell the form.
    fn left(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_focused(window, cx) {
            return;
        }
        self.pause = None;
        self.end_edit(cx);
        if let Some(value) = self.value(cx).filter(|_| !self.uses_calculated()) {
            let numeric = self.spec.numeric();
            if numeric || matches!(value, Value::Date(_) | Value::Time(_) | Value::DateTime(_)) {
                self.write(&value, window, cx);
            }
        }
        self.check(cx);
        cx.emit(FieldEvent::Left);
    }

    /// The user changed the text.
    fn edited(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.spec.calculated.is_some() {
            self.overridden = true;
        }
        // An error goes as soon as the value is right; it never appears while typing.
        if self.error.is_some() {
            self.error = self.problem(cx);
        }
        if matches!(self.mark, SaveMark::Saved | SaveMark::Fading) {
            self.mark = SaveMark::Idle;
            self.mark_task = None;
        }
        if self.autosave {
            self.pause = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                this.update(cx, |_, cx| cx.emit(FieldEvent::Paused)).ok();
            }));
        }
        // A typed date moves the calendar to it.
        if let Editor::Date(date) | Editor::DateTime(date, _) = &self.editor {
            let format = Format::of(cx);
            if let Ok(Some(day)) = read_date(&date.input.read(cx).value(), &format) {
                date.calendar.update(cx, |s, cx| s.set_date(Some(day), cx));
            }
        }
        cx.emit(FieldEvent::Edited);
        cx.notify();
    }

    /// A value was picked at once (a choice, a date, a time, a tick).
    fn committed(&mut self, cx: &mut Context<'_, Self>) {
        self.error = self.problem(cx);
        if matches!(self.mark, SaveMark::Saved | SaveMark::Fading) {
            self.mark = SaveMark::Idle;
        }
        cx.emit(FieldEvent::Edited);
        cx.emit(FieldEvent::Committed);
        cx.notify();
    }

    fn date_picked(
        &mut self,
        day: Option<NaiveDate>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let format = Format::of(cx);
        if let Editor::Date(date) | Editor::DateTime(date, _) = &self.editor {
            let text = day.map(|d| format.full_date(d).text).unwrap_or_default();
            date.input.update(cx, |s, cx| {
                s.set_value(SharedString::from(text), window, cx)
            });
            let input = date.input.focus_handle(cx);
            self.close_picker(window, cx);
            input.focus(window, cx);
        }
        self.committed(cx);
    }

    /// The time picker set the hour (it stays open) or the minute (it closes).
    fn time_picked(
        &mut self,
        hour: Option<u32>,
        minute: Option<u32>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let format = Format::of(cx);
        let Some(time) = self.time_part() else {
            return;
        };
        let input = time.input.clone();
        let current = read_time(&input.read(cx).value()).ok().flatten();
        let h = hour.unwrap_or_else(|| current.map_or(9, |t| t.hour()));
        let m = minute.unwrap_or_else(|| current.map_or(0, |t| t.minute()));
        let at = NaiveTime::from_hms_opt(h, m, 0);
        input.update(cx, |s, cx| {
            s.set_value(time_value_text(at, &format), window, cx)
        });
        if minute.is_some() {
            self.close_picker(window, cx);
            input.focus_handle(cx).focus(window, cx);
        }
        self.committed(cx);
    }

    fn time_part(&self) -> Option<&TimePart> {
        match &self.editor {
            Editor::Time(time) | Editor::DateTime(_, time) => Some(time),
            _ => None,
        }
    }

    /// Up and Down in a time control move it by the step.
    fn time_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() || !matches!(key, "up" | "down") {
            return;
        }
        let Some(time) = self.time_part() else {
            return;
        };
        let input = time.input.clone();
        if !input.focus_handle(cx).is_focused(window) {
            return;
        }
        cx.stop_propagation();
        let format = Format::of(cx);
        let current = read_time(&input.read(cx).value()).ok().flatten();
        let next = match current {
            Some(at) => step_time(at, self.spec.step_minutes(), key == "up"),
            None => NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default(),
        };
        input.update(cx, |s, cx| {
            s.set_value(time_value_text(Some(next), &format), window, cx);
        });
        self.edited(window, cx);
    }

    fn toggled(&mut self, on: bool, cx: &mut Context<'_, Self>) {
        if let Editor::Check { value, .. } = &mut self.editor {
            *value = on;
        }
        self.committed(cx);
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(picker) = self.picker.take() {
            crate::overlay::release(&picker_key(cx.entity_id(), picker), window, cx);
            cx.notify();
        }
    }

    fn set_picker_open(
        &mut self,
        picker: Picker,
        open: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if open == (self.picker == Some(picker)) {
            return;
        }
        if open {
            self.picker = Some(picker);
            let this = cx.entity().downgrade();
            crate::overlay::claim(
                OverlayKind::Popover,
                picker_key(cx.entity_id(), picker),
                move |_, cx| {
                    this.update(cx, |this, cx| {
                        this.picker = None;
                        cx.notify();
                    })
                    .ok();
                },
                window,
                cx,
            );
        } else {
            self.close_picker(window, cx);
            // Closed without a pick: the field may have been left.
            cx.defer_in(window, |this, window, cx| this.left(window, cx));
        }
        cx.notify();
    }

    fn render_control(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let invalid = self.error.is_some();
        match &self.editor {
            Editor::Line(input) => {
                let unit = match &self.spec.kind {
                    Kind::Money(currency) if self.spec.unit.is_none() => {
                        Some(SharedString::from(currency.symbol.to_string()))
                    }
                    _ => self.spec.unit.clone(),
                };
                TextField::new(input)
                    .invalid(invalid)
                    .figures(self.spec.numeric())
                    .when_some(unit, TextField::unit)
                    .into_any_element()
            }
            Editor::Area(area) => {
                let focused = area.focus_handle(cx).is_focused(window);
                field_frame(focused, invalid, cx)
                    .items_start()
                    .py(space::S6)
                    .child(Textarea::new(area).appearance(false).type_body().w_full())
                    .into_any_element()
            }
            Editor::Select(select) => {
                let mut el = Select::new(select)
                    .type_body()
                    .h(t.metrics.control)
                    .rounded(t.radius_surface)
                    // A field's fill; its edge at rest is the theme's `input`, the
                    // divider.
                    .bg(role.control)
                    .placeholder(
                        self.spec
                            .placeholder
                            .clone()
                            .unwrap_or_else(|| crate::l10n::kt!(cx, "kit-form-select").into()),
                    );
                if invalid {
                    el = el.border_color(role.bad.solid);
                }
                el.into_any_element()
            }
            Editor::Date(date) => self.date_control(date, invalid, window, cx),
            Editor::Time(time) => self
                .time_control(time, invalid, window, cx)
                .into_any_element(),
            Editor::DateTime(date, time) => div()
                .flex()
                .gap(space::S8)
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.date_control(date, invalid, window, cx)),
                )
                .child(
                    div()
                        .w(px(128.))
                        .flex_none()
                        .child(self.time_control(time, invalid, window, cx)),
                )
                .into_any_element(),
            Editor::Check { value, focus } => Checkbox::new(("kit-checkbox", cx.entity_id()))
                .label(self.spec.label.clone())
                .checked(*value)
                .track_focus(focus)
                .on_click(cx.listener(|this, on: &bool, _, cx| this.toggled(*on, cx)))
                .into_any_element(),
        }
    }

    /// A typed date with the calendar's button at its end.
    fn date_control(
        &self,
        date: &DatePart,
        invalid: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let calendar = date.calendar.clone();
        let calendar_focus = calendar.read(cx).focus_handle().clone();
        let field = TextField::new(&date.input).invalid(invalid).figures(true);
        self.picker_control(
            Picker::Date,
            field,
            PickerButton {
                id: "kit-date-button",
                icon: Icon::Calendar,
                focus: date.button.clone(),
                open: self.picker == Some(Picker::Date),
                on_toggle: None,
            },
            &calendar_focus,
            move |_, _| calendar.clone().into_any_element(),
            window,
            cx,
        )
    }

    /// A typed time with the hour and minute picker's button at its end.
    fn time_control(
        &self,
        time: &TimePart,
        invalid: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        let current = read_time(&time.input.read(cx).value()).ok().flatten();
        let step = self.spec.step_minutes();
        let this = cx.entity().downgrade();
        let panel = time.panel.clone();
        let field = TextField::new(&time.input).invalid(invalid).figures(true);
        let control = self.picker_control(
            Picker::Time,
            field,
            PickerButton {
                id: "kit-time-button",
                icon: Icon::Clock,
                focus: time.button.clone(),
                open: self.picker == Some(Picker::Time),
                on_toggle: None,
            },
            &time.panel,
            move |_, cx| time_panel(&this, &panel, current, step, cx),
            window,
            cx,
        );
        div()
            .w_full()
            .capture_key_down(cx.listener(Self::time_key))
            .child(control)
    }

    /// A field with its picker's button at its end and the picker's popover under the
    /// whole field: left-aligned with it, right-aligned only when the window has no room
    /// to its right ([`picker_anchor`]). The button opens and closes it (a press, Enter
    /// or Space); focus moves into the picker (`content_focus`) as it opens.
    #[allow(clippy::too_many_arguments)]
    fn picker_control(
        &self,
        picker: Picker,
        field: TextField,
        button: PickerButton,
        content_focus: &FocusHandle,
        content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let open = button.open;
        let key = picker_key(cx.entity_id(), picker);
        // The field's bounds and the picker's width, from the frames before.
        let room = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(key.clone()), "room".into()),
                cx,
                |_, _| Rc::new(Cell::new(PickerRoom::default())),
            )
            .read(cx)
            .clone();
        let anchor = picker_anchor(
            room.get().field,
            room.get().width,
            window.viewport_size().width,
        );
        let this = cx.entity().downgrade();
        let button = PickerButton {
            // Toggled from what showed when drawn: a press that closed the picker as a
            // press outside it does not open it again.
            on_toggle: Some(Rc::new(move |window, cx| {
                this.update(cx, |this, cx| {
                    this.set_picker_open(picker, !open, window, cx)
                })
                .ok();
            })),
            ..button
        };
        let measure_field = {
            let room = room.clone();
            canvas(
                move |bounds, _, _| {
                    room.set(PickerRoom {
                        field: bounds,
                        ..room.get()
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };
        let popover = Popover::new(key)
            .anchor(anchor)
            // The popover hangs from a line along the field's bottom edge, as wide as the
            // field: the line is the trigger it measures, and nothing to press.
            .trigger(PickerAnchor)
            .trigger_style(StyleRefinement::default().w_full())
            .open(open)
            .on_open_change(cx.listener(move |this, open: &bool, window, cx| {
                this.set_picker_open(picker, *open, window, cx);
            }))
            .track_focus(content_focus)
            .bg(role.overlay)
            .text_color(role.text)
            .rounded(radius::SURFACE)
            // The overlay's anatomy: a menu's inset; the grid sets the size.
            .p(space::S8)
            .content(move |_, window, cx| {
                let room = room.clone();
                div()
                    .debug_selector(|| "kit-picker".into())
                    .relative()
                    .child(content(window, cx))
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                let width = bounds.size.width;
                                if room.get().width != width {
                                    room.set(PickerRoom {
                                        width,
                                        ..room.get()
                                    });
                                    // The anchor may change with the width.
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
            });
        div()
            .debug_selector(|| "kit-picker-field".into())
            .relative()
            .w_full()
            .child(field.suffix(button))
            .child(measure_field)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(0.))
                    .child(popover),
            )
            .into_any_element()
    }

    fn render_label_row(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let texts = crate::l10n::Texts::of(cx);
        let checkbox = matches!(self.spec.kind, Kind::Checkbox);
        let calculated = self.calculation_mark(window, cx);
        div()
            .flex()
            .items_center()
            .gap(space::S8)
            .min_w_0()
            .when(!checkbox, |el| {
                el.child(div().type_label().child(self.spec.label.clone()))
            })
            .when(self.spec.optional, |el| {
                el.child(
                    div()
                        .type_caption()
                        .text_color(role.muted)
                        .child(crate::l10n::kt!(texts, "kit-form-optional")),
                )
            })
            .children(calculated)
            .children(self.render_mark(cx))
            .into_any_element()
    }

    /// How a calculated value stands: "Calculated" (muted, the calculator) while the
    /// field follows the calculation; "Set by you" with a reset button that brings
    /// the calculation back ("Use calculated") once the user set a value.
    fn calculation_mark(&self, window: &Window, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let hint = self.calculation_hint(cx)?;
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(space::S2)
                .child(hint)
                .children(self.calculation_reset(window, cx))
                .into_any_element(),
        )
    }

    /// The calculation's hint alone: "Calculated" or "Set by you", muted, with its
    /// icon.
    fn calculation_hint(&self, cx: &App) -> Option<AnyElement> {
        self.spec.calculated.as_ref()?;
        let role = tokens(cx).color.role;
        let texts = crate::l10n::Texts::of(cx);
        let id = self.spec.id.clone();
        let (glyph, text) = if self.overridden {
            (Icon::Edit, crate::l10n::kt!(texts, "kit-form-set-by-you"))
        } else {
            (
                Icon::Calculated,
                crate::l10n::kt!(texts, "kit-form-calculated"),
            )
        };
        let overridden = self.overridden;
        Some(
            div()
                .debug_selector(move || {
                    if overridden {
                        format!("field-set-by-you-{id}")
                    } else {
                        format!("field-calculated-{id}")
                    }
                })
                .flex()
                .flex_none()
                .items_center()
                .gap(space::S4)
                .type_caption()
                .text_color(role.muted)
                .child(icon(glyph).size(IconSize::Text).color(role.muted))
                .child(text)
                .into_any_element(),
        )
    }

    /// The reset that brings the calculation back ("Use calculated"), once the user
    /// set a value.
    fn calculation_reset(&self, window: &Window, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if self.spec.calculated.is_none() || !self.overridden {
            return None;
        }
        let texts = crate::l10n::Texts::of(cx);
        Some(
            small_icon_action(
                ("use-calculated", cx.entity_id().as_u64()),
                Icon::Reset,
                crate::l10n::kt!(texts, "kit-form-use-calculated").into(),
                &self.action_focus,
                window,
                cx,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.use_calculated(window, cx);
            }))
            .into_any_element(),
        )
    }

    /// What this row needs of its list's columns ([`RowColumns`]).
    pub(crate) fn row_needs(&self, window: &Window, cx: &App) -> RowColumns {
        use crate::parts::data::measure::{Face, text_width};
        let t = tokens(cx);
        let texts = crate::l10n::Texts::of(cx);
        let hint = if self.spec.calculated.is_some() {
            let widest = [
                crate::l10n::kt!(texts, "kit-form-calculated"),
                crate::l10n::kt!(texts, "kit-form-set-by-you"),
            ]
            .iter()
            .map(|words| text_width(words, Face::Caption, window, cx))
            .fold(px(0.), Pixels::max);
            IconSize::Text.px(t.density) + space::S4 + widest
        } else {
            px(0.)
        };
        let shown = if self.shows_text() {
            text_width(&self.display_value(cx).text, Face::BodyMedium, window, cx).ceil()
        } else {
            px(0.)
        };
        // The input a row is edited in takes the value's column and the Edit button's
        // slot: a width the field asks for, else room for a short value (a select
        // or a picker, always shown as its control, keeps a control's width).
        let input = match (self.spec.width, &self.editor) {
            (Some(width), _) => width - space::S4 - t.metrics.control,
            (None, Editor::Line(_)) => px(ROW_VALUE_MIN_WIDTH),
            (None, _) => px(ROW_CONTROL_WIDTH) - space::S4 - t.metrics.control,
        };
        RowColumns {
            hint: hint.ceil(),
            value: shown.max(input).min(px(ROW_VALUE_MAX_WIDTH)),
        }
    }

    /// Take the column widths of the list this row is in.
    pub(crate) fn set_columns(&mut self, columns: RowColumns, cx: &mut Context<'_, Self>) {
        if self.columns != Some(columns) {
            self.columns = Some(columns);
            cx.notify();
        }
    }

    /// The value as text, for [`Self::shows_text`]: money and numbers in the
    /// locale's form with their unit muted; empty text as its placeholder, muted.
    fn display_value(&self, cx: &App) -> Formatted {
        let format = Format::of(cx);
        let value = self.state(cx).map(|(value, _)| value);
        match (value, &self.spec.kind) {
            (Some(Value::Money(Some(minor))), Kind::Money(currency)) => {
                format.money(minor, currency)
            }
            (Some(Value::Number(Some(n))), Kind::Number { decimals }) => {
                let mut shown = Formatted::from(number_text(n, *decimals, &format, false));
                if let Some(unit) = &self.spec.unit {
                    shown.text.push(' ');
                    let start = shown.text.len();
                    shown.text.push_str(unit);
                    shown.units.push(start..shown.text.len());
                }
                shown
            }
            (Some(Value::Text(text)), _) if !text.is_empty() => Formatted::from(text),
            _ => {
                let mut shown = Formatted::from(self.spec.placeholder.clone().unwrap_or_default());
                shown.tone = Tone::Muted;
                shown
            }
        }
    }

    /// The value as text with its Edit button ("Set a value" for a calculated one),
    /// in the control's place: a click on the text edits it too. In a row (`group`)
    /// the button shows while the row is hovered or the button has focus (its place
    /// is kept), and the value sits right aligned in its column, `width` wide.
    fn render_value_text(
        &self,
        group: Option<SharedString>,
        width: Option<Pixels>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let c = t.color;
        let texts = crate::l10n::Texts::of(cx);
        let id = self.spec.id.clone();
        let tooltip = if self.uses_calculated() {
            crate::l10n::kt!(texts, "kit-form-set-value")
        } else {
            crate::l10n::kt!(texts, "kit-form-edit")
        };
        let shown = group.is_none() || self.edit_focus.is_focused(window);
        let align_end = group.is_some();
        let edit = Button::icon_only(("field-edit", cx.entity_id().as_u64()), icon(Icon::Edit))
            .tooltip(tooltip)
            .track_focus(&self.edit_focus)
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.begin_edit(window, cx);
            }));
        div()
            .flex()
            .items_center()
            .gap(space::S4)
            .h(t.metrics.control)
            .min_w_0()
            .when(align_end, |el| el.justify_end())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .min_w_0()
                    .when_some(width, |el, width| el.flex_none().w(width))
                    .child(
                        div()
                            .id(("field-value", cx.entity_id().as_u64()))
                            .debug_selector(move || format!("field-value-{id}"))
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.begin_edit(window, cx)),
                            )
                            .child(
                                value_text(&self.display_value(cx), &c)
                                    .type_figure()
                                    .medium(),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .when(!shown, |el| el.opacity(0.))
                    .when_some(group, |el, group| el.group_hover(group, |s| s.opacity(1.)))
                    .child(edit),
            )
            .into_any_element()
    }

    /// The field as a row of a list of values ([`Field::row`]): the label on the
    /// left; on the right, in columns its list shares ([`RowColumns`]), the
    /// calculation's hint, its reset, and the value as text with its Edit button, or
    /// the input while it is edited. A slot with nothing in it keeps its place, so
    /// the rows' hints start, and their values end, at one line.
    fn render_row(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let texts = crate::l10n::Texts::of(cx);
        let text = self.shows_text();
        let group: SharedString = format!("kit-value-row-{}", cx.entity_id()).into();
        // The list's columns, widened to this row's own needs until the list measures
        // again (a value just set wider than the others).
        let own = self.row_needs(window, cx);
        let columns = self.columns.map_or(own, |c| c.max(own));
        let value = if text {
            self.render_value_text(Some(group.clone()), Some(columns.value), window, cx)
        } else {
            div()
                .w(columns.value + space::S4 + t.metrics.control)
                .flex_none()
                .child(self.render_control(window, cx))
                .into_any_element()
        };
        let hint = (columns.hint > px(0.)).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(space::S2)
                .child(
                    div()
                        .flex_none()
                        .w(columns.hint)
                        .children(self.calculation_hint(cx)),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(RESET_SLOT))
                        .children(self.calculation_reset(window, cx)),
                )
        });
        let id = self.spec.id.clone();
        div()
            .id(("value-row", cx.entity_id().as_u64()))
            .debug_selector(move || format!("value-row-{id}"))
            .group(group.clone())
            .flex()
            .items_center()
            .gap(space::S12)
            .h(t.metrics.control + space::S4)
            .when(text, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.begin_edit(window, cx)))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(space::S8)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .type_body()
                            .text_color(role.muted)
                            .child(self.spec.label.clone()),
                    )
                    .when(self.spec.optional, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .type_caption()
                                .text_color(role.faint)
                                .child(crate::l10n::kt!(texts, "kit-form-optional")),
                        )
                    })
                    .children(self.render_mark(cx)),
            )
            .children(hint)
            .child(div().flex_none().child(value))
            .into_any_element()
    }

    fn render_mark(&self, cx: &App) -> Option<AnyElement> {
        let role = tokens(cx).color.role;
        let texts = crate::l10n::Texts::of(cx);
        let saved = || {
            div()
                .flex()
                .items_center()
                .gap(space::S4)
                .type_caption()
                .text_color(role.good.text)
                .child(icon(Icon::Done).size(IconSize::Text).color(role.good.text))
                .child(crate::l10n::kt!(texts, "kit-form-saved"))
        };
        match &self.mark {
            SaveMark::Saving => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S4)
                    .type_caption()
                    .text_color(role.muted)
                    .child(spinner().size(IconSize::Text).color(role.muted))
                    .child(crate::l10n::kt!(texts, "kit-form-saving"))
                    .into_any_element(),
            ),
            SaveMark::Saved => Some(saved().into_any_element()),
            SaveMark::Fading => {
                let duration = motion::motion(cx).toast();
                Some(
                    saved()
                        .with_animation(
                            ElementId::Name("kit-saved-fade".into()),
                            Animation::new(duration).with_easing(motion::ease_out),
                            |el, delta| el.opacity(1. - delta),
                        )
                        .into_any_element(),
                )
            }
            SaveMark::Idle | SaveMark::Failed(_) => None,
        }
    }
}

impl Render for FormField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let role = tokens(cx).color.role;
        let texts = crate::l10n::Texts::of(cx);
        let checkbox = matches!(self.spec.kind, Kind::Checkbox);
        let row = self.spec.row && !checkbox;
        let (label_row, control) = if row {
            (self.render_row(window, cx), None)
        } else if self.shows_text() {
            (
                self.render_label_row(window, cx),
                Some(self.render_value_text(None, None, window, cx)),
            )
        } else {
            (
                self.render_label_row(window, cx),
                Some(self.render_control(window, cx)),
            )
        };
        let failed = match &self.mark {
            SaveMark::Failed(message) => Some(
                problem_line(message.clone(), cx)
                    .child(
                        inline_action(
                            "retry",
                            crate::l10n::kt!(texts, "kit-state-try-again"),
                            &self.retry_focus,
                            window,
                            cx,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(FieldEvent::Retry))),
                    )
                    .into_any_element(),
            ),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap(if row { space::S2 } else { space::S4 })
            .w_full()
            // Esc while editing puts back what the field held.
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.editing {
                    cx.stop_propagation();
                    this.cancel_edit(window, cx);
                }
            }))
            .map(|el| {
                if checkbox {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(space::S8)
                            .children(control)
                            .child(label_row),
                    )
                } else if row {
                    el.child(label_row)
                } else {
                    el.child(label_row).child(
                        div()
                            .w_full()
                            .when_some(self.spec.width, |el, w| el.max_w(w))
                            .children(control),
                    )
                }
            })
            .children(
                self.error
                    .clone()
                    .map(|error| problem_line(error, cx).into_any_element()),
            )
            .children(failed)
            .children(
                self.spec
                    .hint
                    .clone()
                    .map(|hint| div().type_caption().text_color(role.muted).child(hint)),
            )
    }
}

fn write_date(
    date: &DatePart,
    day: Option<NaiveDate>,
    format: &Format,
    window: &mut Window,
    cx: &mut App,
) {
    let text: SharedString = day
        .map(|d| format.full_date(d).text)
        .unwrap_or_default()
        .into();
    date.input.update(cx, |s, cx| s.set_value(text, window, cx));
    date.calendar.update(cx, |s, cx| s.set_date(day, cx));
}

fn time_value_text(at: Option<NaiveTime>, format: &Format) -> SharedString {
    at.map(|at| time_text(at, format))
        .unwrap_or_default()
        .into()
}

/// The time picker: the hours of the day, then the minutes at the step.
fn time_panel(
    field: &WeakEntity<FormField>,
    panel: &FocusHandle,
    current: Option<NaiveTime>,
    step: u32,
    cx: &App,
) -> AnyElement {
    let t = tokens(cx);
    let role = t.color.role;
    let texts = crate::l10n::Texts::of(cx);
    let cell = |id: ElementId, text: String, selected: bool, pick: Pick| {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .h(t.metrics.control)
            .rounded(radius::CONTROL)
            .type_figure()
            .cursor_pointer()
            .map(|el| {
                if selected {
                    el.bg(role.accent).text_color(role.on_accent)
                } else {
                    el.hover(move |s| s.bg(role.hover))
                }
            })
            .on_click(move |_, window, cx| pick(window, cx))
            .child(text)
    };
    let grid = |cols: u16| div().grid().grid_cols(cols).gap(space::S2);
    let heading = |text: String| div().type_caption().text_color(role.muted).child(text);
    let hours = (0..24).map(|h| {
        let field = field.clone();
        cell(
            ElementId::NamedInteger("kit-hour".into(), u64::from(h)),
            format!("{h:02}"),
            current.is_some_and(|c| c.hour() == h),
            Rc::new(move |window, cx| {
                field
                    .update(cx, |f, cx| f.time_picked(Some(h), None, window, cx))
                    .ok();
            }),
        )
    });
    let minutes = (0..60)
        .step_by(usize::try_from(step).unwrap_or(5))
        .map(|m| {
            let field = field.clone();
            cell(
                ElementId::NamedInteger("kit-minute".into(), u64::from(m)),
                format!("{m:02}"),
                current.is_some_and(|c| c.minute() == m),
                Rc::new(move |window, cx| {
                    field
                        .update(cx, |f, cx| f.time_picked(None, Some(m), window, cx))
                        .ok();
                }),
            )
        });
    div()
        .track_focus(panel)
        .flex()
        .flex_col()
        .gap(space::S8)
        // As wide as the date picker's month: seven days.
        .w(t.metrics.control * 7.)
        .child(heading(crate::l10n::kt!(texts, "kit-form-hour")))
        .child(grid(6).children(hours))
        .child(heading(crate::l10n::kt!(texts, "kit-form-minute")))
        .child(grid(6).children(minutes))
        .into_any_element()
}

/// Opens a picker when closed, closes it when open.
type Toggle = Rc<dyn Fn(&mut Window, &mut App)>;

/// A picker's button at the end of a field: a tab stop; a press, Enter or Space opens
/// or closes the picker; keyboard focus shows the kit's ring.
#[derive(IntoElement)]
struct PickerButton {
    id: &'static str,
    icon: Icon,
    focus: FocusHandle,
    open: bool,
    /// Opens the picker when closed, closes it when open.
    on_toggle: Option<Toggle>,
}

impl RenderOnce for PickerButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let role = tokens(cx).color.role;
        let ring = focus_visible(&self.focus, window, cx);
        let on_press = self.on_toggle.clone();
        let on_key = self.on_toggle;
        let id = self.id;
        div()
            .id(id)
            .debug_selector(move || id.into())
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(22.))
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |s| s.bg(role.hover))
            .when(self.open, |el| el.bg(role.hover))
            .focus_ring(ring, radius::CONTROL, cx)
            .when_some(on_press, |el, toggle| {
                el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    toggle(window, cx);
                })
            })
            // The press acts on the way down; Enter and Space on the way up.
            .when_some(on_key, |el, toggle| {
                el.on_click(move |event, window, cx| {
                    if event.is_keyboard() {
                        toggle(window, cx);
                    }
                })
            })
            .child(icon(self.icon).size(IconSize::Text).color(if self.open {
                role.text
            } else {
                role.muted
            }))
    }
}

/// What a picker's popover measures to hang from: a line the field's width along its
/// bottom edge, nothing to see or press.
#[derive(IntoElement)]
struct PickerAnchor;

impl Selectable for PickerAnchor {
    fn selected(self, _: bool) -> Self {
        self
    }

    fn is_selected(&self) -> bool {
        false
    }
}

impl RenderOnce for PickerAnchor {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().w_full().h(px(0.))
    }
}

/// The field a picker opens under, and the picker's width, as last drawn.
#[derive(Clone, Copy, Debug, Default)]
struct PickerRoom {
    field: Bounds<Pixels>,
    width: Pixels,
}

/// A picker's width before it has been drawn: about a month's grid.
const PICKER_WIDTH: Pixels = px(240.);

/// Where a picker of `width` opens under `field` in a window `viewport` wide: left-
/// aligned with the field (`TopLeft`), unless it would run past the window's right
/// edge and right-aligning it with the field (`TopRight`) keeps it inside.
pub(crate) fn picker_anchor(field: Bounds<Pixels>, width: Pixels, viewport: Pixels) -> Anchor {
    // The popup keeps this much from the window's edges.
    let margin = px(8.);
    let width = if width > px(0.) { width } else { PICKER_WIDTH };
    let fits_right = field.left() + width <= viewport - margin;
    let fits_left = field.right() - width >= margin;
    if fits_right || !fits_left {
        Anchor::TopLeft
    } else {
        Anchor::TopRight
    }
}

/// A line saying what is wrong: the Failed icon and the sentence, in the bad status's
/// text colour.
fn problem_line(message: SharedString, cx: &App) -> crate::gpui::Div {
    let bad = tokens(cx).color.role.bad.text;
    div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(space::S6)
        .type_body()
        .text_color(bad)
        .child(icon(Icon::Failed).fill().size(IconSize::Text).color(bad))
        .child(message)
}

/// A small action in a field's text (Use calculated, Try again): link-coloured
/// words, a tab stop, Enter and Space press it.
fn inline_action(
    id: &'static str,
    label: String,
    focus: &FocusHandle,
    window: &Window,
    cx: &mut App,
) -> crate::gpui::Stateful<crate::gpui::Div> {
    let role = tokens(cx).color.role;
    let ring = focus_visible(focus, window, cx);
    div()
        .id(id)
        .track_focus(focus)
        .relative()
        .focus_ring(ring, radius::CONTROL, cx)
        .flex_none()
        .px(space::S4)
        .rounded(radius::CONTROL)
        .type_caption()
        .font_weight(crate::gpui::FontWeight::MEDIUM)
        .text_color(role.link)
        .cursor_pointer()
        .hover(|s| s.underline())
        .child(label)
}

/// A small icon button in a field's text (Use calculated beside "Set by you"): the
/// caption's height, its words in a tooltip, a tab stop, Enter and Space press it.
fn small_icon_action(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: SharedString,
    focus: &FocusHandle,
    window: &Window,
    cx: &mut App,
) -> crate::gpui::Stateful<crate::gpui::Div> {
    let role = tokens(cx).color.role;
    let ring = focus_visible(focus, window, cx);
    div()
        .id(id)
        .track_focus(focus)
        .tab_index(0)
        .relative()
        .focus_ring(ring, radius::CONTROL, cx)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded(radius::CONTROL)
        .text_color(role.muted)
        .cursor_pointer()
        .hover(move |s| s.bg(role.hover).text_color(role.text))
        .tooltip(move |window, cx| crate::keyboard::tooltip_for(label.clone(), None, window, cx))
        .child(icon(glyph).size(IconSize::Text))
}

fn picker_key(entity: crate::gpui::EntityId, picker: Picker) -> ElementId {
    ElementId::Name(format!("kit-{picker:?}-picker-{entity}").into())
}

/// Two saved states are the same: both follow the calculation, or both hold the same
/// typed value.
fn same(a: &(Value, bool), b: &(Value, bool)) -> bool {
    (a.1 && b.1) || a == b
}
