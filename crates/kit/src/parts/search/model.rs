//! The facet model: what a scope searches, what it filters by, how it sorts, and what
//! it counts. No UI here: [`super::SearchBar`] draws it, tests drive it headless.

use std::rc::Rc;

use super::words::{all_words_match, fold, words};
use crate::format::{Format, Formatted, Locale};
use crate::gpui::SharedString;
use crate::parts::data::{Prepared, SortKey, SortValue, compare};

type Read<R, T> = Rc<dyn Fn(&R) -> T>;
type FormatValue = Rc<dyn Fn(f64, &Format) -> Formatted>;

/// What the user picks in a facet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FacetKind {
    /// One of several values (a customer type): picking another replaces it.
    One,
    /// Any of several values (statuses): a record matches when it has any value picked.
    Any,
    /// A range of numbers or dates (a total, a due date), picked by its bands.
    Range,
    /// Yes or no (a rush order).
    YesNo,
}

/// One band of a range facet ("Under €500" is up to 500): `from` is in the band,
/// `to` is not, so neighbouring bands share their edge. `None` is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub label: SharedString,
    pub from: Option<f64>,
    pub to: Option<f64>,
}

enum Reader<R> {
    Values(Read<R, Vec<SharedString>>),
    Number(Read<R, Option<f64>>),
    Flag(Read<R, bool>),
}

impl<R> Clone for Reader<R> {
    fn clone(&self) -> Self {
        match self {
            Reader::Values(f) => Reader::Values(f.clone()),
            Reader::Number(f) => Reader::Number(f.clone()),
            Reader::Flag(f) => Reader::Flag(f.clone()),
        }
    }
}

/// One thing records are filtered by: a key (what the state stores), a label (what
/// the panel and the token say), a kind, and how to read a record's value.
pub struct Facet<R> {
    key: SharedString,
    label: SharedString,
    kind: FacetKind,
    read: Reader<R>,
    values: Vec<SharedString>,
    bands: Vec<Band>,
    yes_no: Option<(SharedString, SharedString)>,
    format: Option<FormatValue>,
}

impl<R> Clone for Facet<R> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            label: self.label.clone(),
            kind: self.kind,
            read: self.read.clone(),
            values: self.values.clone(),
            bands: self.bands.clone(),
            yes_no: self.yes_no.clone(),
            format: self.format.clone(),
        }
    }
}

impl<R> Facet<R> {
    fn with(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        kind: FacetKind,
        read: Reader<R>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind,
            read,
            values: Vec::new(),
            bands: Vec::new(),
            yes_no: None,
            format: None,
        }
    }

    /// One of several values: each record has one, the user picks one.
    pub fn one(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        read: impl Fn(&R) -> SharedString + 'static,
    ) -> Self {
        Self::with(
            key,
            label,
            FacetKind::One,
            Reader::Values(Rc::new(move |r| vec![read(r)])),
        )
    }

    /// Any of several values: each record has one, the user picks several and a record
    /// matches when its value is any of them.
    pub fn any(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        read: impl Fn(&R) -> SharedString + 'static,
    ) -> Self {
        Self::with(
            key,
            label,
            FacetKind::Any,
            Reader::Values(Rc::new(move |r| vec![read(r)])),
        )
    }

    /// Any of several values for records with several each (tags): a record matches
    /// when any of its values is picked.
    pub fn any_of_each(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        read: impl Fn(&R) -> Vec<SharedString> + 'static,
    ) -> Self {
        Self::with(key, label, FacetKind::Any, Reader::Values(Rc::new(read)))
    }

    /// A range of numbers, or of dates read as numbers (days, timestamps): picked by
    /// its [`Facet::band`]s. A record without a value is in no band.
    pub fn range(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        read: impl Fn(&R) -> Option<f64> + 'static,
    ) -> Self {
        Self::with(key, label, FacetKind::Range, Reader::Number(Rc::new(read)))
    }

    /// Yes or no. The panel says Yes and No unless given [`Facet::words`].
    pub fn yes_no(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        read: impl Fn(&R) -> bool + 'static,
    ) -> Self {
        Self::with(key, label, FacetKind::YesNo, Reader::Flag(Rc::new(read)))
    }

    /// The values in the order the panel lists them (statuses in their workflow's
    /// order). Values not named here follow, alphabetically.
    pub fn values<S: Into<SharedString>>(mut self, values: impl IntoIterator<Item = S>) -> Self {
        self.values = values.into_iter().map(Into::into).collect();
        self
    }

    /// A band of a range facet, in the order the panel lists them.
    pub fn band(
        mut self,
        label: impl Into<SharedString>,
        from: Option<f64>,
        to: Option<f64>,
    ) -> Self {
        self.bands.push(Band {
            label: label.into(),
            from,
            to,
        });
        self
    }

    /// How a range facet writes a value, for a range that is none of its bands (one
    /// an app set or kept). A count unless given.
    pub fn format(mut self, format: impl Fn(f64, &Format) -> Formatted + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// What a yes/no facet's two choices say ("Rush", "Not rush").
    pub fn words(mut self, yes: impl Into<SharedString>, no: impl Into<SharedString>) -> Self {
        self.yes_no = Some((yes.into(), no.into()));
        self
    }

    pub fn key(&self) -> &SharedString {
        &self.key
    }

    pub fn label(&self) -> &SharedString {
        &self.label
    }

    pub fn kind(&self) -> FacetKind {
        self.kind
    }

    pub fn bands(&self) -> &[Band] {
        &self.bands
    }

    fn yes_no_words(&self, locale: Locale) -> (SharedString, SharedString) {
        self.yes_no.clone().unwrap_or_else(|| {
            (
                locale.pick("Yes", "Ja").into(),
                locale.pick("No", "Nein").into(),
            )
        })
    }

    /// Whether `pick` is one this facet can hold.
    fn fits(&self, pick: &Pick) -> bool {
        matches!(
            (&self.read, pick),
            (Reader::Values(_), Pick::Values(_))
                | (Reader::Number(_), Pick::Range { .. })
                | (Reader::Flag(_), Pick::Flag(_))
        )
    }

    /// Whether `record` is in `pick`. A pick of another kind passes everything.
    fn passes(&self, record: &R, pick: &Pick) -> bool {
        match (&self.read, pick) {
            (Reader::Values(read), Pick::Values(picked)) => read(record)
                .iter()
                .any(|v| picked.iter().any(|p| p.as_str() == v.as_ref())),
            (Reader::Number(read), Pick::Range { from, to }) => {
                read(record).is_some_and(|v| in_range(v, *from, *to))
            }
            (Reader::Flag(read), Pick::Flag(want)) => read(record) == *want,
            _ => true,
        }
    }

    /// Whether `record` falls under `choice`.
    fn has(&self, record: &R, choice: &Choice) -> bool {
        match (&self.read, choice) {
            (Reader::Values(read), Choice::Value(value)) => read(record).contains(value),
            (Reader::Number(read), Choice::Band(band)) => self
                .bands
                .get(*band)
                .is_some_and(|b| read(record).is_some_and(|v| in_range(v, b.from, b.to))),
            (Reader::Flag(read), Choice::Flag(want)) => read(record) == *want,
            _ => false,
        }
    }

    /// The choices the panel lists, in order: the declared values, then every other
    /// value of `rows` or of `picked` alphabetically; the bands; yes then no.
    fn choices(&self, rows: &[R], picked: Option<&Pick>) -> Vec<Choice> {
        match &self.read {
            Reader::Values(read) => {
                let mut extra: Vec<SharedString> = Vec::new();
                let known = |v: &SharedString, extra: &Vec<SharedString>| {
                    self.values.contains(v) || extra.contains(v)
                };
                for row in rows {
                    for value in read(row) {
                        if !known(&value, &extra) {
                            extra.push(value);
                        }
                    }
                }
                if let Some(Pick::Values(picked)) = picked {
                    for value in picked {
                        let value = SharedString::from(value.clone());
                        if !known(&value, &extra) {
                            extra.push(value);
                        }
                    }
                }
                extra.sort_by_cached_key(|v| fold(v));
                self.values
                    .iter()
                    .cloned()
                    .chain(extra)
                    .map(Choice::Value)
                    .collect()
            }
            Reader::Number(_) => (0..self.bands.len()).map(Choice::Band).collect(),
            Reader::Flag(_) => vec![Choice::Flag(true), Choice::Flag(false)],
        }
    }

    /// What `choice` says in the panel.
    pub fn choice_label(&self, choice: &Choice, locale: Locale) -> SharedString {
        match choice {
            Choice::Value(value) => value.clone(),
            Choice::Band(band) => self
                .bands
                .get(*band)
                .map(|b| b.label.clone())
                .unwrap_or_default(),
            Choice::Flag(yes) => {
                let (y, n) = self.yes_no_words(locale);
                if *yes { y } else { n }
            }
        }
    }

    /// Whether `pick` has `choice` on.
    pub fn is_on(&self, pick: Option<&Pick>, choice: &Choice) -> bool {
        match (pick, choice) {
            (Some(Pick::Values(picked)), Choice::Value(value)) => {
                picked.iter().any(|p| p.as_str() == value.as_ref())
            }
            (Some(Pick::Range { from, to }), Choice::Band(band)) => self
                .bands
                .get(*band)
                .is_some_and(|b| b.from == *from && b.to == *to),
            (Some(Pick::Flag(on)), Choice::Flag(want)) => on == want,
            _ => false,
        }
    }

    /// `pick` with `choice` switched: added or removed for [`FacetKind::Any`], put in
    /// place or taken off for the others. `None` is the facet off.
    fn toggled(&self, pick: Option<&Pick>, choice: &Choice) -> Option<Pick> {
        let on = self.is_on(pick, choice);
        match choice {
            Choice::Value(value) => {
                if self.kind == FacetKind::Any {
                    let mut values = match pick {
                        Some(Pick::Values(values)) => values.clone(),
                        _ => Vec::new(),
                    };
                    if on {
                        values.retain(|v| v.as_str() != value.as_ref());
                    } else {
                        values.push(value.to_string());
                    }
                    (!values.is_empty()).then_some(Pick::Values(values))
                } else {
                    (!on).then(|| Pick::Values(vec![value.to_string()]))
                }
            }
            Choice::Band(band) => {
                let band = self.bands.get(*band)?;
                (!on).then_some(Pick::Range {
                    from: band.from,
                    to: band.to,
                })
            }
            Choice::Flag(want) => (!on).then_some(Pick::Flag(*want)),
        }
    }

    /// The token's value: the picked values, the band's label, or the range in words.
    fn token_value(&self, pick: &Pick, format: &Format) -> String {
        let locale = format.locale;
        match pick {
            Pick::Values(values) => match values.as_slice() {
                [] => String::new(),
                [a] => a.clone(),
                [a, b] => format!("{a}, {b}"),
                [a, b, c] => format!("{a}, {b}, {c}"),
                [a, b, rest @ ..] => {
                    let more = format.count(rest.len()).text;
                    locale.pick(
                        format!("{a}, {b} and {more} more"),
                        format!("{a}, {b} und {more} weitere"),
                    )
                }
            },
            Pick::Range { from, to } => {
                if let Some(band) = self
                    .bands
                    .iter()
                    .find(|b| b.from == *from && b.to == *to)
                {
                    return band.label.to_string();
                }
                let write = |v: f64| match &self.format {
                    Some(f) => f(v, format),
                    None => format.count(v.round() as i64),
                };
                match (from, to) {
                    (Some(from), Some(to)) => format.range_of(&write(*from), &write(*to)).text,
                    (Some(from), None) => {
                        format!("{} {}", locale.pick("From", "Ab"), write(*from))
                    }
                    (None, Some(to)) => {
                        format!("{} {}", locale.pick("Under", "Unter"), write(*to))
                    }
                    (None, None) => locale.pick("Any", "Alle").to_owned(),
                }
            }
            Pick::Flag(on) => {
                let (yes, no) = self.yes_no_words(locale);
                if *on { yes } else { no }.to_string()
            }
        }
    }
}

fn in_range(v: f64, from: Option<f64>, to: Option<f64>) -> bool {
    from.is_none_or(|f| v >= f) && to.is_none_or(|t| v < t)
}

/// One choice in a facet's section of the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// A value of a one-of or any-of facet.
    Value(SharedString),
    /// A band of a range facet, by its index.
    Band(usize),
    /// Yes (`true`) or no of a yes/no facet.
    Flag(bool),
}

/// What a filter that is on holds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Pick {
    /// The values picked, in the order they were picked.
    Values(Vec<String>),
    /// From (in) and to (not in); `None` is open.
    Range { from: Option<f64>, to: Option<f64> },
    /// Yes or no.
    Flag(bool),
}

/// A filter that is on: a facet's key and what is picked.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Filter {
    pub facet: String,
    pub pick: Pick,
}

/// What the user has asked of a scope: the words in the field, the filters that are
/// on (in the order they were turned on, which is the tokens' order) and the sort.
/// An app keeps it per page; serializable with the kit's `serde` feature, like
/// [`crate::parts::ViewState`].
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct FacetState {
    /// The words typed in the field, as typed.
    pub words: String,
    pub filters: Vec<Filter>,
    /// The sort picked; `None` is the first sort the scope offers. A table takes it
    /// as its [`crate::parts::ViewState::sort`].
    pub sort: Option<SortKey>,
}

impl FacetState {
    /// What `facet` has picked, if it is on.
    pub fn pick(&self, facet: &str) -> Option<&Pick> {
        self.filters
            .iter()
            .find(|f| f.facet == facet)
            .map(|f| &f.pick)
    }

    /// How many filters are on (the Filters button's badge).
    pub fn filter_count(&self) -> usize {
        self.filters.len()
    }

    /// Whether anything narrows the records: words or a filter.
    pub fn is_narrowed(&self) -> bool {
        !self.filters.is_empty() || !words(&self.words).is_empty()
    }

    /// Put `pick` in place for `facet`, where its filter was; `None` turns it off. A
    /// new filter goes last.
    pub fn set(&mut self, facet: &str, pick: Option<Pick>) {
        let at = self.filters.iter().position(|f| f.facet == facet);
        match (at, pick) {
            (Some(at), Some(pick)) => self.filters[at].pick = pick,
            (Some(at), None) => {
                self.filters.remove(at);
            }
            (None, Some(pick)) => self.filters.push(Filter {
                facet: facet.to_owned(),
                pick,
            }),
            (None, None) => {}
        }
    }

    /// Turn `facet`'s filter off (its token's remove button).
    pub fn remove(&mut self, facet: &str) {
        self.set(facet, None);
    }

    /// Turn off the filter turned on last (Backspace in an empty field). Whether there
    /// was one.
    pub fn remove_last(&mut self) -> bool {
        self.filters.pop().is_some()
    }

    /// Every filter off (the panel's "Clear all"); the words and the sort stay.
    pub fn clear_filters(&mut self) {
        self.filters.clear();
    }

    /// Words and filters off ("Clear filters" where nothing matches); the sort stays.
    pub fn clear(&mut self) {
        self.words.clear();
        self.filters.clear();
    }
}

/// How a sort's direction is said, by what it sorts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortWords {
    /// Names: A to Z, Z to A.
    Alphabet,
    /// Amounts: lowest first, highest first.
    Amount,
    /// Dates ahead (a due date): soonest first, latest first.
    Upcoming,
    /// Dates behind (a creation date): oldest first, newest first.
    Past,
}

impl SortWords {
    /// The direction in words: ascending, or descending.
    pub fn direction(self, descending: bool, locale: Locale) -> &'static str {
        let (en, de) = match (self, descending) {
            (SortWords::Alphabet, false) => ("A to Z", "A bis Z"),
            (SortWords::Alphabet, true) => ("Z to A", "Z bis A"),
            (SortWords::Amount, false) => ("lowest first", "niedrigste zuerst"),
            (SortWords::Amount, true) => ("highest first", "h\u{f6}chste zuerst"),
            (SortWords::Upcoming, false) => ("soonest first", "fr\u{fc}heste zuerst"),
            (SortWords::Upcoming, true) => ("latest first", "sp\u{e4}teste zuerst"),
            (SortWords::Past, false) => ("oldest first", "\u{e4}lteste zuerst"),
            (SortWords::Past, true) => ("newest first", "neueste zuerst"),
        };
        locale.pick(en, de)
    }
}

/// One entry of the Sort menu: a key (a column and its direction, the same a
/// [`crate::parts::Table`] sorts by), what it sorts by, and how its direction is said.
pub struct SortOption<R> {
    pub key: SortKey,
    field: SharedString,
    words: SortWords,
    value: Read<R, SortValue>,
}

impl<R> Clone for SortOption<R> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            field: self.field.clone(),
            words: self.words,
            value: self.value.clone(),
        }
    }
}

impl<R> SortOption<R> {
    /// Sorting by `key`: `field` names what it sorts by ("Due date"), `words` how
    /// its direction is said.
    pub fn new(
        key: SortKey,
        field: impl Into<SharedString>,
        words: SortWords,
        value: impl Fn(&R) -> SortValue + 'static,
    ) -> Self {
        Self {
            key,
            field: field.into(),
            words,
            value: Rc::new(value),
        }
    }

    /// The menu's words for it: "Due date, soonest first", "Total, highest first".
    pub fn label(&self, locale: Locale) -> String {
        format!(
            "{}, {}",
            self.field,
            self.words.direction(self.key.descending, locale)
        )
    }
}

/// A token in the field: one filter that is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// The facet's key: what removing the token turns off.
    pub facet: SharedString,
    /// The facet's label ("Status").
    pub label: SharedString,
    /// What is picked ("Open, Ready").
    pub value: SharedString,
}

impl Token {
    /// The token as one line: "Status: Open, Ready".
    pub fn text(&self) -> String {
        format!("{}: {}", self.label, self.value)
    }
}

/// A choice in the panel with how many records it would show.
#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceCount {
    pub choice: Choice,
    pub label: SharedString,
    /// The records with this choice among those the words and the *other* facets'
    /// filters leave: what picking it would show (or add).
    pub count: usize,
    pub on: bool,
}

/// A facet's section of the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct FacetCounts {
    /// The facet's index in [`Facets::facets`].
    pub facet: usize,
    pub choices: Vec<ChoiceCount>,
}

/// The facet model of one scope: the text fields its words search, its facets, its
/// sorts, and the noun its result count is in. It filters, sorts and counts records
/// against a [`FacetState`]; it holds no records and no state itself.
pub struct Facets<R> {
    placeholder: SharedString,
    noun: (SharedString, SharedString),
    fields: Vec<Read<R, SharedString>>,
    facets: Vec<Facet<R>>,
    sorts: Vec<SortOption<R>>,
}

impl<R> Clone for Facets<R> {
    fn clone(&self) -> Self {
        Self {
            placeholder: self.placeholder.clone(),
            noun: self.noun.clone(),
            fields: self.fields.clone(),
            facets: self.facets.clone(),
            sorts: self.sorts.clone(),
        }
    }
}

impl<R> Facets<R> {
    /// A scope over records named `one` and `many` ("order", "orders"); `placeholder`
    /// says what the words search ("Search orders by number or customer").
    pub fn new(
        placeholder: impl Into<SharedString>,
        one: impl Into<SharedString>,
        many: impl Into<SharedString>,
    ) -> Self {
        Self {
            placeholder: placeholder.into(),
            noun: (one.into(), many.into()),
            fields: Vec::new(),
            facets: Vec::new(),
            sorts: Vec::new(),
        }
    }

    /// A text field the words search (a number, a name).
    pub fn text(mut self, read: impl Fn(&R) -> SharedString + 'static) -> Self {
        self.fields.push(Rc::new(read));
        self
    }

    pub fn facet(mut self, facet: Facet<R>) -> Self {
        self.facets.push(facet);
        self
    }

    /// An entry of the Sort menu, in the order the menu lists them.
    pub fn sort(mut self, option: SortOption<R>) -> Self {
        self.sorts.push(option);
        self
    }

    /// Both directions of a sort, ascending first.
    pub fn sort_both(
        self,
        column: impl Into<String>,
        field: impl Into<SharedString>,
        words: SortWords,
        value: impl Fn(&R) -> SortValue + 'static,
    ) -> Self {
        let column = column.into();
        let field = field.into();
        let value: Read<R, SortValue> = Rc::new(value);
        let up = SortOption {
            key: SortKey::ascending(column.clone()),
            field: field.clone(),
            words,
            value: value.clone(),
        };
        let down = SortOption {
            key: SortKey::descending(column),
            field,
            words,
            value,
        };
        self.sort(up).sort(down)
    }

    pub fn placeholder(&self) -> &SharedString {
        &self.placeholder
    }

    pub fn facets(&self) -> &[Facet<R>] {
        &self.facets
    }

    pub fn sorts(&self) -> &[SortOption<R>] {
        &self.sorts
    }

    /// The facet with `key`.
    pub fn facet_by_key(&self, key: &str) -> Option<&Facet<R>> {
        self.facets.iter().find(|f| f.key.as_ref() == key)
    }

    /// The result count in the scope's noun: "38 orders", "1 order", "No orders".
    pub fn result_count(&self, n: usize, format: &Format) -> Formatted {
        format.plural(n, &self.noun.0, &self.noun.1)
    }

    /// The sort `state` asks for, or the first the scope offers.
    pub fn current_sort(&self, state: &FacetState) -> Option<&SortOption<R>> {
        state
            .sort
            .as_ref()
            .and_then(|key| self.sorts.iter().find(|o| o.key == *key))
            .or_else(|| self.sorts.first())
    }

    /// `state` without what this scope cannot hold (a kept state from an older
    /// version): filters of unknown facets or of the wrong kind, empty value lists,
    /// a second filter for one facet, a sort it does not offer.
    pub fn clean(&self, mut state: FacetState) -> FacetState {
        let mut seen: Vec<String> = Vec::new();
        state.filters.retain(|filter| {
            let fits = self
                .facet_by_key(&filter.facet)
                .is_some_and(|f| f.fits(&filter.pick))
                && !matches!(&filter.pick, Pick::Values(v) if v.is_empty())
                && !seen.contains(&filter.facet);
            if fits {
                seen.push(filter.facet.clone());
            }
            fits
        });
        if state
            .sort
            .as_ref()
            .is_some_and(|key| !self.sorts.iter().any(|o| o.key == *key))
        {
            state.sort = None;
        }
        state
    }

    /// Whether `record` has every word of `query` (from [`super::words::words`]) in its
    /// text fields.
    fn has_words(&self, record: &R, query: &[String]) -> bool {
        if query.is_empty() {
            return true;
        }
        let text: Vec<String> = self
            .fields
            .iter()
            .flat_map(|read| words(&read(record)))
            .collect();
        all_words_match(query, &text)
    }

    /// Whether `record` passes `state`'s words and filters.
    pub fn matches(&self, record: &R, state: &FacetState) -> bool {
        self.has_words(record, &words(&state.words))
            && state.filters.iter().all(|filter| {
                self.facet_by_key(&filter.facet)
                    .is_none_or(|f| f.passes(record, &filter.pick))
            })
    }

    /// The records `state` leaves, as indices into `rows`, in its sort (ties, and
    /// every record when the scope offers no sort, in the rows' own order). Set them
    /// on a list, or the records at them on a [`crate::parts::Table`].
    pub fn apply(&self, rows: &[R], state: &FacetState) -> Vec<usize> {
        let query = words(&state.words);
        let mut order: Vec<usize> = (0..rows.len())
            .filter(|&i| {
                let row = &rows[i];
                self.has_words(row, &query)
                    && state.filters.iter().all(|filter| {
                        self.facet_by_key(&filter.facet)
                            .is_none_or(|f| f.passes(row, &filter.pick))
                    })
            })
            .collect();
        if let Some(sort) = self.current_sort(state) {
            let values: Vec<Prepared> = order
                .iter()
                .map(|&i| (sort.value)(&rows[i]).into())
                .collect();
            let mut ranked: Vec<(usize, Prepared)> = order.into_iter().zip(values).collect();
            ranked.sort_by(|(_, a), (_, b)| compare(a, b, sort.key.descending));
            order = ranked.into_iter().map(|(i, _)| i).collect();
        }
        order
    }

    /// Every facet's choices with their counts. A choice's count is taken among the
    /// records the words and the other facets' filters leave, never its own facet's:
    /// with Open picked, Ready's count is what picking it would add. A choice with no
    /// records keeps its place with a count of 0.
    pub fn counts(&self, rows: &[R], state: &FacetState, locale: Locale) -> Vec<FacetCounts> {
        let query = words(&state.words);
        let worded: Vec<bool> = rows.iter().map(|r| self.has_words(r, &query)).collect();
        // passes[f][r]: whether row r passes the filter of facet f (true when off).
        let passes: Vec<Vec<bool>> = self
            .facets
            .iter()
            .map(|facet| match state.pick(&facet.key) {
                Some(pick) => rows.iter().map(|r| facet.passes(r, pick)).collect(),
                None => vec![true; rows.len()],
            })
            .collect();
        self.facets
            .iter()
            .enumerate()
            .map(|(f, facet)| {
                let pick = state.pick(&facet.key);
                let base: Vec<usize> = (0..rows.len())
                    .filter(|&r| {
                        worded[r] && passes.iter().enumerate().all(|(g, p)| g == f || p[r])
                    })
                    .collect();
                let choices = facet
                    .choices(rows, pick)
                    .into_iter()
                    .map(|choice| ChoiceCount {
                        count: base
                            .iter()
                            .filter(|&&r| facet.has(&rows[r], &choice))
                            .count(),
                        label: facet.choice_label(&choice, locale),
                        on: facet.is_on(pick, &choice),
                        choice,
                    })
                    .collect();
                FacetCounts { facet: f, choices }
            })
            .collect()
    }

    /// `state` with `choice` of the facet at `facet` switched on or off.
    pub fn toggle(&self, state: &mut FacetState, facet: usize, choice: &Choice) {
        let Some(facet) = self.facets.get(facet) else {
            return;
        };
        let pick = facet.toggled(state.pick(&facet.key), choice);
        state.set(&facet.key, pick);
    }

    /// The tokens of the filters that are on, in the order they were turned on.
    pub fn tokens(&self, state: &FacetState, format: &Format) -> Vec<Token> {
        state
            .filters
            .iter()
            .filter_map(|filter| {
                let facet = self.facet_by_key(&filter.facet)?;
                Some(Token {
                    facet: facet.key.clone(),
                    label: facet.label.clone(),
                    value: facet.token_value(&filter.pick, format).into(),
                })
            })
            .collect()
    }

    /// The Sort menu's entries in words, in order.
    pub fn sort_labels(&self, locale: Locale) -> Vec<String> {
        self.sorts.iter().map(|o| o.label(locale)).collect()
    }
}
