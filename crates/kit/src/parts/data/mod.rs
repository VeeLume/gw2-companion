//! Showing data, by how much there is and what the user does with it:
//!
//! - [`facts`], [`DataRow`]: a handful of labelled values about one thing.
//! - [`ListRow`]: a list, one record per row, read top to bottom (one line, or two with
//!   a detail).
//! - [`AlignedRows`]: a few records whose values line up in columns, without a header.
//! - [`Table`]: many records, compared and sorted (a header, sorting, totals, a column
//!   chooser, editable cells, virtualised rows).
//! - [`Tile`] on a [`Shelf`]: things recognised by picture or shape.
//!
//! Aligned rows and tables read one column model ([`Column`]). A selected record's
//! details open in a pane beside the list or table; the parts give the selection and
//! its look (the accent tint), the pane is the layout's. Inline visuals ([`value_bar`],
//! [`stacked_bar`], [`sparkline`], [`heat`]) sit in cells. Every part has a skeleton
//! form with the same rows and line boxes.
//!
//! These exist so a view never strings facts together with separators
//! ("AP 2,542 · Rank 63 · Commander"): every fact gets its own place, labelled. The
//! workspace's `cargo xtask tropes` check refuses separator characters in UI strings
//! and points here.

mod cell;
mod column;
mod list;
pub(crate) mod measure;
mod rows;
mod scroll;
mod table;
mod tiles;
mod visual;

#[cfg(test)]
mod tests;

pub use column::{
    Column, ColumnNeed, Inline, Segment, SortKey, SortValue, Total, ViewState, Width, fit_columns,
    parse_number, sort_order,
};
pub(crate) use column::{Prepared, compare};
pub use list::{ListRow, ListRowSkeleton, RowList, skeleton_list};
pub use rows::AlignedRows;
pub use scroll::{ListScroll, Reveal};
pub use table::{Table, TableEvent};
pub use tiles::{Shelf, Tile, TileGrid, TileSkeleton};
pub use visual::{heat, sparkline, stacked_bar, value_bar};

use super::TypeScale as _;
use crate::format::Formatted;
use crate::gpui::prelude::*;
use crate::gpui::{App, Div, HighlightStyle, SharedString, StyledText, Window, div};
use crate::theme::Palette;
use crate::{Tone, space, tokens};

/// A formatted value as text in its tone, its units (`%`, `€`, `g`) muted when the
/// value itself is not toned.
pub fn value_text(value: &Formatted, palette: &Palette) -> Div {
    let color = value.tone.text(palette);
    let text = StyledText::new(SharedString::from(value.text.clone()));
    let text = if value.tone == Tone::Normal && !value.units.is_empty() {
        let unit = HighlightStyle {
            color: Some(palette.role.muted),
            ..HighlightStyle::default()
        };
        text.with_highlights(value.units.iter().map(|range| (range.clone(), unit)))
    } else {
        text
    };
    div().text_color(color).child(text)
}

/// A small pill: a status ("Commander") or a count beside a heading.
pub fn badge(text: impl Into<SharedString>, cx: &App) -> Div {
    toned_badge(text, Tone::Muted, cx)
}

/// A [`badge`] in a tone: its tint behind its text colour ("Low" in warn), no
/// outline. It hugs its text (at most as wide as its parent, then cut with an
/// ellipsis) and is [`pill_height`] high at every density.
///
/// A line box centres the font's ascent and descent, which leaves capitals and
/// figures below its middle by [`cap_drop`] (a font metric, in ems). So the pill
/// lifts its own text by that much at its caption size, and sits that much lower
/// than the middle of the line it accompanies, at body size: its text's capitals
/// share the middle of the pill and the capitals of the text beside it, in a table
/// row, a pane's header or a section's header.
pub fn toned_badge(text: impl Into<SharedString>, tone: Tone, cx: &App) -> Div {
    let t = tokens(cx);
    let c = t.color;
    let drop = cap_drop(cx);
    let unit = t.metrics.unit;
    let caption = unit * (12. / 14.);
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .relative()
        .top(unit * drop)
        .h(pill_height(cx))
        .px(space::S8)
        // A bottom inset of twice the lift moves the centred text up by the lift.
        .pb(caption * (drop * 2.))
        .rounded_full()
        .bg(tone.tint(&c))
        .text_color(tone.text(&c))
        .type_caption()
        .medium()
        .debug_selector(|| "badge".into())
        .child(
            div()
                .debug_selector(|| "badge-text".into())
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text.into()),
        )
}

/// A pill's height at the density: its caption's line and 2 px above and below,
/// whole pixels.
pub fn pill_height(cx: &App) -> crate::gpui::Pixels {
    (tokens(cx).metrics.unit * (16. / 14.) + space::S4).round()
}

/// How far below the middle of its line box the interface face's capitals sit, in
/// ems: half of ascent less descent less cap height, from the font's own metrics
/// (GPUI centres ascent plus descent in the line).
pub fn cap_drop(cx: &App) -> f32 {
    let system = cx.text_system();
    let id = system.resolve_font(&crate::gpui::font(tokens(cx).font.ui));
    let size = crate::gpui::px(100.);
    let ascent = system.ascent(id, size);
    // Fonts give the descent below the baseline as a negative number.
    let descent = system.descent(id, size).abs();
    let cap = system.cap_height(id, size);
    f32::from(ascent - descent - cap) / 2. / 100.
}

/// A section's heading (the label role, in sentence case), with its count in a badge
/// rather than in the title: a control high ([`crate::metrics::Header::section`]),
/// so an action added after it (`.child(...)`, after a `flex_1` spacer) keeps its
/// height. Put it in a [`super::section`] for the space around it.
pub fn section_header(
    title: impl Into<SharedString>,
    count: Option<SharedString>,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(tokens(cx).metrics.header.section)
        .gap(space::S8)
        .child(
            div()
                .type_label()
                .debug_selector(|| "section-title".into())
                .child(title.into()),
        )
        .children(count.map(|count| badge(count, cx).debug_selector(|| "section-count".into())))
}

/// One labelled value for [`facts`]: plain text, or a [`Formatted`] value whose tone
/// it keeps (a due date that has passed, in the bad status's text colour).
#[derive(Clone, Debug)]
pub struct Fact {
    pub label: SharedString,
    pub value: Formatted,
}

impl Fact {
    pub fn new(label: impl Into<SharedString>, value: impl Into<Formatted>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

/// A row of facts, each its label (a caption, muted) above its value (tabular
/// figures, in the value's tone, its units muted); wraps when narrow.
pub fn facts(items: impl IntoIterator<Item = Fact>, cx: &App) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::S32)
        .gap_y(space::S8)
        .children(items.into_iter().map(|fact| {
            let label = fact.label.clone();
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .type_caption()
                        .text_color(c.muted_foreground)
                        .child(fact.label),
                )
                .child(
                    value_text(&fact.value, &c)
                        .debug_selector(move || format!("fact-{label}"))
                        .type_figure()
                        .medium(),
                )
        }))
}

/// A label and its value on one line, a table row high, the value right-aligned in
/// tabular figures; an optional detail (muted) sits before the value, for a second
/// number that belongs to it.
#[derive(IntoElement)]
pub struct DataRow {
    label: SharedString,
    value: SharedString,
    detail: Option<SharedString>,
}

impl DataRow {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl RenderOnce for DataRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let row = div()
            .flex()
            .flex_1()
            .items_baseline()
            .gap(space::S12)
            .type_body()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(c.muted_foreground)
                    .child(self.label),
            )
            .children(self.detail.map(|detail| {
                div()
                    .flex_none()
                    .type_caption()
                    .font_features(super::tabular_figures())
                    .text_color(c.muted_foreground)
                    .child(detail)
            }))
            .child(div().flex_none().type_figure().medium().child(self.value));
        // Centred in the row's height, the label and value keep a shared baseline.
        div()
            .flex()
            .items_center()
            .h(t.metrics.table_row)
            .child(row)
    }
}
