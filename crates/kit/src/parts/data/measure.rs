//! Column widths: measuring what a column holds and fitting the columns to the room.

use super::column::{Body, Column, ColumnNeed, Width, fit_columns};
use crate::format::Format;
use crate::gpui::{App, FontWeight, Hsla, Pixels, TextRun, Window, px};
use crate::parts::tabular_figures;
use crate::{space, tokens};

/// A cell's inset on each side.
pub(crate) const CELL_PAD: Pixels = space::S8;
/// Room a sortable header keeps beside its label: the sort icon, a gap and a priority
/// digit.
pub(crate) const SORT_ROOM: Pixels = px(28.);
/// At most this many rows are measured for a fitted column.
const MEASURED_ROWS: usize = 500;
/// A fitted chart column (sparkline, stacked bar) is this wide.
const CHART_FIT: Pixels = px(96.);

/// What text is measured as: body or caption, and how heavy.
#[derive(Clone, Copy)]
pub(crate) enum Face {
    Body,
    /// Body text drawn medium: a value in a list of values.
    BodyMedium,
    /// Body text drawn semibold: a total.
    BodySemibold,
    Caption,
    CaptionMedium,
}

/// How wide `text` draws in the interface face with tabular figures.
pub(crate) fn text_width(text: &str, face: Face, window: &Window, cx: &App) -> Pixels {
    if text.is_empty() {
        return px(0.);
    }
    let mut font = window.text_style().font();
    font.family = tokens(cx).font.ui.into();
    font.features = tabular_figures();
    let rem = window.rem_size();
    let size = match face {
        Face::Body | Face::BodyMedium | Face::BodySemibold => rem,
        Face::Caption | Face::CaptionMedium => rem * (12. / 14.),
    };
    match face {
        Face::CaptionMedium | Face::BodyMedium => font.weight = FontWeight::MEDIUM,
        Face::BodySemibold => font.weight = FontWeight::SEMIBOLD,
        Face::Body | Face::Caption => {}
    }
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_string().into(), size, &[run], None)
        .width
}

/// The width a [`Width::Fit`] column needs, padding included: its widest value or
/// detail over the first rows, and its header when shown.
pub(crate) fn fit_width<'a, R: 'a>(
    column: &Column<R>,
    rows: impl IntoIterator<Item = &'a R>,
    header: bool,
    format: &Format,
    window: &Window,
    cx: &App,
) -> Pixels {
    let mut widest = if header {
        let room = if column.is_sortable() {
            SORT_ROOM
        } else {
            px(0.)
        };
        text_width(column.label(), Face::CaptionMedium, window, cx) + room
    } else {
        px(0.)
    };
    if matches!(column.body(), Body::Text(_)) {
        for row in rows.into_iter().take(MEASURED_ROWS) {
            if let Some(text) = column.text_of(row, format) {
                widest = widest.max(if column.is_badge() {
                    // A badge's caption, with its inset on each side.
                    text_width(&text.text, Face::CaptionMedium, window, cx) + space::S8 * 2.
                } else {
                    text_width(&text.text, Face::Body, window, cx)
                });
            }
            if let Some(detail) = column.detail_of(row, format) {
                widest = widest.max(text_width(&detail.text, Face::Caption, window, cx));
            }
        }
    } else {
        widest = widest.max(CHART_FIT);
    }
    // A pixel of slack against rounding, so a fitted value never truncates.
    widest.ceil() + px(1.) + CELL_PAD * 2.
}

/// What a column needs from [`fit_columns`]: a fitted column's measured width is
/// `fitted`.
pub(crate) fn need<R>(column: &Column<R>, fitted: Pixels, keep: bool) -> ColumnNeed {
    let (min, share) = match column.width_rule() {
        Width::Fixed(width) => (width, 0.),
        Width::Fraction { share, min } => (min, share),
        Width::Fit => (fitted, 0.),
    };
    ColumnNeed {
        min,
        share,
        priority: column.priority_rank(),
        keep,
    }
}

/// Which columns may drop when the room is short.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// The first column stays; the others drop by priority.
    First,
    /// None drops (a table that scrolls sideways): the room only grows the shares.
    All,
}

/// The widths of `columns` in `available` room (`None` before it is known: every
/// column at its minimum), `None` for a column dropped; `fitted` holds the measured
/// widths of the fitted columns.
pub(crate) fn widths<R>(
    columns: &[&Column<R>],
    fitted: &[Pixels],
    keep: Keep,
    available: Option<Pixels>,
) -> Vec<Option<Pixels>> {
    let needs: Vec<ColumnNeed> = columns
        .iter()
        .zip(fitted)
        .enumerate()
        .map(|(i, (column, fitted))| need(column, *fitted, keep == Keep::All || i == 0))
        .collect();
    fit_columns(&needs, available)
}
