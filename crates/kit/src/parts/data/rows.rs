//! Aligned rows: a few records whose values line up in columns, without a header.

use std::rc::Rc;

use super::cell;
use super::column::{Column, Width};
use super::measure::{Keep, fit_width, widths};
use crate::format::Format;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ElementId, Pixels, SharedString, Window, canvas, div, px};
use crate::parts::Handler;
use crate::{space, tokens};

/// A few records, one per row, their values lined up in [`Column`]s with no header
/// row: a card's short list where a table would be too much. Columns drop by the
/// room they get, lowest priority first (the first column stays); a shown column whose
/// detail has text in any row makes every row two lines.
///
/// With [`AlignedRows::on_select`] each row is a tab stop that selects on click,
/// Enter or Space; the selected row is drawn in the accent tint.
#[derive(IntoElement)]
pub struct AlignedRows<R: 'static> {
    id: ElementId,
    columns: Rc<[Column<R>]>,
    rows: Rc<[R]>,
    selected: Option<usize>,
    on_select: Option<Handler<usize>>,
    loading: Option<usize>,
}

impl<R: 'static> AlignedRows<R> {
    pub fn new(id: impl Into<ElementId>, columns: Rc<[Column<R>]>, rows: Rc<[R]>) -> Self {
        Self {
            id: id.into(),
            columns,
            rows,
            selected: None,
            on_select: None,
            loading: None,
        }
    }

    /// The selected row, by its index in the rows.
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_select(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Show `count` rows of skeleton cells in the columns' places instead of the rows.
    pub fn loading(mut self, count: usize) -> Self {
        self.loading = Some(count);
        self
    }
}

impl<R: 'static> RenderOnce for AlignedRows<R> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let format = Format::of(cx);
        // The room the rows had last frame: columns drop by it.
        let width_state = window.use_keyed_state(
            SharedString::from(format!("aligned-rows-width-{:?}", self.id)),
            cx,
            |_, _| px(0.),
        );
        let room = *width_state.read(cx);
        let columns: Vec<&Column<R>> = self
            .columns
            .iter()
            .filter(|c| !c.is_hidden_by_default())
            .collect();
        let fitted: Vec<Pixels> = columns
            .iter()
            .map(|column| match column.width_rule() {
                Width::Fit if self.rows.is_empty() => px(72.),
                Width::Fit => fit_width(column, self.rows.iter(), false, &format, window, cx),
                _ => px(0.),
            })
            .collect();
        let laid = widths(
            &columns,
            &fitted,
            Keep::First,
            (room > px(0.)).then_some(room),
        );
        let shown: Vec<(&Column<R>, Pixels)> = columns
            .iter()
            .zip(&laid)
            .filter_map(|(column, width)| width.map(|w| (*column, w)))
            .collect();
        // Rows share one height: two lines when a shown column's detail has text in
        // any row, not merely because the column could have one.
        let two_lines = shown.iter().any(|(column, _)| {
            column.has_detail()
                && self.rows.iter().any(|row| {
                    column
                        .detail_of(row, &format)
                        .is_some_and(|detail| !detail.text.is_empty())
                })
        });
        let height = if two_lines {
            t.metrics.list_row
        } else {
            t.metrics.table_row
        };
        let measure = canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                if *width_state.read(cx) != width {
                    width_state.update(cx, |w, cx| {
                        *w = width;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let rows: Vec<AnyElement> = match self.loading {
            Some(count) => (0..count)
                .map(|i| {
                    div()
                        .flex()
                        .items_center()
                        .h(height)
                        .children(shown.iter().map(|(column, width)| {
                            cell::skeleton(cell::frame(column, *width), column, *width, i)
                        }))
                        .into_any_element()
                })
                .collect(),
            None => {
                let ranges: Vec<Option<(f64, f64)>> = shown
                    .iter()
                    .map(|(column, _)| cell::range_of(column, self.rows.iter()))
                    .collect();
                self.rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| {
                        let selected = self.selected == Some(i);
                        let on_select = self.on_select.clone();
                        let hover = c.role.hover;
                        div()
                            .id(i)
                            .flex()
                            .items_center()
                            .h(height)
                            .rounded(t.radius_control)
                            .when(selected, |el| el.bg(c.role.accent_tint))
                            .aria_selected(selected)
                            .when_some(on_select, |el, f| {
                                el.cursor_pointer()
                                    .tab_index(0)
                                    .focus_visible(|s| s.border_1().border_color(c.role.focus))
                                    .when(!selected, |el| el.hover(move |s| s.bg(hover)))
                                    .on_click(move |_, window, cx| f(&i, window, cx))
                            })
                            .children(shown.iter().zip(&ranges).map(|((column, width), range)| {
                                cell::fill(
                                    cell::frame(column, *width),
                                    column,
                                    row,
                                    &format,
                                    *range,
                                    cx,
                                )
                            }))
                            .into_any_element()
                    })
                    .collect()
            }
        };
        div()
            .id(self.id)
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::S2)
            .child(measure)
            .children(rows)
    }
}
