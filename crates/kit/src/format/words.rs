//! Words: plural nouns, sentence lists and missing values.

use std::borrow::Cow;

use super::{Format, Formatted, Integer, Number, Tone};
use crate::l10n::kt;

/// Why a value is not there, said as muted words instead of a dash, a dot or a blank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Not started / Nicht begonnen.
    NotStarted,
    /// None yet / Noch keine.
    NoneYet,
    /// Unknown / Unbekannt.
    Unknown,
    /// Not read yet / Noch nicht gelesen: not loaded from its source yet.
    NotReadYet,
    /// Hidden by your key / Vom Schlüssel verborgen: the API key lacks the permission.
    HiddenByKey,
    /// Not sold / Nicht im Handel.
    NotSold,
    /// No price / Kein Preis.
    NoPrice,
    /// The app's own reason, in the current locale's language.
    Custom(Cow<'static, str>),
}

impl Missing {
    /// The reason in the formatter's locale.
    pub fn text(&self, f: &Format) -> String {
        match self {
            Missing::NotStarted => kt!(f, "kit-missing-not-started"),
            Missing::NoneYet => kt!(f, "kit-missing-none-yet"),
            Missing::Unknown => kt!(f, "kit-missing-unknown"),
            Missing::NotReadYet => kt!(f, "kit-missing-not-read-yet"),
            Missing::HiddenByKey => kt!(f, "kit-missing-hidden-by-key"),
            Missing::NotSold => kt!(f, "kit-missing-not-sold"),
            Missing::NoPrice => kt!(f, "kit-missing-no-price"),
            Missing::Custom(reason) => reason.to_string(),
        }
    }
}

impl Format {
    /// A missing value as its reason, muted.
    pub fn missing(&self, missing: &Missing) -> Formatted {
        Formatted::plain(missing.text(self)).with_tone(Tone::Muted)
    }

    /// A count with the app's noun, singular for exactly one; zero says so in words:
    /// 1 currency, 24 currencies, No currencies / 1 Währung, Keine Währungen.
    pub fn plural(&self, n: impl Integer, one: &str, many: &str) -> Formatted {
        let n = n.wide();
        let text = match n {
            0 => kt!(self, "kit-count-none", things = many),
            1 => format!("1 {one}"),
            _ => format!("{} {many}", Number::int(n).signed(self.style())),
        };
        Formatted::plain(text)
    }

    /// Items as a sentence list: Gold, karma and laurels / Gold, Karma und Lorbeeren.
    /// More than three name the first two and count the rest: Gold, karma and 22 more
    /// / Gold, Karma und 22 weitere. Items are shown as given (the app sets their
    /// case); no items read as None / Keine, muted.
    pub fn list<S: AsRef<str>>(&self, items: &[S]) -> Formatted {
        let item = |i: usize| items[i].as_ref();
        let text = match items.len() {
            0 => return Formatted::plain(kt!(self, "kit-list-none")).with_tone(Tone::Muted),
            1 => item(0).to_owned(),
            2 => kt!(self, "kit-list-two", first = item(0), second = item(1)),
            3 => kt!(
                self,
                "kit-list-three",
                first = item(0),
                second = item(1),
                third = item(2)
            ),
            n => kt!(
                self,
                "kit-list-more",
                first = item(0),
                second = item(1),
                count = n - 2
            ),
        };
        Formatted::plain(text)
    }
}
