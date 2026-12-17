//! A column's cell, drawn the same in aligned rows and tables.

use super::column::{Body, Column, Inline};
use super::measure::CELL_PAD;
use super::{heat, sparkline, stacked_bar, toned_badge, value_bar, value_text};
use crate::format::{Format, Formatted};
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, Pixels, div, px};
use crate::parts::{TypeScale as _, skeleton_caption, skeleton_text, tabular_figures};
use crate::{Tone, tokens};

/// The smallest and largest value of a column over some rows: what bars and heat are
/// drawn against.
pub(crate) fn range_of<'a, R: 'a>(
    column: &Column<R>,
    rows: impl IntoIterator<Item = &'a R>,
) -> Option<(f64, f64)> {
    if column.inline() == Inline::None {
        return None;
    }
    rows.into_iter()
        .filter_map(|row| column.number_of(row))
        .fold(None, |range, v| match range {
            None => Some((v, v)),
            Some((lo, hi)) => Some((f64::min(lo, v), f64::max(hi, v))),
        })
}

/// The frame every cell sits in: its width, the row's height, the cell inset, the
/// content centred vertically and, for numbers, right aligned.
pub(crate) fn frame<R>(column: &Column<R>, width: Pixels) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .justify_center()
        .w(width)
        .h_full()
        .min_w_0()
        .px(CELL_PAD)
        .overflow_hidden()
        .when(column.is_numeric(), |el| el.items_end())
}

/// The value's text in a cell: one line, truncated, in tabular figures for numbers.
pub(crate) fn line(text: &Formatted, numeric: bool, cx: &App) -> Div {
    let c = tokens(cx).color;
    value_text(text, &c)
        .max_w_full()
        .truncate()
        .type_body()
        .when(numeric, |el| el.font_features(tabular_figures()))
}

/// The cell's content (text and detail, or its chart) in `frame`; heat tints the
/// frame.
pub(crate) fn fill<R>(
    frame: Div,
    column: &Column<R>,
    row: &R,
    format: &Format,
    range: Option<(f64, f64)>,
    cx: &App,
) -> Div {
    let c = tokens(cx).color;
    match column.body() {
        Body::Text(_) => {
            let text = column
                .text_of(row, format)
                .unwrap_or_else(|| format.missing(&crate::format::Missing::Unknown));
            let value = column.number_of(row);
            let frame = match (column.inline(), value, range) {
                (Inline::Heat, Some(v), Some((lo, hi))) => frame.bg(heat(v, lo, hi, cx)),
                _ => frame,
            };
            let frame = frame.when(column.is_badge(), |el| {
                el.debug_selector(|| "badge-cell".into())
            });
            let value_line = if column.is_badge() {
                let tone = match text.tone {
                    Tone::Normal => Tone::Muted,
                    tone => tone,
                };
                // The pill hugs its text: the frame is a column, which would stretch
                // it across the cell (a number's frame aligns it to the end).
                toned_badge(text.text.clone(), tone, cx)
                    .max_w_full()
                    .truncate()
                    .when(!column.is_numeric(), |el| el.self_start())
            } else {
                line(&text, column.is_numeric(), cx).debug_selector(|| "cell-text".into())
            };
            frame
                .child(value_line)
                .children(column.detail_of(row, format).map(|detail| {
                    let mut detail = detail;
                    if detail.tone == Tone::Normal {
                        detail.tone = Tone::Muted;
                    }
                    value_text(&detail, &c)
                        .max_w_full()
                        .truncate()
                        .type_caption()
                        .font_features(tabular_figures())
                }))
                .when_some(
                    match (column.inline(), value) {
                        (Inline::Bar { max }, Some(v)) => {
                            max.or(range.map(|(_, hi)| hi)).map(|max| (v, max))
                        }
                        _ => None,
                    },
                    |el, (v, max)| {
                        el.gap(px(2.))
                            .child(value_bar(v, max, text.tone_or(Tone::Normal), cx))
                    },
                )
        }
        Body::Sparkline(_) => frame.child(sparkline(column.sparkline_of(row), Tone::Normal, cx)),
        Body::Stacked(_) => frame.child(stacked_bar(&column.segments_of(row), cx)),
    }
}

/// The cell's shape while it loads: a bar where the text goes, as wide as the text
/// usually is, and a caption bar for a detail line.
pub(crate) fn skeleton<R>(frame: Div, column: &Column<R>, width: Pixels, i: usize) -> Div {
    let room = (width - CELL_PAD * 2.).max(px(8.));
    let widths = [0.7, 0.5, 0.85, 0.6];
    let text = if column.is_numeric() {
        room.min(px(64.)) * widths[(i + 1) % 4]
    } else {
        room * widths[i % 4]
    };
    match column.body() {
        Body::Text(_) => frame
            .child(skeleton_text(text))
            .when(column.has_detail(), |el| {
                el.child(skeleton_caption(text * 0.6))
            }),
        _ => frame.child(skeleton_text(room)),
    }
}

trait ToneOr {
    fn tone_or(&self, normal: Tone) -> Tone;
}

impl ToneOr for Formatted {
    /// A bar takes its value's tone, the accent for an untoned value.
    fn tone_or(&self, normal: Tone) -> Tone {
        match self.tone {
            Tone::Normal | Tone::Muted => normal,
            tone => tone,
        }
    }
}
