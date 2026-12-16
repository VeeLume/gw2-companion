//! Forms: fields with a label above, checked when the user leaves them, saved the way
//! the app's store saves.
//!
//! # A field
//!
//! [`Field`] says what a field is (text, several lines, a number with its unit,
//! money, a date, a time, a date and time, a select, a checkbox), its label and
//! hint, whether it is optional, and what it says when the value is wrong. The form
//! makes a view of each ([`FormField`]); the app places them in its layout with
//! [`Form::field`]. The anatomy is fixed:
//!
//! - the label above the control, in the label role; "Optional" written beside an
//!   optional field's label (required is the default and unmarked);
//! - the control at the density's control height, the unit inside on the right,
//!   muted; numbers in tabular figures, grouped by the [`crate::format`] locale while
//!   not focused and read in it ("1.234,5" in German);
//! - what is wrong under the control, in the bad status's text colour with the
//!   Failed icon, saying what would be right ("Enter a whole number of hours, like
//!   6"), never just "Invalid";
//! - the hint under that, muted.
//!
//! Dates, times and dates with times are typed in the locale's order or picked:
//! the date's calendar (the kit's [`MonthGrid`]) names months and weekdays in the
//! locale's words and starts the week on the locale's first day; the arrows move a
//! day or a week, Page Up and Page Down a month, Home and End to the week's ends,
//! Enter picks and Esc closes. The time's picker lists hours and the minutes at the
//! field's step, and Up and Down move a typed time by the step.
//!
//! # Checking
//!
//! A field checks its value when the user leaves it, and the form checks every field
//! when it saves; a failed save puts focus in the first wrong field. An error never
//! appears while the user types, and goes as soon as the value becomes right.
//!
//! # Saving
//!
//! The app picks how a form saves by how its store saves, never both in one form:
//!
//! - [`Form::save_together`]: once something changed, the form's bar (the form
//!   rendered: `form.clone()` as a child, at the end of the form or page) says how
//!   many changes there are, with Discard and Save. Save shows it is running
//!   ([`super::Button::loading`]), then that it worked ([`super::Button::done`]).
//!   A failure shows in the bar and at the fields the store named, and keeps every
//!   edit. Leaving the page with changes asks first ([`Form::leave`]).
//! - [`Form::save_as_you_go`]: each field saves when the user leaves it, or after a
//!   pause in typing ([`PAUSE`]). Beside its label it says Saving, then Saved, which
//!   fades after [`SAVED_FOR`] (at once without motion). A failure stays at the field
//!   with Try again and keeps the typed value.
//!
//! Switches act at once and belong to no form: put a [`super::Switch`] in a row
//! beside the form's fields and act on its change. A destructive action sits apart at
//! the end of the page, with its own explanation ([`destructive_section`]).
//!
//! # Calculated values
//!
//! A field the app calculates ([`Field::calculated`]) shows the calculation as text,
//! not in an input, with a muted "Calculated" mark beside its label. Setting a value
//! by hand is an explicit step: the Edit button ("Set a value") or a click on the
//! value shows the input. A value the user set shows "Set by you" with a reset
//! button ("Use calculated") that brings the calculation back. The app updates the
//! calculation with [`Form::set_calculated`] when what it depends on changes
//! ([`FormEvent::Edited`]).
//!
//! # A list of values
//!
//! A page of many values (prices, rates, limits) is not a wall of inputs: fields made
//! with [`Field::row`] show as rows of a [`value_list`], label left and value right,
//! as text until edited. A click or the row's Edit button shows the input; Enter
//! keeps the value (saving it at once in a form that saves as you go), Esc puts back
//! what it held, and leaving it keeps it as Enter does. Calculated values work the
//! same in a row.
//!
//! # Values that arrive later
//!
//! A form built before its data loaded takes the store's values with
//! [`Form::set_saved`]; fields the user has already changed keep what they typed.

mod calendar;
mod field;
mod model;
mod value;

#[cfg(test)]
mod tests;

pub use calendar::{MonthGrid, MonthGridEvent, month_weeks, moved, week_days};
#[cfg(test)]
use field::picker_anchor;
pub use field::{
    Choice, Entry, Field, FieldEvent, FormField, PAUSE, SAVED_FOR, SaveMark, TIME_STEP,
};
pub use model::{Form, FormEvent, FormStatus, ValueList, destructive_section, value_list};
pub use value::{
    Unreadable, Value, money_text, number_text, read_date, read_money, read_number, read_time,
    step_time, time_text,
};

use crate::gpui::SharedString;
use crate::l10n::{Texts, kt};

/// Why a save failed: a sentence for the bar or the field, and what the store said
/// about particular fields (by id), which they show as what is wrong with them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveError {
    pub message: SharedString,
    pub fields: Vec<(SharedString, SharedString)>,
}

impl SaveError {
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
            fields: Vec::new(),
        }
    }

    /// The store refused field `id`'s value: `message` says what would be right.
    pub fn field(mut self, id: impl Into<SharedString>, message: impl Into<SharedString>) -> Self {
        self.fields.push((id.into(), message.into()));
        self
    }

    /// What field `id` says: the store's word about it, or the whole sentence.
    pub fn message_for(&self, id: &str) -> SharedString {
        self.fields
            .iter()
            .find(|(field, _)| field.as_ref() == id)
            .map_or_else(|| self.message.clone(), |(_, message)| message.clone())
    }
}

impl From<&'static str> for SaveError {
    fn from(message: &'static str) -> Self {
        Self::new(message)
    }
}

impl From<String> for SaveError {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

/// The kit's own words in forms, from its catalogue.
#[derive(Clone, Copy)]
struct Words(Texts);

impl Words {
    fn of(format: &crate::format::Format) -> Words {
        Words(format.texts())
    }

    fn fill_in(self) -> String {
        kt!(self.0, "kit-form-fill-in")
    }

    fn pick_one(self) -> String {
        kt!(self.0, "kit-form-pick-one")
    }

    fn tick(self) -> String {
        kt!(self.0, "kit-form-tick")
    }

    fn enter_amount(self, example: &str) -> String {
        kt!(self.0, "kit-form-enter-amount", example = example)
    }

    fn whole_number(self, example: &str) -> String {
        kt!(self.0, "kit-form-whole-number", example = example)
    }

    fn decimal_number(self, places: u8, example: &str) -> String {
        kt!(
            self.0,
            "kit-form-decimal-number",
            places = places,
            example = example
        )
    }

    fn number_between(self, min: &str, max: &str) -> String {
        kt!(self.0, "kit-form-number-between", min = min, max = max)
    }

    fn number_at_least(self, min: &str) -> String {
        kt!(self.0, "kit-form-number-at-least", min = min)
    }

    fn number_at_most(self, max: &str) -> String {
        kt!(self.0, "kit-form-number-at-most", max = max)
    }

    fn enter_date(self, example: &str) -> String {
        kt!(self.0, "kit-form-enter-date", example = example)
    }

    fn enter_time(self, example: &str) -> String {
        kt!(self.0, "kit-form-enter-time", example = example)
    }

    fn enter_date_time(self, date: &str, time: &str) -> String {
        kt!(self.0, "kit-form-enter-date-time", date = date, time = time)
    }
}
