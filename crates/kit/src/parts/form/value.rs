//! What a field holds, and numbers read from and written into a field by locale.

use chrono::{Datelike as _, NaiveDate, NaiveDateTime, NaiveTime, Timelike as _};

use crate::format::{Format, Locale};
use crate::gpui::SharedString;

/// What a form field holds, by kind. Empty is `None` (or blank text), never a zero.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text, one line or several.
    Text(SharedString),
    /// A number (with a unit the field shows beside it).
    Number(Option<f64>),
    /// Money in whole minor units (cents) of the field's currency.
    Money(Option<i64>),
    /// A calendar day.
    Date(Option<NaiveDate>),
    /// A time of day, to the minute.
    Time(Option<NaiveTime>),
    /// A day and a time on it.
    DateTime(Option<NaiveDateTime>),
    /// The value of the chosen option of a select.
    Choice(Option<SharedString>),
    /// A checkbox.
    Flag(bool),
}

impl Value {
    /// Nothing entered: blank text, no number, no date, no choice. A checkbox is never
    /// empty.
    pub fn is_empty(&self) -> bool {
        match self {
            Value::Text(text) => text.trim().is_empty(),
            Value::Number(n) => n.is_none(),
            Value::Money(m) => m.is_none(),
            Value::Date(d) => d.is_none(),
            Value::Time(t) => t.is_none(),
            Value::DateTime(d) => d.is_none(),
            Value::Choice(c) => c.is_none(),
            Value::Flag(_) => false,
        }
    }

    pub fn text(&self) -> Option<&SharedString> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => *n,
            _ => None,
        }
    }

    pub fn money(&self) -> Option<i64> {
        match self {
            Value::Money(m) => *m,
            _ => None,
        }
    }

    pub fn date(&self) -> Option<NaiveDate> {
        match self {
            Value::Date(d) => *d,
            _ => None,
        }
    }

    pub fn time(&self) -> Option<NaiveTime> {
        match self {
            Value::Time(t) => *t,
            _ => None,
        }
    }

    pub fn date_time(&self) -> Option<NaiveDateTime> {
        match self {
            Value::DateTime(d) => *d,
            _ => None,
        }
    }

    pub fn choice(&self) -> Option<&SharedString> {
        match self {
            Value::Choice(c) => c.as_ref(),
            _ => None,
        }
    }

    pub fn flag(&self) -> Option<bool> {
        match self {
            Value::Flag(on) => Some(*on),
            _ => None,
        }
    }
}

impl From<&'static str> for Value {
    fn from(text: &'static str) -> Value {
        Value::Text(text.into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text.into())
    }
}

impl From<SharedString> for Value {
    fn from(text: SharedString) -> Value {
        Value::Text(text)
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::Number(Some(n))
    }
}

impl From<NaiveDate> for Value {
    fn from(date: NaiveDate) -> Value {
        Value::Date(Some(date))
    }
}

impl From<NaiveTime> for Value {
    fn from(time: NaiveTime) -> Value {
        Value::Time(Some(time))
    }
}

impl From<NaiveDateTime> for Value {
    fn from(at: NaiveDateTime) -> Value {
        Value::DateTime(Some(at))
    }
}

impl From<bool> for Value {
    fn from(on: bool) -> Value {
        Value::Flag(on)
    }
}

/// Text that is not a value of its kind in the locale it was read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

/// The digits of a number as typed, before they become a value.
#[derive(Debug, PartialEq, Eq)]
struct Digits {
    negative: bool,
    int: String,
    frac: String,
}

/// Read typed text as digits in `locale`: its decimal separator, and group separators
/// only where they belong (every three digits), so "12,5" typed in English is not
/// read as 125. Spaces are ignored; a leading `-`, `+` or true minus is a sign.
fn digits(text: &str, locale: Locale) -> Result<Option<Digits>, Unreadable> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if text.is_empty() {
        return Ok(None);
    }
    let (negative, rest) = match text.strip_prefix(['-', '\u{2212}']) {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(&text)),
    };
    let style = locale.style();
    let (group, decimal) = (style.group_separator(), style.decimal_separator());
    let (int, frac) = rest.split_once(decimal).unwrap_or((rest, ""));
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err(Unreadable);
    }
    let groups: Vec<&str> = int.split(group).collect();
    let well_grouped = groups.iter().enumerate().all(|(i, g)| {
        let len_ok = match (i, groups.len()) {
            (_, 1) => true,
            (0, _) => (1..=3).contains(&g.len()),
            _ => g.len() == 3,
        };
        len_ok && g.chars().all(|c| c.is_ascii_digit())
    });
    let int: String = groups.concat();
    if !well_grouped || (int.is_empty() && frac.is_empty()) {
        return Err(Unreadable);
    }
    Ok(Some(Digits {
        negative,
        int,
        frac: frac.to_owned(),
    }))
}

/// A number typed in `locale` with at most `decimals` places: `Ok(None)` for empty
/// text. English reads "1,234.5", German "1.234,5"; the wrong one is
/// [`Unreadable`], never a different number.
pub fn read_number(text: &str, locale: Locale, decimals: u8) -> Result<Option<f64>, Unreadable> {
    let Some(d) = digits(text, locale)? else {
        return Ok(None);
    };
    if d.frac.len() > usize::from(decimals) {
        return Err(Unreadable);
    }
    let int = if d.int.is_empty() { "0" } else { &d.int };
    let written = format!("{}{int}.{}0", if d.negative { "-" } else { "" }, d.frac);
    written
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| Some(if v == 0. { 0. } else { v }))
        .ok_or(Unreadable)
}

/// An amount of money typed in `locale` as whole minor units: "12.5" is 1250 cents
/// with two minor digits. More places than the currency has is [`Unreadable`].
pub fn read_money(text: &str, locale: Locale, minor_digits: u8) -> Result<Option<i64>, Unreadable> {
    let Some(d) = digits(text, locale)? else {
        return Ok(None);
    };
    let places = usize::from(minor_digits);
    if d.frac.len() > places {
        return Err(Unreadable);
    }
    let all = format!("{}{:0<places$}", d.int, d.frac);
    let minor: i64 = if all.is_empty() {
        0
    } else {
        all.parse().map_err(|_| Unreadable)?
    };
    Ok(Some(if d.negative { -minor } else { minor }))
}

/// A number as a field shows it: through [`Format::decimal`] with as many places as
/// it has, up to `decimals` (12.5, not 12.50). While the field is being edited
/// (`editing`), without group separators, so the caret moves over digits only.
pub fn number_text(value: f64, decimals: u8, format: &Format, editing: bool) -> String {
    let full = format.decimal(value, decimals).text;
    let decimal = format.locale.style().decimal_separator();
    let zeros = full
        .split_once(decimal)
        .map_or(0, |(_, frac)| frac.len() - frac.trim_end_matches('0').len());
    let places = decimals - u8::try_from(zeros).unwrap_or(decimals);
    ungrouped(format.decimal(value, places).text, format.locale, editing)
}

/// Money as a field shows it (the currency's sign sits beside the field as its
/// unit): every minor place, 12.50; ungrouped while editing.
pub fn money_text(minor: i64, minor_digits: u8, format: &Format, editing: bool) -> String {
    let value = minor as f64 / 10f64.powi(i32::from(minor_digits));
    ungrouped(
        format.decimal(value, minor_digits).text,
        format.locale,
        editing,
    )
}

/// A date typed in the locale's order, day first: "16 Dec 2026", "16/12/2026",
/// "16.12.2026" in English, "16.12.2026" or "16. Dez. 2026" in German. A missing year
/// is the current one, a two-digit year this century's; "2026-12-16" reads in both.
pub fn read_date(text: &str, format: &Format) -> Result<Option<NaiveDate>, Unreadable> {
    let parts: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | '/' | '-' | ','))
        .filter(|p| !p.is_empty())
        .collect();
    let (day, month, year) = match parts.as_slice() {
        [] => return Ok(None),
        [y, m, d] if y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()) => (*d, *m, Some(*y)),
        [d, m] => (*d, *m, None),
        [d, m, y] => (*d, *m, Some(*y)),
        _ => return Err(Unreadable),
    };
    let day: u32 = day.parse().map_err(|_| Unreadable)?;
    let month = match month.parse::<u32>() {
        Ok(m) => m,
        Err(_) => month_number(month).ok_or(Unreadable)?,
    };
    let year = match year {
        None => format.now().year(),
        Some(y) if y.len() == 2 => 2000 + y.parse::<i32>().map_err(|_| Unreadable)?,
        Some(y) if y.len() == 4 => y.parse().map_err(|_| Unreadable)?,
        Some(_) => return Err(Unreadable),
    };
    NaiveDate::from_ymd_opt(year, month, day)
        .map(Some)
        .ok_or(Unreadable)
}

/// A month by its English or German name, or its first three letters.
fn month_number(name: &str) -> Option<u32> {
    const NAMES: [[&str; 2]; 12] = [
        ["jan", "jän"],
        ["feb", "feb"],
        ["mar", "mär"],
        ["apr", "apr"],
        ["may", "mai"],
        ["jun", "jun"],
        ["jul", "jul"],
        ["aug", "aug"],
        ["sep", "sep"],
        ["oct", "okt"],
        ["nov", "nov"],
        ["dec", "dez"],
    ];
    let name = name.to_lowercase();
    let prefix: String = name.chars().take(3).collect();
    if prefix.chars().count() < 3 {
        return None;
    }
    (0..12)
        .find(|&m| NAMES[m].contains(&prefix.as_str()) || (m == 2 && prefix == "mrz"))
        .and_then(|m| u32::try_from(m + 1).ok())
}

/// A time of day typed as hours and minutes: "14:30", "14.30", "1430", "9" (9:00).
pub fn read_time(text: &str) -> Result<Option<NaiveTime>, Unreadable> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if text.is_empty() {
        return Ok(None);
    }
    let (h, m) = match text.split_once([':', '.', 'h']) {
        Some((h, "")) => (h.to_owned(), "0".to_owned()),
        Some((h, m)) => (h.to_owned(), m.to_owned()),
        None if text.len() <= 2 => (text.clone(), "0".to_owned()),
        None if text.len() <= 4 && text.is_ascii() => {
            let split = text.len() - 2;
            (text[..split].to_owned(), text[split..].to_owned())
        }
        None => return Err(Unreadable),
    };
    let digits = |s: &str| !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit());
    if !digits(&h) || !digits(&m) {
        return Err(Unreadable);
    }
    let h: u32 = h.parse().map_err(|_| Unreadable)?;
    let m: u32 = m.parse().map_err(|_| Unreadable)?;
    NaiveTime::from_hms_opt(h, m, 0).map(Some).ok_or(Unreadable)
}

/// A time of day as [`Format::time`] writes it: 14:30.
pub fn time_text(time: NaiveTime, format: &Format) -> String {
    let at = NaiveDate::default().and_time(time).and_utc();
    format.time(&at).text
}

/// `time` moved one `step` of minutes, wrapping round midnight, onto the step's
/// grid: 9:07 up by 15 is 9:15, down is 9:00.
pub fn step_time(time: NaiveTime, step: u32, up: bool) -> NaiveTime {
    let step = step.clamp(1, 720);
    let minutes = time.hour() * 60 + time.minute();
    let next = if up {
        (minutes / step + 1) * step
    } else if minutes.is_multiple_of(step) {
        minutes + 1440 - step
    } else {
        minutes / step * step
    } % 1440;
    NaiveTime::from_hms_opt(next / 60, next % 60, 0).unwrap_or(time)
}

fn ungrouped(text: String, locale: Locale, editing: bool) -> String {
    if editing {
        let group = locale.style().group_separator();
        text.chars()
            .filter(|&c| c != group)
            .map(|c| if c == '\u{2212}' { '-' } else { c })
            .collect()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: Locale = Locale::EN;
    const DE: Locale = Locale::DE;

    #[test]
    fn numbers_read_by_locale() {
        assert_eq!(read_number("1,234.5", EN, 1), Ok(Some(1234.5)));
        assert_eq!(read_number("1.234,5", DE, 1), Ok(Some(1234.5)));
        assert_eq!(read_number("1234,5", DE, 1), Ok(Some(1234.5)));
        assert_eq!(read_number(" 6 ", EN, 0), Ok(Some(6.)));
        assert_eq!(read_number("", EN, 0), Ok(None));
        assert_eq!(read_number("   ", DE, 0), Ok(None));
        assert_eq!(read_number("\u{2212}3", EN, 0), Ok(Some(-3.)));
        assert_eq!(read_number("-0", EN, 0), Ok(Some(0.)));
        assert_eq!(read_number(",5", DE, 1), Ok(Some(0.5)));
        assert_eq!(read_number("12.", EN, 0), Ok(Some(12.)));
    }

    #[test]
    fn the_other_locales_number_is_not_read_as_another_number() {
        // German decimals typed in English: not 125.
        assert_eq!(read_number("12,5", EN, 1), Err(Unreadable));
        // English decimals typed in German: not 125 either.
        assert_eq!(read_number("12.5", DE, 1), Err(Unreadable));
        assert_eq!(read_number("1,23,456", EN, 0), Err(Unreadable));
        assert_eq!(read_number("six", EN, 0), Err(Unreadable));
        assert_eq!(read_number("6h", EN, 0), Err(Unreadable));
        assert_eq!(read_number("1.2.3", EN, 2), Err(Unreadable));
        assert_eq!(read_number("-", EN, 0), Err(Unreadable));
    }

    #[test]
    fn places_beyond_the_fields_are_wrong() {
        assert_eq!(read_number("6.5", EN, 0), Err(Unreadable));
        assert_eq!(read_number("6,5", DE, 0), Err(Unreadable));
        assert_eq!(read_number("12.25", EN, 1), Err(Unreadable));
        assert_eq!(read_number("12.2", EN, 1), Ok(Some(12.2)));
    }

    #[test]
    fn money_reads_as_minor_units() {
        assert_eq!(read_money("1,234.56", EN, 2), Ok(Some(123_456)));
        assert_eq!(read_money("1.234,56", DE, 2), Ok(Some(123_456)));
        assert_eq!(read_money("48", EN, 2), Ok(Some(4800)));
        assert_eq!(read_money("48,5", DE, 2), Ok(Some(4850)));
        assert_eq!(read_money("-0.05", EN, 2), Ok(Some(-5)));
        assert_eq!(read_money("1.005", EN, 2), Err(Unreadable));
        assert_eq!(read_money("", EN, 2), Ok(None));
        assert_eq!(read_money("1200", EN, 0), Ok(Some(1200)));
    }

    #[test]
    fn numbers_show_grouped_and_edit_ungrouped() {
        let en = Format::new(EN);
        let de = Format::new(DE);
        assert_eq!(number_text(1234.5, 2, &en, false), "1,234.5");
        assert_eq!(number_text(1234.5, 2, &de, false), "1.234,5");
        assert_eq!(number_text(1234.5, 2, &en, true), "1234.5");
        assert_eq!(number_text(1234.5, 2, &de, true), "1234,5");
        assert_eq!(number_text(6., 1, &en, false), "6");
        assert_eq!(number_text(-1500., 0, &en, true), "-1500");
        assert_eq!(money_text(123_456, 2, &en, false), "1,234.56");
        assert_eq!(money_text(4800, 2, &de, false), "48,00");
        assert_eq!(money_text(123_456, 2, &de, true), "1234,56");
    }

    #[test]
    fn what_a_field_shows_reads_back() {
        for format in [Format::new(EN), Format::new(DE)] {
            for value in [0., 6., 12.5, 1234.5, 1_000_000.25, -42.75] {
                for editing in [false, true] {
                    let text = number_text(value, 2, &format, editing);
                    assert_eq!(
                        read_number(&text, format.locale, 2),
                        Ok(Some(value)),
                        "{text}"
                    );
                }
            }
            for minor in [0, 5, 4800, 123_456, -99] {
                let text = money_text(minor, 2, &format, false);
                assert_eq!(
                    read_money(&text, format.locale, 2),
                    Ok(Some(minor)),
                    "{text}"
                );
            }
        }
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn dates_read_in_the_locales_order() {
        let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 16, 15, 0, 0).unwrap();
        let en = Format::new(EN).at(now);
        let de = Format::new(DE).at(now);
        assert_eq!(read_date("16 Dec 2026", &en), Ok(Some(day(2026, 12, 16))));
        assert_eq!(read_date("16/12/2026", &en), Ok(Some(day(2026, 12, 16))));
        assert_eq!(read_date("3 march 27", &en), Ok(Some(day(2027, 3, 3))));
        assert_eq!(read_date("16.12.2026", &de), Ok(Some(day(2026, 12, 16))));
        assert_eq!(read_date("1. Mär. 2027", &de), Ok(Some(day(2027, 3, 1))));
        assert_eq!(read_date("24.12.", &de), Ok(Some(day(2026, 12, 24))));
        assert_eq!(read_date("2026-12-16", &de), Ok(Some(day(2026, 12, 16))));
        assert_eq!(read_date("", &en), Ok(None));
        assert_eq!(read_date("31.02.2026", &de), Err(Unreadable));
        assert_eq!(read_date("soon", &en), Err(Unreadable));
        // What the field shows reads back.
        for format in [en, de] {
            let shown = format.full_date(day(2027, 1, 5)).text;
            assert_eq!(
                read_date(&shown, &format),
                Ok(Some(day(2027, 1, 5))),
                "{shown}"
            );
        }
    }

    #[test]
    fn times_read_and_step() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert_eq!(read_time("14:30"), Ok(Some(t(14, 30))));
        assert_eq!(read_time("14.30"), Ok(Some(t(14, 30))));
        assert_eq!(read_time("930"), Ok(Some(t(9, 30))));
        assert_eq!(read_time("9"), Ok(Some(t(9, 0))));
        assert_eq!(read_time(""), Ok(None));
        assert_eq!(read_time("25:00"), Err(Unreadable));
        assert_eq!(read_time("9:5x"), Err(Unreadable));
        assert_eq!(time_text(t(9, 5), &Format::new(DE)), "09:05");
        assert_eq!(step_time(t(9, 7), 15, true), t(9, 15));
        assert_eq!(step_time(t(9, 7), 15, false), t(9, 0));
        assert_eq!(step_time(t(9, 0), 15, false), t(8, 45));
        assert_eq!(step_time(t(23, 45), 15, true), t(0, 0));
        assert_eq!(step_time(t(0, 0), 30, false), t(23, 30));
    }

    #[test]
    fn values_know_when_they_are_empty() {
        assert!(Value::Text("  ".into()).is_empty());
        assert!(!Value::Text("Oak".into()).is_empty());
        assert!(Value::Number(None).is_empty());
        assert!(!Value::Number(Some(0.)).is_empty());
        assert!(!Value::Flag(false).is_empty());
        assert_eq!(Value::from(6.).number(), Some(6.));
    }
}
