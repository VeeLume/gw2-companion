//! Words: plural nouns, sentence lists and missing values.

use std::borrow::Cow;

use super::{Format, Formatted, Integer, Locale, Number, Tone};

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
    /// The reason in `locale`.
    pub fn text(&self, locale: Locale) -> &str {
        let (en, de) = match self {
            Missing::NotStarted => ("Not started", "Nicht begonnen"),
            Missing::NoneYet => ("None yet", "Noch keine"),
            Missing::Unknown => ("Unknown", "Unbekannt"),
            Missing::NotReadYet => ("Not read yet", "Noch nicht gelesen"),
            Missing::HiddenByKey => ("Hidden by your key", "Vom Schl\u{fc}ssel verborgen"),
            Missing::NotSold => ("Not sold", "Nicht im Handel"),
            Missing::NoPrice => ("No price", "Kein Preis"),
            Missing::Custom(reason) => return reason,
        };
        locale.pick(en, de)
    }
}

impl Format {
    /// A missing value as its reason, muted.
    pub fn missing(&self, missing: &Missing) -> Formatted {
        Formatted::plain(missing.text(self.locale).to_owned()).with_tone(Tone::Muted)
    }

    /// A count with the app's noun, singular for exactly one; zero says so in words:
    /// 1 currency, 24 currencies, No currencies / 1 Währung, Keine Währungen.
    pub fn plural(&self, n: impl Integer, one: &str, many: &str) -> Formatted {
        let n = n.wide();
        let text = match n {
            0 => format!("{} {many}", self.locale.pick("No", "Keine")),
            1 => format!("1 {one}"),
            _ => format!("{} {many}", Number::int(n).signed(self.locale)),
        };
        Formatted::plain(text)
    }

    /// Items as a sentence list: Gold, karma and laurels / Gold, Karma und Lorbeeren.
    /// More than three name the first two and count the rest: Gold, karma and 22 more
    /// / Gold, Karma und 22 weitere. Items are shown as given (the app sets their
    /// case); no items read as None / Keine, muted.
    pub fn list<S: AsRef<str>>(&self, items: &[S]) -> Formatted {
        let and = self.locale.pick(" and ", " und ");
        let text = match items {
            [] => {
                return Formatted::plain(self.locale.pick("None", "Keine").to_owned())
                    .with_tone(Tone::Muted);
            }
            [only] => only.as_ref().to_owned(),
            [first, second] => format!("{}{and}{}", first.as_ref(), second.as_ref()),
            [first, second, third] => {
                format!(
                    "{}, {}{and}{}",
                    first.as_ref(),
                    second.as_ref(),
                    third.as_ref()
                )
            }
            [first, second, rest @ ..] => {
                let more = Number::int(rest.len() as i128).signed(self.locale);
                let more = self
                    .locale
                    .pick(format!("{more} more"), format!("{more} weitere"));
                format!("{}, {}{and}{more}", first.as_ref(), second.as_ref())
            }
        };
        Formatted::plain(text)
    }
}
