//! A list: one record per row, read top to bottom. One line (a title) or two (a title
//! over its detail), a leading icon or image, a value on the right.

use std::rc::Rc;

use chrono::{DateTime, Utc};

use super::super::states::{Problem, RowProblem, row_problem};
use super::super::{Handler, TypeScale as _, icon, skeleton_caption, skeleton_text};
use super::value_text;
use crate::format::Formatted;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, KeyDownEvent, SharedString, Window,
    div, px,
};
use crate::icons::{Icon, IconSize};
use crate::keyboard::{FocusRing as _, ListKey, ListNav, focus_visible, note_pointer, part_focus};
use crate::{space, tokens};

/// The leading slot's size: an icon, an image or an avatar.
const LEADING: f32 = 24.;

/// One row of a list: a leading icon or image, the title, a muted detail line under
/// it, a value on the right (tabular figures) with an optional sub value under it, and
/// a chevron when the row opens something. Two lines high (the density's list row)
/// with a detail or sub value, a table row high without.
///
/// With [`ListRow::on_click`] the row is a tab stop, and Enter or Space clicks it. In
/// a [`RowList`] the list is the one Tab stop and the row is not.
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
    /// Drawn by a [`RowList`]: not a tab stop of its own; `ring` is the list's.
    in_list: bool,
    ring: bool,
    stacked: bool,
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
            in_list: false,
            ring: false,
            stacked: false,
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

    /// Put the value under the title, at the end of the detail line, so the title
    /// has the row's whole width: for a narrow list (a dashboard shelf does this by
    /// itself) where a value on the right would cut the title short. Two lines high.
    pub fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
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
        let has_value = self.value.is_some() || self.sub_value.is_some();
        let stacked = self.stacked && has_value && trailing.is_none();
        let two_lines = self.detail.is_some() || self.sub_value.is_some() || stacked;
        let selected = self.selected;
        let hover = c.role.hover;
        let interactive = self.on_click.is_some();
        let label = self.title.clone();
        // Tests find a row's lines by its id: a failed row's must match the others'.
        let (title_id, detail_id, value_id) = (self.id.clone(), self.id.clone(), self.id.clone());
        // On its own, a clickable row is a tab stop with its own focus.
        let focus = (interactive && !self.in_list).then(|| part_focus(self.id.clone(), window, cx));
        let ring = match &focus {
            Some(focus) => focus_visible(focus, window, cx),
            None => self.ring,
        };
        div()
            .id(self.id)
            .relative()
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
            .when(interactive, |el| el.cursor_pointer())
            .when_some(focus, |el, focus| {
                el.track_focus(&focus).tab_index(0).on_mouse_down(
                    crate::gpui::MouseButton::Left,
                    |_, window, cx| {
                        note_pointer(window, cx);
                    },
                )
            })
            .focus_ring(ring, t.radius_control, cx)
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
            .child({
                let detail = self.detail.map(|detail| {
                    div()
                        .debug_selector(move || format!("list-row-detail-{detail_id}"))
                        .type_caption()
                        .truncate()
                        .text_color(c.role.muted)
                        .child(detail)
                });
                // Stacked, the value ends the second line: the title keeps the width.
                let second = if stacked {
                    let (value, sub) = (self.value.take(), self.sub_value.take());
                    Some(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(space::S8)
                            .min_w_0()
                            .child(div().flex_1().min_w_0().children(detail))
                            .children(value.map(|value| {
                                value_text(&value, &c)
                                    .debug_selector(move || format!("list-row-value-{value_id}"))
                                    .flex_none()
                                    .type_caption()
                                    .font_features(super::super::tabular_figures())
                                    .medium()
                            }))
                            .children(sub.map(|mut sub| {
                                if sub.tone == crate::Tone::Normal {
                                    sub.tone = crate::Tone::Muted;
                                }
                                value_text(&sub, &c)
                                    .flex_none()
                                    .type_caption()
                                    .font_features(super::super::tabular_figures())
                            }))
                            .into_any_element(),
                    )
                } else {
                    detail.map(IntoElement::into_any_element)
                };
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
                    .children(second)
            })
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

/// Where the keyboard is in a [`RowList`].
struct RowListKeys {
    focus: FocusHandle,
    nav: ListNav,
}

/// A list of [`ListRow`]s that is one Tab stop: Up and Down, Home and End, Page Up
/// and Page Down move the active row (ringed while the list has keyboard focus);
/// typing a row's first letters jumps to it; Space selects the active row and Enter
/// opens it. A click selects the row clicked. The rows' own click handlers are
/// replaced by the list's.
#[derive(IntoElement)]
pub struct RowList {
    id: ElementId,
    rows: Vec<ListRow>,
    selected: Option<usize>,
    page: usize,
    label: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_select: Option<Handler<usize>>,
    on_open: Option<Handler<usize>>,
}

impl RowList {
    pub fn new(id: impl Into<ElementId>, rows: Vec<ListRow>) -> Self {
        Self {
            id: id.into(),
            rows,
            selected: None,
            page: 10,
            label: None,
            focus: None,
            on_select: None,
            on_open: None,
        }
    }

    /// The selected row (drawn in the accent tint); the active row starts there.
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    /// How many rows Page Up and Page Down move (10 by default).
    pub fn page(mut self, rows: usize) -> Self {
        self.page = rows;
        self
    }

    /// What the list holds, for assistive technology ("Orders").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Give the list this focus handle (to focus it from elsewhere); it is made a Tab
    /// stop.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone().tab_stop(true));
        self
    }

    /// Space on the active row, or a click on a row: select it.
    pub fn on_select(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Enter on the active row: open it.
    pub fn on_open(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RowList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let keys = window.use_keyed_state(self.id.clone(), cx, |_, cx| RowListKeys {
            focus: cx.focus_handle().tab_stop(true),
            nav: ListNav::new(),
        });
        let focus = self
            .focus
            .clone()
            .unwrap_or_else(|| keys.read(cx).focus.clone());
        let count = self.rows.len();
        let focused = focus.is_focused(window);
        let selected = self.selected;
        keys.update(cx, |k, _| {
            k.nav.clamp(count);
            // Away from the list, the active row follows the selection.
            if !focused || k.nav.active().is_none() {
                k.nav.set_active(selected.filter(|&s| s < count));
            }
        });
        let ring = focus_visible(&focus, window, cx);
        let active = keys.read(cx).nav.active();
        let labels: Rc<Vec<SharedString>> =
            Rc::new(self.rows.iter().map(|r| r.title.clone()).collect());
        let page = self.page;
        let on_key = {
            let keys = keys.clone();
            let on_select = self.on_select.clone();
            let on_open = self.on_open.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let labels = labels.clone();
                let key = keys.update(cx, |k, cx| {
                    let key = k
                        .nav
                        .key(&event.keystroke, count, page, |i| labels[i].clone());
                    if key.is_some() {
                        cx.notify();
                    }
                    key
                });
                let Some(key) = key else { return };
                cx.stop_propagation();
                match key {
                    ListKey::Moved(_) => {}
                    ListKey::Select(row) => {
                        if let Some(f) = &on_select {
                            f(&row, window, cx);
                        }
                    }
                    ListKey::Open(row) => {
                        if let Some(f) = &on_open {
                            f(&row, window, cx);
                        }
                    }
                }
            }
        };
        let rows = self.rows.into_iter().enumerate().map(|(ix, mut row)| {
            let keys = keys.clone();
            let on_select = self.on_select.clone();
            row.in_list = true;
            row.ring = ring && active == Some(ix);
            row.selected = row.selected || selected == Some(ix);
            row.on_click = Some(Rc::new(
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    keys.update(cx, |k, cx| {
                        k.nav.set_active(Some(ix));
                        cx.notify();
                    });
                    note_pointer(window, cx);
                    if let Some(f) = &on_select {
                        f(&ix, window, cx);
                    }
                },
            ));
            row
        });
        div()
            .id(self.id)
            .track_focus(&focus)
            .tab_index(0)
            .on_key_down(on_key)
            .role(crate::gpui::Role::List)
            .when_some(self.label, |el, label| el.aria_label(label))
            .flex()
            .flex_col()
            .w_full()
            .children(rows)
    }
}
