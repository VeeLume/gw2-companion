//! One column model for aligned rows and tables: what a column shows, how it sorts,
//! totals, edits, and how wide it is.
//!
//! A [`Column`] is built from a row type `R` and closures over it. Nothing here draws:
//! [`super::AlignedRows`] and [`super::Table`] read the same columns, and the logic
//! (sorting, totals, which columns fit a width, edits, the stored view) is tested
//! without a window.
//!
//! - Text comes from [`Format`], never a format string; a value that is absent shows
//!   its [`Missing`] reason, muted, never a dash.
//! - Numeric columns are right aligned in tabular figures.
//! - When the container is too narrow, columns drop by [`Column::priority`], lowest
//!   first; a table never scrolls sideways unless asked to.

use std::cmp::Ordering;
use std::rc::Rc;

use crate::Tone;
use crate::format::{Format, Formatted, Missing};
use crate::gpui::{Pixels, SharedString, px};
use crate::l10n::{Texts, kt};

/// How wide a column is. Every width is the whole cell, its padding included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    /// Exactly this wide.
    Fixed(Pixels),
    /// A share of the room left once the other columns have theirs, never below `min`.
    Fraction { share: f32, min: Pixels },
    /// As wide as its widest value (header included), measured.
    Fit,
}

impl Width {
    /// [`Width::Fixed`] in pixels.
    pub fn px(width: f32) -> Width {
        Width::Fixed(px(width))
    }

    /// [`Width::Fraction`] with a 96 px minimum.
    pub fn fr(share: f32) -> Width {
        Width::Fraction {
            share,
            min: px(96.),
        }
    }

    /// [`Width::Fraction`] with its own minimum.
    pub fn fr_min(share: f32, min: f32) -> Width {
        Width::Fraction {
            share,
            min: px(min),
        }
    }
}

/// What a column sorts by.
#[derive(Clone, Debug, PartialEq)]
pub enum SortValue {
    /// Absent: sorts last in either direction.
    Missing,
    Number(f64),
    /// Compared without case.
    Text(SharedString),
}

/// What a column's total is. Absent values are left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Total {
    /// The sum, written as the column writes its values.
    Sum,
    /// The mean of the present values, written as the column writes its values.
    Average,
    /// How many rows have a value.
    Count,
}

impl Total {
    /// The kind's name, for the totals row.
    pub fn name(self, t: Texts) -> String {
        match self {
            Total::Sum => kt!(t, "kit-total-sum"),
            Total::Average => kt!(t, "kit-total-average"),
            Total::Count => kt!(t, "kit-total-count"),
        }
    }
}

/// A small chart drawn in a column's cells, behind or beside the value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Inline {
    #[default]
    None,
    /// A bar under the value, its length the value against `max` (the column's largest
    /// value when `None`).
    Bar { max: Option<f64> },
    /// The cell tinted along the sequential ramp, from the column's smallest value to its
    /// largest.
    Heat,
}

/// One part of a stacked bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub value: f64,
    pub tone: Tone,
    /// What the part is, for its tooltip and screen readers.
    pub label: SharedString,
}

impl Segment {
    pub fn new(label: impl Into<SharedString>, value: f64, tone: Tone) -> Segment {
        Segment {
            value,
            tone,
            label: label.into(),
        }
    }
}

type TextFn<R> = Rc<dyn Fn(&R, &Format) -> Option<Formatted>>;
/// A closure reading something from a row.
pub(crate) type RowFn<R, T> = Rc<dyn Fn(&R) -> T>;
type WriteFn = Rc<dyn Fn(f64, &Format) -> Formatted>;
type InitialFn<R> = Rc<dyn Fn(&R, &Format) -> String>;
type CommitFn<R> = Rc<dyn Fn(&mut R, &str, &Format) -> Result<(), SharedString>>;

/// What fills a column's cells.
pub(crate) enum Body<R> {
    Text(TextFn<R>),
    Sparkline(RowFn<R, Vec<f64>>),
    Stacked(RowFn<R, Vec<Segment>>),
}

struct Edit<R> {
    initial: InitialFn<R>,
    commit: CommitFn<R>,
}

/// One column of [`super::AlignedRows`] or [`super::Table`] over rows of type `R`.
pub struct Column<R> {
    key: SharedString,
    label: SharedString,
    body: Body<R>,
    value: Option<RowFn<R, Option<f64>>>,
    write: Option<WriteFn>,
    sort: Option<RowFn<R, SortValue>>,
    sortable: bool,
    numeric: bool,
    tone: Option<RowFn<R, Tone>>,
    detail: Option<TextFn<R>>,
    note: Option<SharedString>,
    missing: Missing,
    width: Width,
    priority: u8,
    total: Option<Total>,
    inline: Inline,
    edit: Option<Edit<R>>,
    hidden: bool,
    badge: bool,
}

impl<R: 'static> Column<R> {
    fn with_body(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        body: Body<R>,
    ) -> Self {
        Column {
            key: key.into(),
            label: label.into(),
            body,
            value: None,
            write: None,
            sort: None,
            sortable: true,
            numeric: false,
            tone: None,
            detail: None,
            note: None,
            missing: Missing::Unknown,
            width: Width::fr(1.),
            priority: 50,
            total: None,
            inline: Inline::None,
            edit: None,
            hidden: false,
            badge: false,
        }
    }

    /// Text the app already has (a name, a category), sorted as text.
    pub fn text(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        text: impl Fn(&R) -> Option<SharedString> + 'static,
    ) -> Self {
        Self::with_body(
            key,
            label,
            Body::Text(Rc::new(move |row, _| {
                text(row).map(|text| Formatted {
                    text: text.to_string(),
                    ..Formatted::default()
                })
            })),
        )
    }

    /// A number: sorted, totalled and drawn (bar, heat) by `value`, written by `write`
    /// (a [`Format`] kind: count, money, amount), right aligned in tabular figures.
    pub fn number(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        value: impl Fn(&R) -> Option<f64> + 'static,
        write: impl Fn(f64, &Format) -> Formatted + 'static,
    ) -> Self {
        let value: RowFn<R, Option<f64>> = Rc::new(value);
        let write: WriteFn = Rc::new(write);
        let mut column = Self::with_body(
            key,
            label,
            Body::Text({
                let (value, write) = (value.clone(), write.clone());
                Rc::new(move |row, format| {
                    value(row)
                        .filter(|v| v.is_finite())
                        .map(|v| write(v, format))
                })
            }),
        );
        column.value = Some(value);
        column.write = Some(write);
        column.numeric = true;
        column.width = Width::Fit;
        column
    }

    /// Text the column formats itself (a date, an age, a range): sorted by its text
    /// unless [`Column::sort_by`] says otherwise.
    pub fn formatted(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        text: impl Fn(&R, &Format) -> Option<Formatted> + 'static,
    ) -> Self {
        Self::with_body(key, label, Body::Text(Rc::new(text)))
    }

    /// A sparkline of recent values, oldest first. Not sortable unless given
    /// [`Column::sort_by`].
    pub fn sparkline(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        values: impl Fn(&R) -> Vec<f64> + 'static,
    ) -> Self {
        let mut column = Self::with_body(key, label, Body::Sparkline(Rc::new(values)));
        column.sortable = false;
        column.width = Width::px(96.);
        column
    }

    /// A stacked bar of parts. Not sortable unless given [`Column::sort_by`].
    pub fn stacked(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        segments: impl Fn(&R) -> Vec<Segment> + 'static,
    ) -> Self {
        let mut column = Self::with_body(key, label, Body::Stacked(Rc::new(segments)));
        column.sortable = false;
        column.width = Width::fr_min(1., 96.);
        column
    }

    /// The cell's text by row, where it needs more than the value (a unit that differs
    /// by row, say); the value still sorts, totals and draws.
    pub fn text_by(mut self, text: impl Fn(&R, &Format) -> Option<Formatted> + 'static) -> Self {
        self.body = Body::Text(Rc::new(text));
        self
    }

    /// Sort by this instead of the value or the text.
    pub fn sort_by(mut self, sort: impl Fn(&R) -> SortValue + 'static) -> Self {
        self.sort = Some(Rc::new(sort));
        self.sortable = true;
        self
    }

    /// The header does not sort by this column.
    pub fn unsortable(mut self) -> Self {
        self.sortable = false;
        self
    }

    /// Right aligned in tabular figures (numbers are already).
    pub fn numeric(mut self, numeric: bool) -> Self {
        self.numeric = numeric;
        self
    }

    /// The value's tone, by row (stock below its reorder level, say); replaces the tone
    /// the format gave. A missing value stays muted.
    pub fn tone(mut self, tone: impl Fn(&R) -> Tone + 'static) -> Self {
        self.tone = Some(Rc::new(tone));
        self
    }

    /// A second line under the value, muted: the cell becomes two lines.
    pub fn detail(mut self, detail: impl Fn(&R, &Format) -> Option<Formatted> + 'static) -> Self {
        self.detail = Some(Rc::new(detail));
        self
    }

    /// What the column means, for the header's tooltip.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Why a cell can be empty, shown in its place ([`Missing::Unknown`] unless set).
    pub fn missing(mut self, missing: Missing) -> Self {
        self.missing = missing;
        self
    }

    pub fn width(mut self, width: Width) -> Self {
        self.width = width;
        self
    }

    /// Which columns stay when the container is narrow: the lowest priority drops first
    /// (default 50; the first column of a table never drops).
    pub fn priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }

    /// A total for the table's totals row. Needs a [`Column::number`].
    pub fn total(mut self, total: Total) -> Self {
        self.total = Some(total);
        self
    }

    /// A bar under each value, against `max` (the column's largest when `None`).
    pub fn bar(mut self, max: Option<f64>) -> Self {
        self.inline = Inline::Bar { max };
        self
    }

    /// Cells tinted along the sequential ramp by value.
    pub fn heat(mut self) -> Self {
        self.inline = Inline::Heat;
        self
    }

    /// Hidden until the user shows it in the column chooser.
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// Each cell's text as a badge in its tone (a status: "Ready" in good), muted when
    /// the text has no tone of its own.
    pub fn badge(mut self) -> Self {
        self.badge = true;
        self
    }

    /// Editable in a table: `initial` is the text the editor starts with, `parse` reads
    /// and validates what the user typed (its error is shown at the cell and is a
    /// sentence for the user), `apply` stores the parsed value in the row.
    pub fn editable<V: 'static>(
        mut self,
        initial: impl Fn(&R, &Format) -> String + 'static,
        parse: impl Fn(&str, &Format) -> Result<V, SharedString> + 'static,
        apply: impl Fn(&mut R, V) + 'static,
    ) -> Self {
        self.edit = Some(Edit {
            initial: Rc::new(initial),
            commit: Rc::new(move |row, text, format| {
                let value = parse(text, format)?;
                apply(row, value);
                Ok(())
            }),
        });
        self
    }
}

impl<R> Column<R> {
    pub fn key(&self) -> &SharedString {
        &self.key
    }

    pub fn label(&self) -> &SharedString {
        &self.label
    }

    pub fn note_text(&self) -> Option<&SharedString> {
        self.note.as_ref()
    }

    pub fn is_numeric(&self) -> bool {
        self.numeric
    }

    pub fn is_sortable(&self) -> bool {
        self.sortable
    }

    pub fn is_editable(&self) -> bool {
        self.edit.is_some()
    }

    pub fn is_hidden_by_default(&self) -> bool {
        self.hidden
    }

    pub fn is_badge(&self) -> bool {
        self.badge
    }

    pub fn has_detail(&self) -> bool {
        self.detail.is_some()
    }

    pub fn width_rule(&self) -> Width {
        self.width
    }

    pub fn priority_rank(&self) -> u8 {
        self.priority
    }

    pub fn total_kind(&self) -> Option<Total> {
        self.total
    }

    pub fn inline(&self) -> Inline {
        self.inline
    }

    pub(crate) fn body(&self) -> &Body<R> {
        &self.body
    }

    /// The row's number, for sorting, totals and inline charts.
    pub fn number_of(&self, row: &R) -> Option<f64> {
        self.value
            .as_ref()
            .and_then(|value| value(row))
            .filter(|v| v.is_finite())
    }

    /// The cell's text: the value written by its format, or its missing reason, muted.
    /// `None` for cells that draw a chart instead (sparkline, stacked bar).
    pub fn text_of(&self, row: &R, format: &Format) -> Option<Formatted> {
        let Body::Text(text) = &self.body else {
            return None;
        };
        Some(match text(row, format) {
            Some(mut formatted) => {
                if let Some(tone) = &self.tone {
                    formatted.tone = tone(row);
                }
                formatted
            }
            None => format.missing(&self.missing),
        })
    }

    /// The cell's second line, if the column has one and the row a value for it.
    pub fn detail_of(&self, row: &R, format: &Format) -> Option<Formatted> {
        self.detail.as_ref().and_then(|detail| detail(row, format))
    }

    pub(crate) fn sparkline_of(&self, row: &R) -> Vec<f64> {
        match &self.body {
            Body::Sparkline(values) => values(row),
            _ => Vec::new(),
        }
    }

    pub(crate) fn segments_of(&self, row: &R) -> Vec<Segment> {
        match &self.body {
            Body::Stacked(segments) => segments(row),
            _ => Vec::new(),
        }
    }

    /// What the row sorts by in this column: its own sort, else its number, else its
    /// text.
    pub fn sort_value(&self, row: &R) -> SortValue {
        if let Some(sort) = &self.sort {
            return sort(row);
        }
        if self.value.is_some() {
            return self
                .number_of(row)
                .map_or(SortValue::Missing, SortValue::Number);
        }
        match &self.body {
            Body::Text(text) => text(row, &Format::default())
                .map_or(SortValue::Missing, |f| SortValue::Text(f.text.into())),
            _ => SortValue::Missing,
        }
    }

    /// The column's total over `rows`, written as the column writes its values (a count
    /// as a count); `None` without a total. An average of nothing is the column's
    /// missing reason.
    pub fn total_of<'a>(
        &self,
        rows: impl IntoIterator<Item = &'a R>,
        format: &Format,
    ) -> Option<Formatted>
    where
        R: 'a,
    {
        let total = self.total?;
        let values: Vec<f64> = rows
            .into_iter()
            .filter_map(|row| self.number_of(row))
            .collect();
        if total == Total::Count {
            return Some(format.count(values.len()));
        }
        let write = self.write.as_ref()?;
        let sum: f64 = values.iter().sum();
        Some(match total {
            Total::Sum => write(sum, format),
            Total::Average if values.is_empty() => format.missing(&self.missing),
            Total::Average => write(sum / values.len() as f64, format),
            Total::Count => unreachable!("handled above"),
        })
    }

    /// The text an editor of this cell starts with; `None` when the column is not
    /// editable.
    pub fn edit_text(&self, row: &R, format: &Format) -> Option<String> {
        self.edit.as_ref().map(|edit| (edit.initial)(row, format))
    }

    /// Validate `text` and store it in the row; on an error the row is unchanged.
    pub fn commit_edit(
        &self,
        row: &mut R,
        text: &str,
        format: &Format,
    ) -> Result<(), SharedString> {
        match &self.edit {
            Some(edit) => (edit.commit)(row, text, format),
            None => Err(kt!(format, "kit-table-not-editable").into()),
        }
    }
}

/// Reads a number as the user typed it in the formatter's locale: group separators and
/// spaces are ignored, the locale's decimal separator is the decimal point, a true
/// minus counts as a minus. `None` when it is not a number.
pub fn parse_number(text: &str, format: &Format) -> Option<f64> {
    let style = format.locale.style();
    let (group, decimal) = (style.group_separator(), style.decimal_separator());
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|&c| c != group && !c.is_whitespace() && c != '\u{a0}')
        .map(|c| match c {
            c if c == decimal => '.',
            '\u{2212}' => '-',
            c => c,
        })
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// One key of a table's sort: a column and its direction.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SortKey {
    pub column: String,
    pub descending: bool,
}

impl SortKey {
    pub fn ascending(column: impl Into<String>) -> SortKey {
        SortKey {
            column: column.into(),
            descending: false,
        }
    }

    pub fn descending(column: impl Into<String>) -> SortKey {
        SortKey {
            column: column.into(),
            descending: true,
        }
    }
}

/// A sort value prepared for comparing: text lowered once.
#[derive(Debug)]
pub(crate) enum Prepared {
    Missing,
    Number(f64),
    Text(String),
}

impl From<SortValue> for Prepared {
    fn from(value: SortValue) -> Prepared {
        match value {
            SortValue::Missing => Prepared::Missing,
            SortValue::Number(n) if n.is_nan() => Prepared::Missing,
            SortValue::Number(n) => Prepared::Number(n),
            SortValue::Text(text) => Prepared::Text(text.to_lowercase()),
        }
    }
}

pub(crate) fn compare(a: &Prepared, b: &Prepared, descending: bool) -> Ordering {
    let present = match (a, b) {
        (Prepared::Missing, Prepared::Missing) => return Ordering::Equal,
        // Missing values go last whichever way the column sorts.
        (Prepared::Missing, _) => return Ordering::Greater,
        (_, Prepared::Missing) => return Ordering::Less,
        (Prepared::Number(a), Prepared::Number(b)) => a.total_cmp(b),
        (Prepared::Text(a), Prepared::Text(b)) => a.cmp(b),
        (Prepared::Number(_), Prepared::Text(_)) => Ordering::Less,
        (Prepared::Text(_), Prepared::Number(_)) => Ordering::Greater,
    };
    if descending {
        present.reverse()
    } else {
        present
    }
}

/// The order of `rows` under `keys`, as indices into `rows`: by the first key, ties by
/// the next, remaining ties in the rows' own order (the sort is stable). Keys naming no
/// sortable column are skipped.
pub fn sort_order<R>(rows: &[R], columns: &[Column<R>], keys: &[SortKey]) -> Vec<usize> {
    let keys: Vec<(&Column<R>, bool)> = keys
        .iter()
        .filter_map(|key| {
            columns
                .iter()
                .find(|c| c.key.as_ref() == key.column && c.sortable)
                .map(|c| (c, key.descending))
        })
        .collect();
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if keys.is_empty() {
        return order;
    }
    let values: Vec<Vec<Prepared>> = rows
        .iter()
        .map(|row| keys.iter().map(|(c, _)| c.sort_value(row).into()).collect())
        .collect();
    order.sort_by(|&a, &b| {
        keys.iter()
            .enumerate()
            .map(|(k, (_, descending))| compare(&values[a][k], &values[b][k], *descending))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal)
    });
    order
}

/// How a table is set up by its user, for the app to store and give back: the sort
/// and the columns shown or hidden against their defaults. Serializable with the
/// kit's `serde` feature.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ViewState {
    /// The sort keys, most significant first; empty is the rows' own order.
    pub sort: Vec<SortKey>,
    /// Columns shown by default that the user hid.
    pub hidden: Vec<String>,
    /// Columns hidden by default that the user showed.
    pub shown: Vec<String>,
}

impl ViewState {
    /// Whether `column` is shown.
    pub fn is_visible<R>(&self, column: &Column<R>) -> bool {
        let key = column.key.as_ref();
        if column.hidden {
            self.shown.iter().any(|k| k == key)
        } else {
            !self.hidden.iter().any(|k| k == key)
        }
    }

    /// Show or hide `column`.
    pub fn set_visible<R>(&mut self, column: &Column<R>, visible: bool) {
        let key = column.key.to_string();
        self.hidden.retain(|k| *k != key);
        self.shown.retain(|k| *k != key);
        match (column.hidden, visible) {
            (true, true) => self.shown.push(key),
            (false, false) => self.hidden.push(key),
            _ => {}
        }
    }

    /// Every column back to its default (the sort stays).
    pub fn reset_columns(&mut self) {
        self.hidden.clear();
        self.shown.clear();
    }

    /// Whether the columns are as their defaults.
    pub fn columns_are_default(&self) -> bool {
        self.hidden.is_empty() && self.shown.is_empty()
    }

    /// A header was clicked. A plain click sorts by the column alone, ascending, or
    /// reverses it when it already leads the sort; with `add` (shift-click) the column
    /// joins the sort as the next key, or reverses where it is.
    pub fn click_sort(&mut self, column: &str, add: bool) {
        if add {
            match self.sort.iter_mut().find(|k| k.column == column) {
                Some(key) => key.descending = !key.descending,
                None => self.sort.push(SortKey::ascending(column)),
            }
            return;
        }
        let descending = self
            .sort
            .first()
            .is_some_and(|k| k.column == column && !k.descending);
        self.sort = vec![SortKey {
            column: column.to_string(),
            descending,
        }];
    }

    /// Where `column` is in the sort (0 leads) and whether it is descending.
    pub fn sort_of(&self, column: &str) -> Option<(usize, bool)> {
        self.sort
            .iter()
            .position(|k| k.column == column)
            .map(|i| (i, self.sort[i].descending))
    }
}

/// One column's needs, for [`fit_columns`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnNeed {
    /// The narrowest it may be, its padding included.
    pub min: Pixels,
    /// Its share of the room left over; 0 for a column that does not grow.
    pub share: f32,
    pub priority: u8,
    /// Never dropped (a table's first column).
    pub keep: bool,
}

/// The width of each column in `available` room, `None` for a column dropped: while the
/// columns' minimums do not fit, the lowest priority drops (the rightmost of equals);
/// what is left over goes to the columns with a share, by share. Without `available`
/// (a table that scrolls sideways) nothing drops and shares get their minimum.
pub fn fit_columns(needs: &[ColumnNeed], available: Option<Pixels>) -> Vec<Option<Pixels>> {
    let mut kept = vec![true; needs.len()];
    let used = |kept: &[bool]| -> Pixels {
        needs
            .iter()
            .zip(kept)
            .filter(|(_, k)| **k)
            .fold(px(0.), |sum, (need, _)| sum + need.min)
    };
    let Some(available) = available else {
        return needs.iter().map(|need| Some(need.min)).collect();
    };
    while used(&kept) > available {
        let drop = needs
            .iter()
            .enumerate()
            .filter(|(i, need)| kept[*i] && !need.keep)
            // The lowest priority; of equals, the rightmost.
            .min_by(|(ia, a), (ib, b)| a.priority.cmp(&b.priority).then(ib.cmp(ia)))
            .map(|(i, _)| i);
        match drop {
            Some(i) => kept[i] = false,
            None => break,
        }
    }
    let left = (available - used(&kept)).max(px(0.));
    let shares: f32 = needs
        .iter()
        .zip(&kept)
        .filter(|(_, k)| **k)
        .map(|(need, _)| need.share)
        .sum();
    needs
        .iter()
        .zip(&kept)
        .map(|(need, &k)| {
            k.then(|| {
                if shares > 0. && need.share > 0. {
                    need.min + left * (need.share / shares)
                } else {
                    need.min
                }
            })
        })
        .collect()
}
