//! Numbers: counts, decimals, percentages, changes, money, units, compact and ranges.

use std::borrow::Cow;

use super::{
    Format, Formatted, Integer, MINUS, Missing, NBSP, Number, SLOTS, Style, Text, Tone, group,
};
use crate::l10n::kt;

/// Which way a change is good, for the tone of [`Format::change`] and [`Format::points`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Better {
    /// Up is good (income, completion).
    Up,
    /// Down is good (cost, time left).
    Down,
    /// Neither: the change is shown in the text colour.
    #[default]
    Neither,
}

/// A currency: the sign or code money is written with, and its minor units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Currency {
    /// `€`, `$`, or an ISO code (`CHF`) where there is no sign.
    pub symbol: Cow<'static, str>,
    /// Places of the minor unit: 2 for cents, 0 for yen.
    pub minor_digits: u8,
}

impl Currency {
    pub const EUR: Currency = Currency::new("\u{20ac}", 2);
    pub const USD: Currency = Currency::new("$", 2);
    pub const GBP: Currency = Currency::new("\u{a3}", 2);
    pub const JPY: Currency = Currency::new("\u{a5}", 0);

    pub const fn new(symbol: &'static str, minor_digits: u8) -> Currency {
        Currency {
            symbol: Cow::Borrowed(symbol),
            minor_digits,
        }
    }

    /// The currency of an ISO 4217 code, as a record carries it: the sign for the ones
    /// the kit knows, otherwise the code itself with two minor places.
    pub fn from_code(code: &str) -> Currency {
        match code.to_ascii_uppercase().as_str() {
            "EUR" => Currency::EUR,
            "USD" => Currency::USD,
            "GBP" => Currency::GBP,
            "JPY" => Currency::JPY,
            other => Currency {
                symbol: Cow::Owned(other.to_owned()),
                minor_digits: 2,
            },
        }
    }

    /// A code (`CHF`) rather than a sign: English puts a space after it.
    fn is_code(&self) -> bool {
        self.symbol.len() > 1 && self.symbol.chars().all(|c| c.is_ascii_alphabetic())
    }
}

/// One unit of a compound an app defines: how many of the smallest unit it holds, and
/// its short word in the current locale. A compound lists its units largest first;
/// gw2 coin is `[Unit::new(10_000, "g"), Unit::new(100, "s"), Unit::new(1, "c")]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit<'a> {
    pub factor: u64,
    pub word: &'a str,
}

impl<'a> Unit<'a> {
    pub const fn new(factor: u64, word: &'a str) -> Unit<'a> {
        Unit { factor, word }
    }
}

/// A compound value split into its units, for a view that draws an icon per unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompoundParts {
    pub negative: bool,
    /// Largest first; zero parts dropped. A zero value is one part: 0 of the smallest
    /// unit.
    pub parts: Vec<CompoundPart>,
}

/// One unit's share of a compound value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompoundPart {
    /// The index of the unit in the units passed.
    pub unit: usize,
    pub amount: u64,
    /// `amount` grouped by locale.
    pub text: String,
}

/// Compact scales: powers of a thousand, thousands to trillions.
const SCALES: usize = 4;

impl Format {
    /// A whole number, grouped: 3,880,120 / 3.880.120.
    pub fn count(&self, n: impl Integer) -> Formatted {
        Formatted::plain(Number::int(n.wide()).signed(self.style()))
    }

    /// A number with exactly `decimals` places, never trimmed: 1.20 / 1,20.
    pub fn decimal(&self, value: f64, decimals: u8) -> Formatted {
        match Number::fixed(value, decimals) {
            Some(n) => Formatted::plain(n.signed(self.style())),
            None => self.missing(&Missing::Unknown),
        }
    }

    /// A fraction as a percentage: `0.84` is 84% / 84 %.
    pub fn percent(&self, fraction: f64, decimals: u8) -> Formatted {
        let Some(n) = Number::shifted(fraction, 2, decimals) else {
            return self.missing(&Missing::Unknown);
        };
        let mut text = Text::default();
        text.push(&n.signed(self.style()));
        self.percent_sign(&mut text);
        text.done()
    }

    /// A change as a fraction, signed and toned: `0.27` is +27%, `-0.15` is −15%
    /// (a true minus). Zero has no sign and the text colour.
    pub fn change(&self, fraction: f64, decimals: u8, better: Better) -> Formatted {
        let Some(n) = Number::shifted(fraction, 2, decimals) else {
            return self.missing(&Missing::Unknown);
        };
        let mut text = Text::default();
        signed(&mut text, &n, self.style());
        self.percent_sign(&mut text);
        text.done().with_tone(tone(&n, better))
    }

    /// A change in percentage points, signed and toned: +3 pp / +3 Pp.
    pub fn points(&self, points: f64, decimals: u8, better: Better) -> Formatted {
        let Some(n) = Number::fixed(points, decimals) else {
            return self.missing(&Missing::Unknown);
        };
        let mut text = Text::default();
        signed(&mut text, &n, self.style());
        text.char(NBSP).unit(&kt!(self, "kit-unit-points"));
        text.done().with_tone(tone(&n, better))
    }

    /// Money from whole minor units (cents) in the record's currency:
    /// €1,234.56 / 1.234,56 €.
    pub fn money(&self, minor: i64, currency: &Currency) -> Formatted {
        let abs = minor.unsigned_abs();
        let places = usize::from(currency.minor_digits);
        let scale = 10u64.checked_pow(u32::from(currency.minor_digits));
        let (int, frac) = match scale {
            Some(scale) => (abs / scale, format!("{:0places$}", abs % scale)),
            // More places than a u64 holds: all of it is fraction.
            None => (0, format!("{abs:0places$}")),
        };
        let n = Number {
            negative: minor < 0,
            int: int.to_string(),
            frac: if places == 0 { String::new() } else { frac },
        };
        let mut text = Text::default();
        if n.negative {
            text.char(MINUS);
        }
        match self.style() {
            Style::En => {
                text.unit(&currency.symbol);
                if currency.is_code() {
                    text.char(NBSP);
                }
                text.push(&n.body(self.style()));
            }
            Style::De => {
                text.push(&n.body(self.style()))
                    .char(NBSP)
                    .unit(&currency.symbol);
            }
        }
        text.done()
    }

    /// A value in an app's compound units, largest first, zero parts dropped:
    /// 1234567 copper in gw2 coin is 123 g 45 s 67 c.
    pub fn compound(&self, value: i64, units: &[Unit<'_>]) -> Formatted {
        let split = self.compound_parts(value, units);
        if split.parts.is_empty() {
            return self.count(value);
        }
        let mut text = Text::default();
        if split.negative {
            text.char(MINUS);
        }
        for (i, part) in split.parts.iter().enumerate() {
            if i > 0 {
                text.char(' ');
            }
            text.push(&part.text).char(NBSP).unit(units[part.unit].word);
        }
        text.done()
    }

    /// [`Format::compound`] as parts, for a view that draws each unit as an icon. A
    /// remainder smaller than the smallest unit is dropped.
    pub fn compound_parts(&self, value: i64, units: &[Unit<'_>]) -> CompoundParts {
        debug_assert!(
            units.windows(2).all(|w| w[0].factor > w[1].factor),
            "compound units go largest first"
        );
        let mut rest = value.unsigned_abs();
        let mut parts = Vec::new();
        for (unit, u) in units.iter().enumerate().filter(|(_, u)| u.factor > 0) {
            let amount = rest / u.factor;
            rest %= u.factor;
            if amount > 0 {
                parts.push(self.part(unit, amount));
            }
        }
        if parts.is_empty()
            && let Some(smallest) = units.iter().rposition(|u| u.factor > 0)
        {
            parts.push(self.part(smallest, 0));
        }
        let negative = value < 0 && parts.iter().any(|p| p.amount > 0);
        CompoundParts { negative, parts }
    }

    fn part(&self, unit: usize, amount: u64) -> CompoundPart {
        CompoundPart {
            unit,
            amount,
            text: group(&amount.to_string(), self.style()),
        }
    }

    /// An amount with the app's unit word, `decimals` places: 12.5 SCU / 12,5 SCU,
    /// 3 pcs / 3 Stk.
    pub fn amount(&self, value: f64, decimals: u8, unit: &str) -> Formatted {
        let Some(n) = Number::fixed(value, decimals) else {
            return self.missing(&Missing::Unknown);
        };
        let mut text = Text::default();
        text.push(&n.signed(self.style())).char(NBSP).unit(unit);
        text.done()
    }

    /// A large number shortened, only where space forces it: 12.4k / 12,4 Tsd., with
    /// the full count in [`Formatted::full`]. Below a thousand it is the count.
    pub fn compact(&self, n: impl Integer) -> Formatted {
        let wide = n.wide();
        let digits = wide.unsigned_abs().to_string();
        if digits.len() <= 3 {
            return self.count(wide);
        }
        let mut scale = ((digits.len() - 1) / 3).min(SCALES) - 1;
        let n = loop {
            let shift = 3 * (scale + 1);
            let (int, frac) = digits.split_at(digits.len() - shift);
            let decimals = if int.len() <= 2 { 1 } else { 0 };
            let mut n = Number::round(wide < 0, int, frac, decimals);
            if n.int.len() > 3 && scale + 1 < SCALES {
                scale += 1;
                continue;
            }
            if n.frac.bytes().all(|d| d == b'0') {
                n.frac.clear();
            }
            break n;
        };
        let suffix = match scale {
            0 => kt!(self, "kit-compact-thousands"),
            1 => kt!(self, "kit-compact-millions"),
            2 => kt!(self, "kit-compact-billions"),
            _ => kt!(self, "kit-compact-trillions"),
        };
        let mut text = Text::default();
        text.push(&n.signed(self.style()));
        if self.style() == Style::De {
            text.char(NBSP);
        }
        text.unit(&suffix);
        text.done().with_full(self.count(wide).text)
    }

    /// A range of counts in words: 12 to 18 / 12 bis 18; one number when both ends
    /// are the same.
    pub fn range(&self, from: impl Integer, to: impl Integer) -> Formatted {
        let (from, to) = (from.wide(), to.wide());
        if from == to {
            return self.count(from);
        }
        self.range_of(&self.count(from), &self.count(to))
    }

    /// A range between two formatted values, in words: 2 h to 3 h / 2 Std. bis 3 Std.
    pub fn range_of(&self, from: &Formatted, to: &Formatted) -> Formatted {
        let message = kt!(self, "kit-range", from = SLOTS[0], to = SLOTS[1]);
        Text::default().spliced(&message, &[from, to]).done()
    }

    fn percent_sign(&self, text: &mut Text) {
        if self.style() == Style::De {
            text.char(NBSP);
        }
        text.unit("%");
    }
}

/// `+` or a true minus before a non-zero number; zero has no sign.
fn signed(text: &mut Text, n: &Number, style: Style) {
    if !n.is_zero() {
        text.char(if n.negative { MINUS } else { '+' });
    }
    text.push(&n.body(style));
}

fn tone(n: &Number, better: Better) -> Tone {
    match (n.is_zero(), n.negative, better) {
        (true, _, _) | (_, _, Better::Neither) => Tone::Normal,
        (false, false, Better::Up) | (false, true, Better::Down) => Tone::Good,
        (false, true, Better::Up) | (false, false, Better::Down) => Tone::Bad,
    }
}
