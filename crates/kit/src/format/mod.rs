//! Values as text, by kind and locale.
//!
//! A view never writes a format string. It passes a value and says what kind of value
//! it is; [`Format`] gives back [`Formatted`]: the text, a [`Tone`] (muted for a
//! missing value, good or bad for a change), the full value for a tooltip where the
//! text is shortened, and where the units sit in the text so a view can draw them
//! small and muted.
//!
//! ```
//! use veelume_kit::format::{Better, Format, Locale, Tone};
//!
//! let en = Format::new(Locale::En);
//! assert_eq!(en.count(3_880_120).text, "3,880,120");
//! let change = en.change(-0.15, 0, Better::Up);
//! assert_eq!(change.text, "\u{2212}15%");
//! assert_eq!(change.tone, Tone::Bad);
//! assert_eq!(Format::new(Locale::De).count(3_880_120).text, "3.880.120");
//! ```
//!
//! # Kinds
//!
//! English and German side by side (`_` is a no-break space, which keeps a number
//! with its unit on one line):
//!
//! | Kind | Method | English | German |
//! |---|---|---|---|
//! | count | [`Format::count`] | 3,880,120 | 3.880.120 |
//! | decimal, fixed places | [`Format::decimal`] | 1.20 | 1,20 |
//! | percent | [`Format::percent`] | 84% | 84_% |
//! | signed change | [`Format::change`] | +27% −15% | +27_% −15_% |
//! | percentage points | [`Format::points`] | +3_pp | +3_Pp. |
//! | money from minor units | [`Format::money`] | €1,234.56 | 1.234,56_€ |
//! | compound units | [`Format::compound`] | 123_g 45_s 67_c | the app's words |
//! | amount with unit | [`Format::amount`] | 12.5_SCU | 12,5_SCU |
//! | duration | [`Format::duration`] | 2_h 15_min | 2_Std. 15_Min. |
//! | timer | [`Format::clock`] | 02:15:07 | 02:15:07 |
//! | time | [`Format::time`] | 14:20 | 14:20 |
//! | date | [`Format::date`] | 16 Dec, 16 Dec 2025 | 16.12., 16.12.2025 |
//! | date with its year, for a form | [`Format::full_date`] | 16 Dec 2026 | 16.12.2026 |
//! | date with weekday | [`Format::weekday_date`] | Wed 16 Dec | Mi., 16.12. |
//! | exact date and time | [`Format::date_time`] | 16 Dec 2026 at 14:20 | 16.12.2026 um 14:20 |
//! | age | [`Format::age`] | Just now, 2 minutes ago, Yesterday | Gerade eben, vor 2 Minuten, Gestern |
//! | range | [`Format::range`] | 12 to 18 | 12 bis 18 |
//! | compact, on request | [`Format::compact`] | 12.4k | 12,4_Tsd. |
//! | plural noun | [`Format::plural`] | 1 currency, 24 currencies, No currencies | 1 Währung, Keine Währungen |
//! | sentence list | [`Format::list`] | Gold, karma and 22 more | Gold, Karma und 22 weitere |
//! | missing value | [`Format::missing`] | Not started, No price | Nicht begonnen, Kein Preis |
//!
//! Negative numbers carry a true minus (U+2212), never a hyphen. Rounding is half away
//! from zero on the decimal digits of the value as written (1.005 to two places is
//! 1.01). A value that is not a number (NaN, infinity) reads as [`Missing::Unknown`].
//!
//! The output never contains the separators, dashes or ellipses that `cargo xtask
//! tropes` refuses in UI text (the tests sweep every kind for them): ranges are
//! words, lists are sentences, and a missing value is a reason, never a dash, a dot or
//! a blank.
//!
//! # Words the app owns
//!
//! The kit translates only its own words (month names, "minutes ago", "and"). Words
//! about the app's domain (unit names, nouns for [`Format::plural`], list items, a
//! [`Missing::Custom`] reason) come from the app already in the locale's language;
//! [`Locale::pick`] chooses between two spellings.
//!
//! # Locale and now
//!
//! The app sets the locale ([`set_locale`]); until it does, [`Locale::current`] is the
//! system's ([`Locale::system`]: the Windows user locale, English when it is neither
//! English nor German). [`Format::of`] gives the formatter for the current locale.
//!
//! Dates are shown in the time zone of the value passed (convert to
//! [`chrono::Local`] for the user's clock). "Now", which decides whether a date shows
//! its year and how old an age is, is the system clock unless fixed with
//! [`Format::at`], which tests do.

mod number;
mod time;
mod words;

#[cfg(test)]
mod tests;

use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use gpui_kit::{App, Global, SharedString};

pub use number::{Better, CompoundPart, CompoundParts, Currency, Unit};
pub use time::Age;
pub use words::Missing;

/// The true minus sign (U+2212).
const MINUS: char = '\u{2212}';
/// A no-break space: between a number and its unit.
const NBSP: char = '\u{a0}';

/// The languages the kit formats in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Locale {
    #[default]
    En,
    De,
}

impl Locale {
    /// Every locale, in the order a picker lists them.
    pub const ALL: [Locale; 2] = [Locale::En, Locale::De];

    /// The language's own name, for a picker.
    pub fn name(self) -> &'static str {
        match self {
            Locale::En => "English",
            Locale::De => "Deutsch",
        }
    }

    /// The locale of a language tag such as `de-DE`, `en_GB.UTF-8` or `de`; `None` for
    /// a language the kit does not format in.
    pub fn from_tag(tag: &str) -> Option<Locale> {
        let language = tag
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match language.as_str() {
            "en" => Some(Locale::En),
            "de" => Some(Locale::De),
            _ => None,
        }
    }

    /// The system's locale: on Windows the user's default locale, elsewhere `LANG`;
    /// English when that is neither English nor German. Read once.
    pub fn system() -> Locale {
        static SYSTEM: OnceLock<Locale> = OnceLock::new();
        *SYSTEM.get_or_init(|| {
            system_tag()
                .and_then(|tag| Locale::from_tag(&tag))
                .unwrap_or_default()
        })
    }

    /// The app's locale ([`set_locale`]), or the system's until the app sets one.
    pub fn current(cx: &App) -> Locale {
        cx.try_global::<AppLocale>()
            .map_or_else(Locale::system, |locale| locale.0)
    }

    /// One of two spellings of an app's word, by locale.
    pub fn pick<T>(self, en: T, de: T) -> T {
        match self {
            Locale::En => en,
            Locale::De => de,
        }
    }

    fn group_separator(self) -> char {
        self.pick(',', '.')
    }

    fn decimal_separator(self) -> char {
        self.pick('.', ',')
    }
}

#[cfg(windows)]
fn system_tag() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    // LOCALE_NAME_MAX_LENGTH, terminating null included.
    let mut name = [0u16; 85];
    // SAFETY: the buffer is valid for its whole length, which the binding passes.
    let len = unsafe { GetUserDefaultLocaleName(&mut name) };
    // The length counts the terminating null; 0 is a failure.
    let len = usize::try_from(len).ok()?.checked_sub(1)?;
    (len > 0).then(|| String::from_utf16_lossy(&name[..len]))
}

#[cfg(not(windows))]
fn system_tag() -> Option<String> {
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .ok()
}

struct AppLocale(Locale);

impl Global for AppLocale {}

/// Set the app's locale (from its settings) and redraw every window in it.
pub fn set_locale(locale: Locale, cx: &mut App) {
    cx.set_global(AppLocale(locale));
    cx.refresh_windows();
}

/// What formatted text means, which its colour shows: the kit-wide [`crate::Tone`].
pub use crate::tone::Tone;

/// A value as text, with what a view needs to show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    pub tone: Tone,
    /// The full value where the text shortens it (a compact number, an age): for a
    /// tooltip.
    pub full: Option<String>,
    /// Byte ranges of the unit words and signs in `text` (`%`, `€`, `g`, `min`), to
    /// draw small and muted, e.g. as `StyledText` highlights.
    pub units: Vec<Range<usize>>,
}

impl Formatted {
    fn plain(text: String) -> Formatted {
        Formatted {
            text,
            ..Formatted::default()
        }
    }

    fn with_tone(mut self, tone: Tone) -> Formatted {
        self.tone = tone;
        self
    }

    fn with_full(mut self, full: String) -> Formatted {
        self.full = Some(full);
        self
    }
}

impl fmt::Display for Formatted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl From<String> for Formatted {
    /// Text the app already has, as a plain value.
    fn from(text: String) -> Formatted {
        Formatted::plain(text)
    }
}

impl From<&str> for Formatted {
    fn from(text: &str) -> Formatted {
        Formatted::plain(text.to_owned())
    }
}

impl From<SharedString> for Formatted {
    fn from(text: SharedString) -> Formatted {
        Formatted::plain(text.to_string())
    }
}

impl From<Formatted> for SharedString {
    fn from(formatted: Formatted) -> SharedString {
        formatted.text.into()
    }
}

/// Builds a [`Formatted`] while noting where its units are.
#[derive(Default)]
struct Text {
    text: String,
    units: Vec<Range<usize>>,
}

impl Text {
    fn push(&mut self, text: &str) -> &mut Text {
        self.text.push_str(text);
        self
    }

    fn char(&mut self, c: char) -> &mut Text {
        self.text.push(c);
        self
    }

    fn unit(&mut self, unit: &str) -> &mut Text {
        let start = self.text.len();
        self.text.push_str(unit);
        self.units.push(start..self.text.len());
        self
    }

    /// Another formatted value, its units included.
    fn formatted(&mut self, formatted: &Formatted) -> &mut Text {
        let start = self.text.len();
        self.text.push_str(&formatted.text);
        self.units.extend(
            formatted
                .units
                .iter()
                .map(|r| r.start + start..r.end + start),
        );
        self
    }

    fn done(&mut self) -> Formatted {
        Formatted {
            text: std::mem::take(&mut self.text),
            units: std::mem::take(&mut self.units),
            ..Formatted::default()
        }
    }
}

/// Any primitive integer up to 64 bits, `usize` included: what [`Format::count`] and its
/// kin take.
pub trait Integer: Copy {
    fn wide(self) -> i128;
}

macro_rules! integer {
    ($($t:ty),*) => {
        $(impl Integer for $t {
            fn wide(self) -> i128 {
                self as i128
            }
        })*
    };
}

integer!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, usize);

/// Formats values by kind for one locale. Cheap to make and to copy: take one per
/// render with [`Format::of`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    pub locale: Locale,
    now: Option<DateTime<Utc>>,
}

impl Format {
    /// A formatter for `locale`, reading the system clock.
    pub fn new(locale: Locale) -> Format {
        Format { locale, now: None }
    }

    /// The formatter for the app's current locale ([`Locale::current`]).
    pub fn of(cx: &App) -> Format {
        Format::new(Locale::current(cx))
    }

    /// The same formatter with "now" fixed: for tests, and for a view that formats
    /// many dates against one instant.
    pub fn at(self, now: DateTime<Utc>) -> Format {
        Format {
            now: Some(now),
            ..self
        }
    }

    /// The instant ages and the current year are measured from.
    pub fn now(&self) -> DateTime<Utc> {
        self.now.unwrap_or_else(Utc::now)
    }
}

/// A number as decimal digits, rounded, before it is written out by locale.
#[derive(Debug, PartialEq, Eq)]
struct Number {
    negative: bool,
    /// The integer digits, at least one, no leading zeros.
    int: String,
    /// The fraction digits, exactly as many as asked for.
    frac: String,
}

impl Number {
    fn int(n: i128) -> Number {
        Number {
            negative: n < 0,
            int: n.unsigned_abs().to_string(),
            frac: String::new(),
        }
    }

    /// `value` rounded to `decimals` places; `None` when it is not a finite number.
    fn fixed(value: f64, decimals: u8) -> Option<Number> {
        Number::shifted(value, 0, decimals)
    }

    /// `value × 10^shift` rounded to `decimals` places, the shift done on the digits so
    /// a fraction becomes a percentage exactly (0.145 is 14.5, not 14.4999).
    fn shifted(value: f64, shift: usize, decimals: u8) -> Option<Number> {
        if !value.is_finite() {
            return None;
        }
        // Display gives the shortest digits that read back as the value, never an
        // exponent.
        let written = value.abs().to_string();
        let (int, frac) = written.split_once('.').unwrap_or((&written, ""));
        let mut digits = String::from(int);
        digits.extend(frac.chars().chain(std::iter::repeat('0')).take(shift));
        let frac = frac.get(shift..).unwrap_or_default();
        Some(Number::round(value < 0.0, &digits, frac, decimals))
    }

    /// The number `int.frac` rounded half away from zero to `decimals` places.
    fn round(negative: bool, int: &str, frac: &str, decimals: u8) -> Number {
        let places = usize::from(decimals);
        let mut digits: Vec<u8> = int
            .bytes()
            .chain(frac.bytes().chain(std::iter::repeat(b'0')).take(places))
            .collect();
        if frac.as_bytes().get(places).is_some_and(|&d| d >= b'5') {
            let mut i = digits.len();
            loop {
                if i == 0 {
                    digits.insert(0, b'1');
                    break;
                }
                i -= 1;
                if digits[i] == b'9' {
                    digits[i] = b'0';
                } else {
                    digits[i] += 1;
                    break;
                }
            }
        }
        let split = digits.len() - places;
        let int: String = digits[..split].iter().map(|&d| char::from(d)).collect();
        let int = int.trim_start_matches('0');
        let zero = digits.iter().all(|&d| d == b'0');
        Number {
            negative: negative && !zero,
            int: if int.is_empty() {
                "0".into()
            } else {
                int.into()
            },
            frac: digits[split..].iter().map(|&d| char::from(d)).collect(),
        }
    }

    fn is_zero(&self) -> bool {
        self.int == "0" && self.frac.bytes().all(|d| d == b'0')
    }

    /// The digits by locale, without a sign.
    fn body(&self, locale: Locale) -> String {
        let mut out = group(&self.int, locale);
        if !self.frac.is_empty() {
            out.push(locale.decimal_separator());
            out.push_str(&self.frac);
        }
        out
    }

    /// The digits by locale, with a minus when negative.
    fn signed(&self, locale: Locale) -> String {
        let body = self.body(locale);
        if self.negative {
            format!("{MINUS}{body}")
        } else {
            body
        }
    }
}

/// Integer digits with the locale's group separator every three places.
fn group(digits: &str, locale: Locale) -> String {
    let separator = locale.group_separator();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}
