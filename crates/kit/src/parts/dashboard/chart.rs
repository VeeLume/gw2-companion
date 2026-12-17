//! Charts over time for a widget: bars per period, or a line through the values, on
//! gpui-component's charts in the kit's colours.

use std::rc::Rc;
use std::sync::Arc;

use crate::format::Formatted;
use crate::gpui::component::chart::{BarChart, LineChart};
use crate::gpui::component::plot::label::{TEXT_SIZE, measure_text_width};
use crate::gpui::prelude::*;
use crate::gpui::{App, Corners, Div, ElementId, SharedString, Window, canvas, div, px, relative};
use crate::parts::{EmptyState, skeleton};
use crate::{radius, space, tokens};

/// One period of a [`TimeChart`]: its word on the axis ("Dec"), its full name for the
/// tooltip ("Dec 2026"), the value, and the value as text exactly (`Format::money`).
#[derive(Clone, Debug, PartialEq)]
pub struct ChartPoint {
    pub label: SharedString,
    pub period: SharedString,
    pub value: f64,
    pub exact: Formatted,
}

impl ChartPoint {
    pub fn new(label: impl Into<SharedString>, value: f64, exact: impl Into<Formatted>) -> Self {
        let label = label.into();
        Self {
            period: label.clone(),
            label,
            value,
            exact: exact.into(),
        }
    }

    /// The period's full name in the tooltip, where the axis shortens it.
    pub fn period(mut self, period: impl Into<SharedString>) -> Self {
        self.period = period.into();
        self
    }
}

/// How a [`TimeChart`] draws its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    /// A bar per period: amounts per period (revenue by month).
    Bars,
    /// A line through the values: a level over time (stock value).
    Line,
}

type Tick = Rc<dyn Fn(f64) -> SharedString>;

/// A chart of one series over time, filling the widget's body: periods along the
/// bottom in words (as many as fit, evenly spaced, the latest among them where the
/// spacing allows), the values up the side as the app formats them, and a tooltip with
/// the exact value of the period under the pointer. Marks are the one data colour
/// (`Tone::Normal`, the accent, solved for a mark's 3:1 on the surfaces), as an inline
/// sparkline draws its line; the axis, ticks and grid are the divider and muted text.
#[derive(IntoElement)]
pub struct TimeChart {
    id: ElementId,
    kind: ChartKind,
    name: SharedString,
    points: Vec<ChartPoint>,
    tick: Option<Tick>,
    empty: Option<EmptyState>,
}

impl TimeChart {
    /// Bars per period. `name` names the series in the tooltip ("Revenue").
    pub fn bars(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        points: impl IntoIterator<Item = ChartPoint>,
    ) -> Self {
        Self::new(id, ChartKind::Bars, name, points)
    }

    /// A line through the values.
    pub fn line(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        points: impl IntoIterator<Item = ChartPoint>,
    ) -> Self {
        Self::new(id, ChartKind::Line, name, points)
    }

    fn new(
        id: impl Into<ElementId>,
        kind: ChartKind,
        name: impl Into<SharedString>,
        points: impl IntoIterator<Item = ChartPoint>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            points: points.into_iter().collect(),
            tick: None,
            empty: None,
        }
    }

    /// The value axis, each tick's value as text (`Format::compact`, say); without
    /// it the chart has no value axis.
    pub fn axis(mut self, tick: impl Fn(f64) -> SharedString + 'static) -> Self {
        self.tick = Some(Rc::new(tick));
        self
    }

    /// What it says without any periods.
    pub fn empty(mut self, empty: EmptyState) -> Self {
        self.empty = Some(empty.compact());
        self
    }

    /// The chart's shape while it loads: bars of a few heights over the axis's room.
    pub fn skeleton() -> Div {
        const HEIGHTS: [f32; 8] = [0.45, 0.6, 0.5, 0.75, 0.65, 0.85, 0.7, 0.9];
        div()
            .flex()
            .items_end()
            .gap(space::S8)
            .size_full()
            .pl(space::S32)
            .pb(space::S16)
            .children(HEIGHTS.iter().map(|&h| {
                skeleton(px(0.), px(0.))
                    .flex_1()
                    .max_w(px(24.))
                    .h(relative(h))
            }))
    }
}

/// Which bars to label when only `fit` labels fit: every `stride`-th, counted so the
/// latest bar is labelled (a stride that divides the count, where one does).
pub(crate) fn bar_stride(count: usize, fit: usize) -> usize {
    let least = count.div_ceil(fit.max(1)).max(1);
    (least..=count)
        .find(|k| count.is_multiple_of(*k) && count / k >= 2)
        .unwrap_or(least)
}

/// How many points of a line to label when only `fit` labels fit: evenly spaced,
/// the first and the latest among them (2 at least).
pub(crate) fn line_ticks(count: usize, fit: usize) -> usize {
    let intervals = count.saturating_sub(1).max(1);
    (2..=fit.min(count).max(2))
        .rev()
        .find(|n| intervals.is_multiple_of(n - 1))
        .unwrap_or(2)
}

/// A value axis from zero for values up to `max`: the top and how many equal steps
/// reach it, each a round number (1, 2, 2.5 or 5 times a power of ten), two to four
/// of them, the top as near `max` as they allow.
pub(crate) fn nice_top(max: f64) -> (f64, usize) {
    if max <= 0. || !max.is_finite() {
        return (1., 3);
    }
    let nice = |raw: f64| {
        let power = 10f64.powf(raw.log10().floor());
        [1., 2., 2.5, 5., 10.]
            .into_iter()
            .map(|m| m * power)
            .find(|step| *step >= raw * (1. - 1e-9))
            .unwrap_or(10. * power)
    };
    (2..=4usize)
        .map(|intervals| (nice(max / intervals as f64) * intervals as f64, intervals))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((max, 3))
}

impl From<TimeChart> for super::WidgetContent {
    fn from(chart: TimeChart) -> Self {
        super::WidgetContent::new(chart)
    }
}

impl RenderOnce for TimeChart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.points.is_empty() {
            return div()
                .flex()
                .flex_col()
                .size_full()
                .justify_center()
                .children(self.empty)
                .into_any_element();
        }
        // The one data colour, as the sparkline and the value bars draw a series.
        let mark = crate::Tone::Normal.solid(&tokens(cx).color);
        let count = self.points.len();
        // How many period labels fit the width the chart had last frame.
        let width_state = window.use_keyed_state(
            ElementId::NamedChild(Arc::new(self.id.clone()), "width".into()),
            cx,
            |_, _| px(0.),
        );
        let width = *width_state.read(cx);
        let label = self
            .points
            .iter()
            .map(|p| measure_text_width(&p.label, px(TEXT_SIZE), window))
            .fold(0., f32::max);
        // Less the value axis's gutter, a gap between labels.
        let fit = if width > px(0.) {
            (((f32::from(width) - 32.) / (label + 6.)).floor() as usize).max(2)
        } else {
            count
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
        let name = self.name;
        let tick = self.tick;
        let chart = match self.kind {
            ChartKind::Bars => {
                let mut chart = BarChart::new(self.points)
                    .id(self.id)
                    .band(|p: &ChartPoint| p.label.clone())
                    .value(|p: &ChartPoint| p.value)
                    .fill(move |_, _, _, _| mark)
                    .corner_radii(Corners {
                        top_left: radius::CONTROL,
                        top_right: radius::CONTROL,
                        bottom_left: px(0.),
                        bottom_right: px(0.),
                    })
                    .name(name.clone())
                    .accessibility_label(name)
                    .tooltip_title(|p: &ChartPoint| p.period.clone())
                    .tooltip_value(|p: &ChartPoint, _| p.exact.text.clone().into())
                    .value_tick_count(4)
                    .min_length(2.)
                    .appear(false);
                if let Some(tick) = tick {
                    chart = chart.value_axis(true).value_tick_format(move |v| tick(v));
                }
                if count > fit {
                    chart = chart.tick_margin(bar_stride(count, fit));
                }
                chart.into_any_element()
            }
            ChartKind::Line => {
                let (top, intervals) = nice_top(
                    self.points
                        .iter()
                        .map(|p| p.value)
                        .filter(|v| v.is_finite())
                        .fold(0., f64::max),
                );
                let mut chart = LineChart::new(self.points)
                    .id(self.id)
                    .x(|p: &ChartPoint| p.label.clone())
                    .y(|p: &ChartPoint| p.value)
                    .stroke(mark)
                    .linear()
                    .name(name.clone())
                    .accessibility_label(name)
                    .tooltip_title(|p: &ChartPoint| p.period.clone())
                    .tooltip_value(|p: &ChartPoint, _| p.exact.text.clone().into())
                    .y_domain(0., top)
                    .y_padding(0., 0.)
                    .y_tick_count(intervals + 1)
                    .appear(false);
                if count > fit {
                    chart = chart.x_tick_count(line_ticks(count, fit));
                }
                if let Some(tick) = tick {
                    chart = chart.y_axis(true).y_tick_format(move |v| tick(v));
                }
                chart.into_any_element()
            }
        };
        // The chart fills what it is given: an absolute box gives it a definite size.
        div()
            .relative()
            .flex_1()
            .size_full()
            .min_h_0()
            .child(measure)
            .child(div().absolute().top_0().left_0().size_full().child(chart))
            .into_any_element()
    }
}
