//! A list: one record per row, read top to bottom. One line (a title) or two (a title
//! over its detail), a leading icon or image, a value on the right.

use std::rc::Rc;

use chrono::{DateTime, Utc};

use super::super::states::{Problem, RowProblem, row_problem};
use super::super::{Handler, TypeScale as _, icon, skeleton_caption, skeleton_text};
use super::value_text;
use crate::format::Formatted;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ClickEvent, Div, ElementId, SharedString, Window, div, px};
use crate::icons::{Icon, IconSize};
use crate::{space, tokens};

/// The leading slot's size: an icon, an image or an avatar.
const LEADING: f32 = 24.;

/// One row of a list: a leading icon or image, the title, a muted detail line under
/// it, a value on the right (tabular figures) with an optional sub value under it, and
/// a chevron when the row opens something. Two lines high (the density's list row)
/// with a detail or sub value, a table row high without.
///
/// With [`ListRow::on_click`] the row is a tab stop, and Enter or Space clicks it.
/// [`ListRow::selected`] draws it in the accent tint, the look of the record shown in
/// a detail pane.
///
/// A row whose own data failed stays named like the others ([`ListRow::failed`]: the
/// cause in its detail line, the Failed icon and "Try again" where the value goes); a
/// row whose refresh failed keeps its value ([`ListRow::refresh_failed`]).
#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    leading: Option<AnyElement>,
    title: SharedString,
    detail: Option<SharedString>,
    value: Option<Formatted>,
    sub_value: Option<Formatted>,
    chevron: bool,
    selected: bool,
    on_click: Option<Handler<ClickEvent>>,
    problem: Option<RowProblem>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            leading: None,
            title: title.into(),
            detail: None,
            value: None,
            sub_value: None,
            chevron: false,
            selected: false,
            on_click: None,
            problem: None,
        }
    }

    /// The leading slot: an icon ([`crate::parts::icon`]), an image, an avatar; drawn in
    /// a 24 px square.
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    /// A second line under the title, muted.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The value on the right, in tabular figures and its tone.
    pub fn value(mut self, value: impl Into<Formatted>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// A second, smaller value under the value, muted unless it has a tone.
    pub fn sub_value(mut self, sub_value: impl Into<Formatted>) -> Self {
        self.sub_value = Some(sub_value.into());
        self
    }

    /// A chevron at the end: the row opens something.
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// This row's own data failed to load: the detail line gives the cause ("Could not
    /// load, the server did not answer") in the detail's own style, and the Failed icon
    /// and "Try again" take the value's place. A missing permission shows its
    /// instruction there instead, with no button.
    pub fn failed(
        mut self,
        problem: &Problem,
        on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.problem = Some(RowProblem::Failed(problem.clone(), Some(Rc::new(on_retry))));
        self
    }

    /// This row's refresh failed: the value stays, and the detail line says when it is
    /// from ("Could not refresh, from 14:20", or "Offline, from 14:20").
    pub fn refresh_failed(mut self, problem: &Problem, since: DateTime<Utc>) -> Self {
        self.problem = Some(RowProblem::RefreshFailed(problem.clone(), since));
        self
    }

    /// The row's shape while it loads: the same slots, with bars in the line boxes.
    pub fn skeleton(two_lines: bool, leading: bool) -> ListRowSkeleton {
        ListRowSkeleton { two_lines, leading }
    }
}

impl RenderOnce for ListRow {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let mut trailing = None;
        if let Some(problem) = self.problem.take() {
            let (line, element) = row_problem(problem, cx);
            self.detail = Some(line);
            if element.is_some() {
                self.value = None;
                self.sub_value = None;
                trailing = element;
            }
        }
        let two_lines = self.detail.is_some() || self.sub_value.is_some();
        let selected = self.selected;
        let hover = c.role.hover;
        let interactive = self.on_click.is_some();
        let label = self.title.clone();
        // Tests find a row's lines by its id: a failed row's must match the others'.
        let (title_id, detail_id) = (self.id.clone(), self.id.clone());
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(space::S12)
            .w_full()
            .h(if two_lines {
                t.metrics.list_row
            } else {
                t.metrics.table_row
            })
            .px(space::S12)
            .rounded(t.radius_control)
            .when(selected, |el| el.bg(c.role.accent_tint))
            .when(!selected && interactive, |el| {
                el.hover(move |s| s.bg(hover))
            })
            .when(interactive, |el| el.cursor_pointer().tab_index(0))
            .focus_visible(|s| s.border_1().border_color(c.role.focus))
            .role(crate::gpui::Role::ListItem)
            .aria_label(label)
            .aria_selected(selected)
            .when_some(self.on_click, |el, f| {
                el.on_click(move |event, window, cx| f(event, window, cx))
            })
            .children(self.leading.map(|leading| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(LEADING))
                    .text_color(c.role.muted)
                    .child(leading)
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .debug_selector(move || format!("list-row-title-{title_id}"))
                            .type_body()
                            .truncate()
                            .child(self.title),
                    )
                    .children(self.detail.map(|detail| {
                        div()
                            .debug_selector(move || format!("list-row-detail-{detail_id}"))
                            .type_caption()
                            .truncate()
                            .text_color(c.role.muted)
                            .child(detail)
                    })),
            )
            .when(self.value.is_some() || self.sub_value.is_some(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .items_end()
                        .children(self.value.map(|value| {
                            div().type_figure().medium().child(value_text(&value, &c))
                        }))
                        .children(self.sub_value.map(|mut sub| {
                            if sub.tone == crate::Tone::Normal {
                                sub.tone = crate::Tone::Muted;
                            }
                            div()
                                .type_caption()
                                .font_features(super::super::tabular_figures())
                                .child(value_text(&sub, &c))
                        })),
                )
            })
            .children(trailing)
            .when(self.chevron, |el| {
                el.child(icon(Icon::Open).size(IconSize::Text).color(c.role.faint))
            })
    }
}

/// [`ListRow::skeleton`].
#[derive(IntoElement)]
pub struct ListRowSkeleton {
    two_lines: bool,
    leading: bool,
}

impl RenderOnce for ListRowSkeleton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        div()
            .flex()
            .items_center()
            .gap(space::S12)
            .w_full()
            .h(if self.two_lines {
                t.metrics.list_row
            } else {
                t.metrics.table_row
            })
            .px(space::S12)
            .when(self.leading, |el| {
                el.child(super::super::skeleton(px(LEADING), px(LEADING)))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(skeleton_text(px(144.)))
                    .when(self.two_lines, |el| el.child(skeleton_caption(px(96.)))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(skeleton_text(px(56.)))
                    .when(self.two_lines, |el| el.child(skeleton_caption(px(40.)))),
            )
    }
}

/// The shape of `count` list rows while they load.
pub fn skeleton_list(count: usize, two_lines: bool, leading: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .children((0..count).map(move |_| ListRow::skeleton(two_lines, leading)))
}
