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
//! the date's calendar (gpui-component's) moves by day with the arrows and by month
//! with Page Up and Page Down, Enter picks; the time's picker lists hours and the
//! minutes at the field's step, and Up and Down move a typed time by the step.
//! The calendar's month and weekday names are English in either locale:
//! gpui-component ships no German strings and keeps its translations private to the
//! crate, so `format::Locale` cannot reach them.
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
//! A field the app calculates ([`Field::calculated`]) shows the calculation with a
//! "Calculated" badge beside its label. Once the user types over it, the badge
//! becomes a "Use calculated" button that brings the calculation back. The app
//! updates the calculation with [`Form::set_calculated`] when what it depends on
//! changes ([`FormEvent::Edited`]).

mod field;
mod model;
mod value;

#[cfg(test)]
mod tests;

#[cfg(test)]
use field::picker_anchor;
pub use field::{
    Choice, Entry, Field, FieldEvent, FormField, PAUSE, SAVED_FOR, SaveMark, TIME_STEP,
};
pub use model::{Form, FormEvent, FormStatus, destructive_section};
pub use value::{
    Unreadable, Value, money_text, number_text, read_date, read_money, read_number, read_time,
    step_time, time_text,
};

use crate::format::Locale;
use crate::gpui::SharedString;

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

/// The kit's own words in forms, by locale.
#[derive(Clone, Copy)]
struct Words(Locale);

impl Words {
    fn pick(self, en: &'static str, de: &'static str) -> &'static str {
        self.0.pick(en, de)
    }

    fn fill_in(self) -> &'static str {
        self.pick("Fill in this field", "Füll dieses Feld aus")
    }

    fn pick_one(self) -> &'static str {
        self.pick("Pick one of the options", "Wähl eine der Möglichkeiten")
    }

    fn tick(self) -> &'static str {
        self.pick("Tick this box", "Setz hier ein Häkchen")
    }

    fn enter_amount(self, example: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter an amount, like {example}"),
            Locale::De => format!("Gib einen Betrag ein, etwa {example}"),
        }
    }

    fn whole_number(self, example: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a whole number, like {example}"),
            Locale::De => format!("Gib eine ganze Zahl ein, etwa {example}"),
        }
    }

    fn decimal_number(self, places: &str, example: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a number with up to {places}, like {example}"),
            Locale::De => format!("Gib eine Zahl mit bis zu {places} ein, etwa {example}"),
        }
    }

    fn number_between(self, min: &str, max: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a number from {min} to {max}"),
            Locale::De => format!("Gib eine Zahl von {min} bis {max} ein"),
        }
    }

    fn number_at_least(self, min: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a number of at least {min}"),
            Locale::De => format!("Gib eine Zahl ab {min} ein"),
        }
    }

    fn number_at_most(self, max: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a number of at most {max}"),
            Locale::De => format!("Gib eine Zahl bis {max} ein"),
        }
    }

    fn enter_date(self, example: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a date like {example}, or pick one"),
            Locale::De => format!("Gib ein Datum wie {example} ein oder wähl eins"),
        }
    }

    fn enter_time(self, example: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a time like {example}"),
            Locale::De => format!("Gib eine Uhrzeit wie {example} ein"),
        }
    }

    fn enter_date_time(self, date: &str, time: &str) -> String {
        match self.0 {
            Locale::En => format!("Enter a date and a time, like {date} and {time}"),
            Locale::De => format!("Gib Datum und Uhrzeit ein, etwa {date} und {time}"),
        }
    }
}
