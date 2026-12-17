//! The table: many records, compared and sorted.

use std::ops::Range;
use std::rc::Rc;

use super::cell;
use super::column::{Column, RowFn, ViewState, Width, sort_order};
use super::measure::{CELL_PAD, Face, Keep, fit_width, text_width, widths};
use super::scroll::{ListScroll, Reveal};
use super::section_header;
use crate::format::Format;
use crate::gpui::component::button::{Button as MenuButton, ButtonVariants as _};
use crate::gpui::component::input::{Input, InputEvent, InputState};
use crate::gpui::component::menu::PopupMenuItem;
use crate::gpui::component::scroll::Scrollbar;
use crate::gpui::component::tooltip::Tooltip;
use crate::gpui::component::{Icon as ComponentIcon, Sizable as _};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, Context, DispatchPhase, Div, Entity, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, ListSizingBehavior, MouseButton, Pixels, ScrollEvent, SharedString,
    Stateful, Subscription, UniformListScrollHandle, Window, anchored, canvas, deferred, div, px,
    uniform_list,
};
use crate::icons::{Icon, IconSize, IconWeight};
use crate::keyboard::{ListKey, ListNav};
use crate::l10n::{Texts, kt};
use crate::parts::{TypeScale as _, empty_state, icon, tabular_figures};
use crate::{radius, space, tokens};

/// What a [`Table`] tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum TableEvent {
    /// The selected row changed (an index into the rows): show its details beside the
    /// table.
    Selected(Option<usize>),
    /// Enter on a row with no editable cell: open it.
    Activated(usize),
    /// A cell was edited and its row changed.
    Edited { row: usize, column: SharedString },
    /// The sort or the shown columns changed: store [`Table::view_state`] if the app
    /// keeps it.
    ViewChanged(ViewState),
}

/// One line of the body: a group's header or a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Group(usize),
    Row(usize),
}

pub(super) struct Editing {
    pub(super) row: usize,
    pub(super) column: usize,
    pub(super) input: Entity<InputState>,
    pub(super) error: Option<SharedString>,
    _blur: Subscription,
}

/// Where the editor goes after a commit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Stay,
    Next,
    Previous,
}

/// Many records, compared and sorted: a header that sorts (click; click again to
/// reverse; shift-click adds a secondary sort, numbered), rows grouped under counted
/// headers if asked, a totals row, a column chooser, and editable cells. Hold it in
/// an `Entity` and subscribe to [`TableEvent`].
///
/// - Columns drop by the table's width, lowest [`Column::priority`] first; the first
///   column stays. With [`Table::scroll_x`] nothing drops, the table scrolls sideways
///   (the tilt wheel, or shift and the wheel) and the first column is pinned.
/// - Height: the table takes its rows' height, so a table among other sections grows
///   and the page scrolls. Given less room (a fixed height, or as a page's main region
///   in a flex parent), the rows scroll under the header with a scrollbar, the totals
///   stay, and the wheel stays with the table. Rows are virtualised either way.
/// - Keyboard: the table is one Tab stop. Up, Down, Home, End, Page Up and Page Down
///   (a screen of rows) move the selection, typing a row's first letters (its first
///   column) jumps to it, Space selects; Enter or
///   F2 edits the row's first editable cell (or activates the row); in a cell, Enter
///   commits, Escape cancels, Tab and Shift-Tab commit and move on. Headers are tab
///   stops: Enter sorts, Shift-Enter adds to the sort.
/// - The selected row is drawn in the accent tint; its details belong in a pane beside
///   the table. [`Table::select`] scrolls the row into view, and keeps it there while
///   the table takes its size (a selection set before the table was first drawn, or
///   while its pane opens) until the user scrolls.
/// - Rows are one height: two lines when a shown column has a detail line with text in
///   any row (or draws a bar), one line otherwise.
/// - On a list page the table is the list, and its foot is the list's foot
///   ([`Table::set_foot`], [`crate::parts::ListFoot`]): the count and the refresh state
///   at the start of the totals row, before the first column with a total, or in a
///   row of their own without totals; at the table's bottom edge.
pub struct Table<R: 'static> {
    id: SharedString,
    columns: Rc<[Column<R>]>,
    pub(super) rows: Vec<R>,
    view: ViewState,
    group_by: Option<RowFn<R, SharedString>>,
    totals: bool,
    scroll_x: bool,
    loading: Option<usize>,
    empty: Option<(SharedString, SharedString)>,
    label: Option<SharedString>,
    /// The list's foot for the next draw ([`Table::set_foot`]).
    foot: Option<AnyElement>,
    pub(super) entries: Vec<Entry>,
    pub(super) groups: Vec<(SharedString, usize)>,
    selected: Option<usize>,
    pub(super) editing: Option<Editing>,
    pub(super) focus: FocusHandle,
    nav: ListNav,
    pub(super) scroll: UniformListScrollHandle,
    /// What brings a row into view: by key, held while the table settles.
    list_scroll: ListScroll,
    /// A row's key ([`Table::key_by`]); its index in the rows without one.
    key_by: Option<RowFn<R, SharedString>>,
    /// The entries' keys, in the order drawn (groups have keys of their own).
    entry_keys: Rc<[SharedString]>,
    pub(super) width: Pixels,
    /// The table's height as last drawn.
    pub(super) height: Pixels,
    pub(super) x_offset: Pixels,
    pub(super) max_x: Pixels,
    /// Measured widths of fitted columns, by column index; cleared when rows change.
    fitted: Vec<Option<Pixels>>,
    fitted_rem: Pixels,
    /// Whether a column's detail has text in any row, by column index; cleared with
    /// `fitted`.
    detailed: Vec<Option<bool>>,
}

impl<R: 'static> EventEmitter<TableEvent> for Table<R> {}

impl<R: 'static> Focusable for Table<R> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<R: 'static> Table<R> {
    pub fn new(
        id: impl Into<SharedString>,
        columns: Vec<Column<R>>,
        rows: Vec<R>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let columns: Rc<[Column<R>]> = columns.into();
        let mut table = Table {
            id: id.into(),
            fitted: vec![None; columns.len()],
            detailed: vec![None; columns.len()],
            columns,
            rows,
            view: ViewState::default(),
            group_by: None,
            totals: false,
            scroll_x: false,
            loading: None,
            empty: None,
            label: None,
            foot: None,
            entries: Vec::new(),
            groups: Vec::new(),
            selected: None,
            editing: None,
            // One Tab stop for the whole table.
            focus: cx.focus_handle().tab_stop(true),
            nav: ListNav::new(),
            scroll: UniformListScrollHandle::new(),
            list_scroll: ListScroll::new(),
            key_by: None,
            entry_keys: Rc::from(Vec::new()),
            width: px(0.),
            height: px(0.),
            x_offset: px(0.),
            max_x: px(0.),
            fitted_rem: px(0.),
        };
        table.scroll = table.list_scroll.handle();
        table.rebuild();
        table
    }

    /// Each row's key, the record's own (an id): [`Table::scroll_to`] and
    /// [`Table::select_key`] find rows by it, whatever the sort or filter. Without
    /// it, a row's key is its index in the rows.
    pub fn key_by(mut self, key: impl Fn(&R) -> SharedString + 'static) -> Self {
        self.key_by = Some(Rc::new(key));
        self.rebuild();
        self
    }

    /// Scroll through `scroll`, shared with whoever asks the table to scroll (a
    /// [`crate::parts::ListDetailState`]'s, so selecting there reveals the row here).
    pub fn scroll(mut self, scroll: ListScroll) -> Self {
        self.scroll = scroll.handle();
        self.list_scroll = scroll;
        self
    }

    /// The table's scroll ([`ListScroll`]): to ask it to reveal a row by key.
    pub fn list_scroll(&self) -> &ListScroll {
        &self.list_scroll
    }

    /// Bring the row `key` into view as `reveal` says (see [`ListScroll::scroll_to`]),
    /// without selecting it.
    pub fn scroll_to(&self, key: impl Into<SharedString>, reveal: Reveal) {
        self.list_scroll.scroll_to(key, reveal);
    }

    /// Select the row `key` ([`Table::key_by`]) and bring it into view as `reveal`
    /// says; nothing selected when no row has it.
    pub fn select_key(&mut self, key: &str, reveal: Reveal, cx: &mut Context<'_, Self>) {
        let row = (0..self.rows.len()).find(|&r| self.row_key(r).as_ref() == key);
        self.select(row, cx);
        if row.is_some() {
            self.list_scroll
                .scroll_to(SharedString::from(key.to_string()), reveal);
        }
    }

    /// Row `row`'s key.
    fn row_key(&self, row: usize) -> SharedString {
        match &self.key_by {
            Some(key) => key(&self.rows[row]),
            // l10n: literal (a key, never shown)
            None => SharedString::from(format!("\u{1}{row}")),
        }
    }

    /// The view the user left it in (sort, shown columns), as the app stored it.
    pub fn view_state(mut self, view: ViewState) -> Self {
        self.view = view;
        self.rebuild();
        self
    }

    /// Group the rows under headers with their counts, in the order each group first
    /// appears in the rows; the sort orders rows within a group.
    pub fn group_by(mut self, group: impl Fn(&R) -> SharedString + 'static) -> Self {
        self.group_by = Some(Rc::new(group));
        self.rebuild();
        self
    }

    /// A totals row under the rows, each column writing its own [`super::Total`].
    pub fn totals(mut self, totals: bool) -> Self {
        self.totals = totals;
        self
    }

    /// Scroll sideways instead of dropping columns; the first column is pinned.
    pub fn scroll_x(mut self, scroll_x: bool) -> Self {
        self.scroll_x = scroll_x;
        self
    }

    /// What an empty table says: a title naming what is missing and a sentence.
    pub fn empty(mut self, title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        self.empty = Some((title.into(), body.into()));
        self
    }

    /// The table's name for screen readers.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The list's foot ([`crate::parts::ListFoot`]: the count, the refresh state), for
    /// the next draw: give it in the render of the view that draws the table, every
    /// frame (it is drawn once, and nothing is redrawn for it). It takes the start of
    /// the totals row, the columns before the first with a total; without totals (or
    /// while loading, or empty) a row of its own. With a foot the table fills its
    /// parent's height, the foot on its bottom edge.
    pub fn set_foot(&mut self, foot: Option<AnyElement>) {
        self.foot = foot;
    }

    /// Show `count` skeleton rows under the real header while the rows load, or the
    /// rows again with `None`.
    pub fn set_loading(&mut self, count: Option<usize>, cx: &mut Context<'_, Self>) {
        self.loading = count;
        cx.notify();
    }

    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    /// Replace the rows. The selection is kept by index while it is in range.
    pub fn set_rows(&mut self, rows: Vec<R>, cx: &mut Context<'_, Self>) {
        self.rows = rows;
        self.editing = None;
        if self.selected.is_some_and(|i| i >= self.rows.len()) {
            self.selected = None;
            cx.emit(TableEvent::Selected(None));
        }
        self.fitted.iter_mut().for_each(|f| *f = None);
        self.detailed.iter_mut().for_each(|d| *d = None);
        self.rebuild();
        cx.notify();
    }

    /// Change rows in place.
    pub fn update_rows(&mut self, f: impl FnOnce(&mut Vec<R>), cx: &mut Context<'_, Self>) {
        let rows = std::mem::take(&mut self.rows);
        let mut rows = rows;
        f(&mut rows);
        self.set_rows(rows, cx);
    }

    pub fn current_view(&self) -> &ViewState {
        &self.view
    }

    pub fn set_view_state(&mut self, view: ViewState, cx: &mut Context<'_, Self>) {
        self.view = view;
        self.rebuild();
        cx.notify();
    }

    /// Replace the columns, keeping the rows, the view (by column key), the selection
    /// and the scroll: a view that built its columns' words rebuilds them when the
    /// locale changes ([`crate::l10n::observe`]).
    pub fn set_columns(&mut self, columns: Vec<Column<R>>, cx: &mut Context<'_, Self>) {
        let columns: Rc<[Column<R>]> = columns.into();
        self.fitted = vec![None; columns.len()];
        self.detailed = vec![None; columns.len()];
        self.columns = columns;
        self.editing = None;
        self.rebuild();
        cx.notify();
    }

    /// Group the rows by another reading (its words in another language, say).
    pub fn set_group_by(
        &mut self,
        group: impl Fn(&R) -> SharedString + 'static,
        cx: &mut Context<'_, Self>,
    ) {
        self.group_by = Some(Rc::new(group));
        self.rebuild();
        cx.notify();
    }

    /// Name the table again for screen readers.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<'_, Self>) {
        self.label = Some(label.into());
        cx.notify();
    }

    pub fn columns(&self) -> &[Column<R>] {
        &self.columns
    }

    /// The selected row, as an index into the rows.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_row(&self) -> Option<&R> {
        self.selected.and_then(|i| self.rows.get(i))
    }

    /// Select a row (an index into the rows) and scroll it into view, the least
    /// scroll that shows it ([`Reveal::Nearest`]). Before the table has its size, it
    /// scrolls once it does, and again while its size settles until the user scrolls.
    pub fn select(&mut self, row: Option<usize>, cx: &mut Context<'_, Self>) {
        let row = row.filter(|&i| i < self.rows.len());
        if self.selected != row {
            self.selected = row;
            cx.emit(TableEvent::Selected(row));
        }
        if let Some(row) = row {
            self.list_scroll
                .scroll_to(self.row_key(row), Reveal::Nearest);
        }
        cx.notify();
    }

    /// The app's write after an edit failed (the server refused it): open the editor of
    /// `row`'s cell in `column` (a key) again, holding what the user typed, with
    /// `message` under it, as a refused parse is shown. Put the row back first
    /// ([`Self::update_rows`]): the edit was already applied to it.
    pub fn reject_edit(
        &mut self,
        row: usize,
        column: &str,
        text: &str,
        message: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(column) = self.columns.iter().position(|c| c.key().as_ref() == column) else {
            return;
        };
        self.start_edit(row, column, window, cx);
        let Some(editing) = &mut self.editing else {
            return;
        };
        let text = text.to_string();
        editing.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.select_all(window, cx);
        });
        editing.error = Some(message.into());
        cx.notify();
    }

    /// The cell being edited, as (row, column key), and its error if it has one.
    pub fn editing(&self) -> Option<(usize, &SharedString, Option<&SharedString>)> {
        self.editing
            .as_ref()
            .map(|e| (e.row, self.columns[e.column].key(), e.error.as_ref()))
    }

    /// Indices of the columns shown, in order.
    pub fn visible_columns(&self) -> Vec<usize> {
        self.columns
            .iter()
            .enumerate()
            .filter(|(_, c)| self.view.is_visible(c))
            .map(|(i, _)| i)
            .collect()
    }

    fn rebuild(&mut self) {
        let order = sort_order(&self.rows, &self.columns, &self.view.sort);
        self.entries.clear();
        self.groups.clear();
        match &self.group_by {
            None => self.entries.extend(order.into_iter().map(Entry::Row)),
            Some(group) => {
                let names: Vec<SharedString> = self.rows.iter().map(|r| group(r)).collect();
                for name in &names {
                    if !self.groups.iter().any(|(n, _)| n == name) {
                        self.groups.push((name.clone(), 0));
                    }
                }
                for (g, (name, count)) in self.groups.iter_mut().enumerate() {
                    self.entries.push(Entry::Group(g));
                    for &row in &order {
                        if names[row] == *name {
                            self.entries.push(Entry::Row(row));
                            *count += 1;
                        }
                    }
                }
            }
        }
        let keys: Vec<SharedString> = self
            .entries
            .iter()
            .map(|e| match *e {
                Entry::Row(r) => self.row_key(r),
                // l10n: literal (a key, never shown)
                Entry::Group(g) => SharedString::from(format!("\u{2}{g}")),
            })
            .collect();
        self.entry_keys = keys.into();
    }

    pub(super) fn sort_click(&mut self, column: usize, add: bool, cx: &mut Context<'_, Self>) {
        let Some(key) = self.columns.get(column).map(|c| c.key().to_string()) else {
            return;
        };
        self.view.click_sort(&key, add);
        self.rebuild();
        cx.emit(TableEvent::ViewChanged(self.view.clone()));
        cx.notify();
    }

    fn toggle_column(&mut self, column: usize, cx: &mut Context<'_, Self>) {
        let columns = self.columns.clone();
        let Some(c) = columns.get(column) else {
            return;
        };
        let visible = self.view.is_visible(c);
        // The last column shown stays.
        if visible && self.visible_columns().len() <= 1 {
            return;
        }
        self.view.set_visible(c, !visible);
        cx.emit(TableEvent::ViewChanged(self.view.clone()));
        cx.notify();
    }

    fn reset_columns(&mut self, cx: &mut Context<'_, Self>) {
        self.view.reset_columns();
        cx.emit(TableEvent::ViewChanged(self.view.clone()));
        cx.notify();
    }

    /// The editable cells in display order, as (row, column) pairs.
    fn editable_cells(&self, shown: &[usize]) -> Vec<(usize, usize)> {
        let editable: Vec<usize> = shown
            .iter()
            .copied()
            .filter(|&c| self.columns[c].is_editable())
            .collect();
        self.entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(*r),
                Entry::Group(_) => None,
            })
            .flat_map(|r| editable.iter().map(move |&c| (r, c)))
            .collect()
    }

    fn start_edit(
        &mut self,
        row: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let format = Format::of(cx);
        let Some(text) = self
            .rows
            .get(row)
            .and_then(|r| self.columns.get(column)?.edit_text(r, &format))
        else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let blur = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Blur)
                    && this.editing.as_ref().is_some_and(|e| &e.input == input)
                    && !this.commit_edit(Then::Stay, window, cx)
                {
                    this.cancel_edit(window, cx);
                }
            },
        );
        if self.selected != Some(row) {
            self.selected = Some(row);
            cx.emit(TableEvent::Selected(Some(row)));
        }
        self.list_scroll
            .scroll_to(self.row_key(row), Reveal::Nearest);
        self.editing = Some(Editing {
            row,
            column,
            input,
            error: None,
            _blur: blur,
        });
        cx.notify();
    }

    /// Validate and store the edit; on an error keep the editor open with the message
    /// and return false.
    fn commit_edit(&mut self, then: Then, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let Some(editing) = &mut self.editing else {
            return true;
        };
        let text = editing.input.read(cx).value();
        let (row, column) = (editing.row, editing.column);
        let format = Format::of(cx);
        let columns = self.columns.clone();
        match columns[column].commit_edit(&mut self.rows[row], &text, &format) {
            Ok(()) => {
                self.editing = None;
                self.fitted[column] = None;
                self.detailed[column] = None;
                cx.emit(TableEvent::Edited {
                    row,
                    column: columns[column].key().clone(),
                });
                let shown = self.visible_columns();
                let cells = self.editable_cells(&shown);
                self.rebuild();
                let at = cells.iter().position(|&cell| cell == (row, column));
                let next = match (then, at) {
                    (Then::Next, Some(at)) => cells.get(at + 1).copied(),
                    (Then::Previous, Some(at)) => at.checked_sub(1).map(|i| cells[i]),
                    _ => None,
                };
                match next {
                    Some((r, c)) => self.start_edit(r, c, window, cx),
                    None => window.focus(&self.focus, cx),
                }
                cx.notify();
                true
            }
            Err(message) => {
                editing.error = Some(message);
                cx.notify();
                false
            }
        }
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editing.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editing.is_some() {
            return;
        }
        let keystroke = &event.keystroke;
        let plain = !keystroke.modifiers.modified();
        if plain && matches!(keystroke.key.as_str(), "enter" | "f2") {
            let Some(row) = self.selected else { return };
            let shown = self.visible_columns();
            match shown.into_iter().find(|&c| self.columns[c].is_editable()) {
                Some(column) => self.start_edit(row, column, window, cx),
                None => cx.emit(TableEvent::Activated(row)),
            }
            cx.stop_propagation();
            return;
        }
        // Moving is the kit's list keys over the rows in display order; the active row
        // is the selection. Typing finds a row by its first column's text.
        let rows = self.row_order();
        let at = self
            .selected
            .and_then(|s| rows.iter().position(|&r| r == s));
        self.nav.set_active(at);
        let format = Format::of(cx);
        let label_column = self.visible_columns().first().copied();
        let page = self.page_rows(cx);
        let columns = self.columns.clone();
        let key = self.nav.key(keystroke, rows.len(), page, |i| {
            label_column
                .and_then(|c| columns[c].text_of(&self.rows[rows[i]], &format))
                .map(|f| SharedString::from(f.text))
                .unwrap_or_default()
        });
        match key {
            Some(ListKey::Moved(i) | ListKey::Select(i) | ListKey::Open(i)) => {
                self.select(Some(rows[i]), cx);
                cx.stop_propagation();
            }
            None => {}
        }
    }

    /// The records in display order (group headers left out).
    fn row_order(&self) -> Vec<usize> {
        self.entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(*r),
                Entry::Group(_) => None,
            })
            .collect()
    }

    /// How many rows show at once: what Page Up and Page Down move.
    fn page_rows(&self, cx: &App) -> usize {
        let height = self.scroll.0.borrow().base_handle.bounds().size.height;
        let row = tokens(cx).metrics.table_row;
        if height > px(0.) && row > px(0.) {
            ((height / row).floor() as usize).saturating_sub(1).max(1)
        } else {
            10
        }
    }

    /// Sideways scrolling: the tilt wheel, or shift and the wheel. Runs before the
    /// rows' own scrolling (capture phase), so a sideways gesture never moves the rows
    /// or the page.
    fn scroll_sideways(&mut self, dx: Pixels, cx: &mut Context<'_, Self>) {
        let x = (self.x_offset - dx).clamp(px(0.), self.max_x);
        if x != self.x_offset {
            self.x_offset = x;
            cx.notify();
        }
    }

    /// After the rows scrolled: a table that scrolls its rows keeps the wheel, so the
    /// page around it does not scroll along. A table that shows all its rows lets the
    /// page scroll.
    fn on_wheel(&mut self, _: &ScrollEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        // The user scrolls: the selection no longer asks to stay in view.
        self.list_scroll.user_scrolled();
        if self.scroll.is_scrollable() {
            cx.stop_propagation();
        }
    }

    /// The widths of the shown columns at the table's current width.
    pub(super) fn layout(&mut self, window: &mut Window, cx: &mut App) -> Vec<(usize, Pixels)> {
        let rem = window.rem_size();
        if rem != self.fitted_rem {
            self.fitted.iter_mut().for_each(|f| *f = None);
            self.fitted_rem = rem;
        }
        let format = Format::of(cx);
        let shown = self.visible_columns();
        let fitted: Vec<Pixels> = shown
            .iter()
            .map(|&i| {
                let column = &self.columns[i];
                if column.width_rule() != Width::Fit {
                    return px(0.);
                }
                let totals = self.totals;
                *self.fitted[i].get_or_insert_with(|| {
                    let mut width = fit_width(column, &self.rows, true, &format, window, cx);
                    // The total is often the widest value of all.
                    if let Some(total) = totals
                        .then(|| column.total_of(&self.rows, &format))
                        .flatten()
                    {
                        // Drawn semibold, wider than the rows' regular figures.
                        let text = text_width(&total.text, Face::BodySemibold, window, cx);
                        let kind = column
                            .total_kind()
                            .filter(|k| *k != super::Total::Sum)
                            .map_or(px(0.), |k| {
                                text_width(&k.name(format.texts()), Face::Caption, window, cx)
                            });
                        width = width.max(text.max(kind).ceil() + px(1.) + CELL_PAD * 2.);
                    }
                    width
                })
            })
            .collect();
        let columns: Vec<&Column<R>> = shown.iter().map(|&i| &self.columns[i]).collect();
        let chooser = tokens(cx).metrics.control;
        let available = (self.width > px(0.)).then(|| self.width - chooser);
        let keep = if self.scroll_x {
            Keep::All
        } else {
            Keep::First
        };
        widths(&columns, &fitted, keep, available)
            .into_iter()
            .zip(shown)
            .filter_map(|(width, i)| width.map(|w| (i, w)))
            .collect()
    }

    /// A row's cells: the pinned first cell, then the rest in a band that scrolls
    /// sideways (when the table does), then a trailing slot the chooser's width.
    fn band(&self, cells: Vec<Div>, trailing: Option<AnyElement>, cx: &App) -> Div {
        let mut cells = cells.into_iter();
        let pinned = if self.scroll_x { cells.next() } else { None };
        let chooser = tokens(cx).metrics.control;
        div()
            .flex()
            .items_center()
            .size_full()
            .children(pinned.map(|cell| {
                // Once columns slide under it, the pinned column shows its edge.
                cell.when(self.x_offset > px(0.), |cell| {
                    cell.border_r_1()
                        .border_color(tokens(cx).color.role.divider)
                })
            }))
            .child(
                div().flex_1().min_w_0().h_full().overflow_hidden().child(
                    div()
                        .flex()
                        .items_center()
                        .h_full()
                        .ml(-self.x_offset)
                        .children(cells),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(chooser)
                    .h_full()
                    .children(trailing),
            )
    }

    fn header(
        &self,
        layout: &[(usize, Pixels)],
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let t = tokens(cx);
        let c = t.color;
        let several = self.view.sort.len() > 1;
        let texts = Texts::of(cx);
        let cells = layout
            .iter()
            .map(|&(i, width)| {
                let column = &self.columns[i];
                let sort = self.view.sort_of(column.key());
                let hint = sort_hint(column, sort, self.view.sort.len(), texts);
                let aria = match sort {
                    Some((_, descending)) => kt!(
                        texts,
                        "kit-table-header-sorted",
                        column = column.label(),
                        direction = direction(column, descending, texts)
                    ),
                    None => column.label().to_string(),
                };
                let sortable = column.is_sortable();
                let numeric = column.is_numeric();
                div()
                    .id(("th", i))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(space::S4)
                    .w(width)
                    .h_full()
                    .px(CELL_PAD)
                    .when(numeric, |el| el.justify_end())
                    .type_caption()
                    .medium()
                    .text_color(if sort.is_some() {
                        c.role.text
                    } else {
                        c.role.muted
                    })
                    .role(crate::gpui::Role::ColumnHeader)
                    .aria_label(SharedString::from(aria))
                    .when(sortable, |el| {
                        let hover = c.role.text;
                        el.cursor_pointer()
                            .tab_index(0)
                            .hover(move |s| s.text_color(hover))
                            .focus_visible(|s| s.bg(c.role.hover))
                            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                this.sort_click(i, event.modifiers().shift, cx);
                            }))
                            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                                let key = &event.keystroke;
                                if key.key == "enter" && key.modifiers.shift {
                                    cx.stop_propagation();
                                    this.sort_click(i, true, cx);
                                }
                            }))
                    })
                    .when_some(hint, |el, hint| {
                        el.tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                    })
                    .child(div().min_w_0().truncate().child(column.label().clone()))
                    .when_some(sort, |el, (position, descending)| {
                        el.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(space::S2)
                                .child(
                                    icon(if descending {
                                        Icon::SortDescending
                                    } else {
                                        Icon::SortAscending
                                    })
                                    .size(IconSize::Exact(px(12.)))
                                    .color(c.role.accent),
                                )
                                .when(several, |el| {
                                    el.child(
                                        div()
                                            .font_features(tabular_figures())
                                            .text_color(c.role.muted)
                                            .child((position + 1).to_string()),
                                    )
                                }),
                        )
                    })
            })
            .map(|el| div().child(el).h_full().flex_none())
            .collect();
        div()
            .flex_none()
            .h(t.metrics.table_row)
            .border_b_1()
            .border_color(c.role.divider)
            .child(self.band(cells, Some(self.chooser(cx).into_any_element()), cx))
    }

    /// The column chooser: a menu of the columns with checks, and Reset to default.
    fn chooser(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let table = cx.entity().downgrade();
        let id = SharedString::from(format!("{}-columns", self.id));
        let control = MenuButton::new(id.clone())
            .ghost()
            .xsmall()
            .icon(ComponentIcon::empty().path(Icon::Columns.path(IconWeight::Regular)))
            .tooltip(kt!(cx, "kit-table-columns"));
        // Placed by the kit's placement rule, as every menu from a control.
        let menu = crate::overlay::AnchoredMenu {
            id: id.into(),
            anchoring: None,
            control,
            fill: std::rc::Rc::new(move |menu, _, cx| {
                let Some(entity) = table.upgrade() else {
                    return menu;
                };
                let this = entity.read(cx);
                let first = this.visible_columns().first().copied();
                let items: Vec<PopupMenuItem> = this
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(i, column)| {
                        let table = table.clone();
                        PopupMenuItem::new(column.label().clone())
                            .checked(this.view.is_visible(column))
                            .disabled(Some(i) == first && this.visible_columns().len() <= 1)
                            .on_click(move |_, _, cx| {
                                table.update(cx, |t, cx| t.toggle_column(i, cx)).ok();
                            })
                    })
                    .collect();
                let is_default = this.view.columns_are_default();
                let reset = {
                    let table = table.clone();
                    PopupMenuItem::new(kt!(cx, "kit-table-reset-columns"))
                        .disabled(is_default)
                        .on_click(move |_, _, cx| {
                            table.update(cx, |t, cx| t.reset_columns(cx)).ok();
                        })
                };
                items
                    .into_iter()
                    .fold(menu.label(kt!(cx, "kit-table-columns")), |menu, item| {
                        menu.item(item)
                    })
                    .separator()
                    .item(reset)
            }),
        };
        div()
            .flex_none()
            .debug_selector(|| "kit-table-columns".into())
            .child(menu)
    }

    fn row(
        &self,
        row_ix: usize,
        layout: &[(usize, Pixels)],
        ranges: &[Option<(f64, f64)>],
        cx: &mut Context<'_, Self>,
    ) -> Stateful<Div> {
        let t = tokens(cx);
        let c = t.color;
        let format = Format::of(cx);
        let row = &self.rows[row_ix];
        let selected = self.selected == Some(row_ix);
        let cells = layout
            .iter()
            .zip(ranges)
            .map(|(&(i, width), range)| {
                let column = &self.columns[i];
                let frame = cell::frame(column, width);
                let editing = self
                    .editing
                    .as_ref()
                    .filter(|e| e.row == row_ix && e.column == i);
                let full = column
                    .text_of(row, &format)
                    .and_then(|f| f.full)
                    .map(SharedString::from);
                let body = match editing {
                    Some(editing) => self.editor(frame, editing, cx),
                    None => cell::fill(frame, column, row, &format, *range, cx),
                };
                let editable = column.is_editable();
                div()
                    .id(("cell", i))
                    .flex_none()
                    .h_full()
                    .child(body)
                    .when_some(full, |el, full| {
                        el.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.click_count() == 2 {
                            cx.stop_propagation();
                            if editable {
                                this.start_edit(row_ix, i, window, cx);
                            } else {
                                this.select(Some(row_ix), cx);
                                cx.emit(TableEvent::Activated(row_ix));
                            }
                        }
                    }))
                    .into_any_element()
            })
            .map(|el| div().h_full().flex_none().child(el))
            .collect();
        let hover = c.role.hover;
        div()
            .id(("row", row_ix))
            .w_full()
            .h_full()
            .border_b_1()
            .border_color(c.role.divider)
            .when(selected, |el| el.bg(c.role.accent_tint))
            .when(!selected, |el| el.hover(move |s| s.bg(hover)))
            .role(crate::gpui::Role::Row)
            .aria_selected(selected)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if this.editing.is_none() {
                    window.focus(&this.focus, cx);
                }
                this.select(Some(row_ix), cx);
            }))
            // A right click selects the row first, so a context menu around the table
            // acts on the row under the pointer (as Shift+F10 acts on the selected one).
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| {
                    if this.editing.is_none() {
                        window.focus(&this.focus, cx);
                        this.select(Some(row_ix), cx);
                    }
                }),
            )
            .child(self.band(cells, None, cx))
    }

    /// An open editor in a cell: the input in a ring, the error under it.
    fn editor(&self, frame: Div, editing: &Editing, cx: &mut Context<'_, Self>) -> Div {
        let c = tokens(cx).color;
        let ring = if editing.error.is_some() {
            c.role.bad.text
        } else {
            c.role.focus
        };
        frame.px(space::S2).child(
            div()
                .relative()
                .flex()
                .items_center()
                .w_full()
                .h(tokens(cx).metrics.control - space::S6)
                .px(space::S4)
                .rounded(radius::CONTROL)
                .border_1()
                .border_color(ring)
                .bg(c.background)
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let key = &event.keystroke;
                    let then = match key.key.as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.cancel_edit(window, cx);
                            return;
                        }
                        "enter" => Then::Stay,
                        "tab" if key.modifiers.shift => Then::Previous,
                        "tab" => Then::Next,
                        _ => return,
                    };
                    cx.stop_propagation();
                    window.prevent_default();
                    this.commit_edit(then, window, cx);
                }))
                .child(Input::new(&editing.input).appearance(false).w_full())
                .when_some(editing.error.clone(), |el, error| {
                    el.child(deferred(
                        anchored().child(
                            div()
                                .mt(tokens(cx).metrics.control - space::S4)
                                .px(space::S8)
                                .py(space::S4)
                                .rounded(radius::SURFACE)
                                .border_1()
                                .border_color(c.role.bad.text)
                                .bg(c.popover)
                                .text_color(c.role.bad.text)
                                .type_caption()
                                .child(error),
                        ),
                    ))
                }),
        )
    }

    fn group_row(&self, group: usize, cx: &App) -> Div {
        let c = tokens(cx).color;
        let (name, count) = &self.groups[group];
        let format = Format::of(cx);
        div()
            .flex()
            .items_end()
            .w_full()
            .h_full()
            .px(CELL_PAD)
            .pb(space::S4)
            .border_b_1()
            .border_color(c.role.divider)
            .child(section_header(
                name.clone(),
                Some(format.count(*count).into()),
                cx,
            ))
    }

    /// The list's foot alone in a row: a table without totals (or loading, or empty).
    fn foot_row(&self, foot: AnyElement, cx: &App) -> Div {
        let t = tokens(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(t.metrics.table_row)
            .px(CELL_PAD)
            .border_t_1()
            .border_color(t.color.role.border)
            .debug_selector(|| "table-foot".into())
            .child(div().flex().flex_1().min_w_0().items_center().child(foot))
    }

    fn totals_row(
        &self,
        layout: &[(usize, Pixels)],
        foot: Option<AnyElement>,
        cx: &App,
    ) -> Option<Div> {
        let t = tokens(cx);
        let c = t.color;
        let format = Format::of(cx);
        if !self.totals || self.loading.is_some() || self.rows.is_empty() {
            return foot.map(|foot| self.foot_row(foot, cx));
        }
        // The foot spans the columns before the first with a total (at least the
        // first, which otherwise says "Total").
        let lead = foot.map(|foot| {
            let span = layout
                .iter()
                .skip(1)
                .position(|&(i, _)| self.columns[i].total_kind().is_some())
                .map_or(layout.len(), |at| at + 1);
            let width = layout
                .iter()
                .take(span)
                .fold(px(0.), |sum, (_, w)| sum + *w);
            (span, width, foot)
        });
        let (span, lead) = match lead {
            Some((span, width, foot)) => (
                span,
                Some(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .w(width)
                        .h_full()
                        .min_w_0()
                        .px(CELL_PAD)
                        .overflow_hidden()
                        .debug_selector(|| "table-foot".into())
                        .child(foot),
                ),
            ),
            None => (0, None),
        };
        let named = layout.iter().any(
            |&(i, _)| matches!(self.columns[i].total_kind(), Some(k) if k != super::Total::Sum),
        );
        let cells = lead
            .into_iter()
            .chain(
                layout
                    .iter()
                    .enumerate()
                    .skip(span)
                    .map(|(n, &(i, width))| {
                        let column = &self.columns[i];
                        let frame = cell::frame(column, width);
                        if n == 0 {
                            return frame.child(div().type_label().child(kt!(format, "kit-total")));
                        }
                        match column.total_of(&self.rows, &format) {
                            Some(total) => frame
                                .child(cell::line(&total, true, cx).semibold())
                                .when_some(
                                    column.total_kind().filter(|k| *k != super::Total::Sum),
                                    |el, kind| {
                                        el.child(
                                            div()
                                                .type_caption()
                                                .text_color(c.role.muted)
                                                .child(kind.name(format.texts())),
                                        )
                                    },
                                ),
                            None => frame,
                        }
                    }),
            )
            .collect();
        Some(
            div()
                .flex_none()
                .h(if named {
                    t.metrics.list_row
                } else {
                    t.metrics.table_row
                })
                .border_t_1()
                .border_color(c.role.divider)
                .child(self.band(cells, None, cx)),
        )
    }

    /// The rows' one height: two lines when a shown column has a detail with text in
    /// any row, or draws a bar under its value. While the rows load, a column that may
    /// have a detail counts: the skeleton shows where it would go.
    pub(super) fn row_height(&mut self, layout: &[(usize, Pixels)], cx: &App) -> Pixels {
        let m = tokens(cx).metrics;
        let bar = layout
            .iter()
            .any(|&(i, _)| matches!(self.columns[i].inline(), super::Inline::Bar { .. }));
        let loading = self.loading.is_some();
        let detail = layout.iter().any(|&(i, _)| {
            if loading {
                self.columns[i].has_detail()
            } else {
                self.has_detail_text(i, cx)
            }
        });
        if bar || detail {
            m.list_row
        } else {
            m.table_row
        }
    }

    /// Whether column `i`'s detail has text in any row (every row, as all rows share
    /// one height).
    fn has_detail_text(&mut self, i: usize, cx: &App) -> bool {
        let column = &self.columns[i];
        if !column.has_detail() {
            return false;
        }
        let rows = &self.rows;
        *self.detailed[i].get_or_insert_with(|| {
            let format = Format::of(cx);
            rows.iter().any(|row| {
                column
                    .detail_of(row, &format)
                    .is_some_and(|detail| !detail.text.is_empty())
            })
        })
    }
}

/// How a column reads in a direction, for tooltips and screen readers.
fn direction<R>(column: &Column<R>, descending: bool, t: Texts) -> String {
    match (column.is_numeric(), descending) {
        (true, false) => kt!(t, "kit-sort-smallest-first"),
        (true, true) => kt!(t, "kit-sort-largest-first"),
        (false, false) => kt!(t, "kit-sort-a-to-z"),
        (false, true) => kt!(t, "kit-sort-z-to-a"),
    }
}

/// A label inside a sentence: lower case unless it starts with an acronym, in the
/// languages that write it so; German keeps its capitals.
fn in_sentence(label: &str, t: Texts) -> String {
    if t.locale().is("de") {
        return label.to_string();
    }
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if !second.is_uppercase() => {
            first.to_lowercase().chain(label.chars().skip(1)).collect()
        }
        _ => label.to_string(),
    }
}

/// The header's tooltip: the column's note, then how it sorts and what a click does.
fn sort_hint<R>(
    column: &Column<R>,
    sort: Option<(usize, bool)>,
    keys: usize,
    t: Texts,
) -> Option<SharedString> {
    let name = in_sentence(column.label(), t);
    let how = column.is_sortable().then(|| match sort {
        None => kt!(t, "kit-table-sort-hint", column = name),
        Some((position, descending)) => {
            let status = if keys > 1 {
                kt!(
                    t,
                    "kit-table-sorted-key",
                    column = name,
                    direction = direction(column, descending, t),
                    position = position + 1,
                    keys = keys
                )
            } else {
                kt!(
                    t,
                    "kit-table-sorted",
                    column = name,
                    direction = direction(column, descending, t)
                )
            };
            // What a click does, on a line of its own.
            let click = if descending {
                kt!(t, "kit-table-sort-ascending")
            } else {
                kt!(t, "kit-table-sort-descending")
            };
            format!("{status}\n{click}")
        }
    });
    match (column.note_text(), how) {
        (Some(note), Some(how)) => Some(format!("{note}\n{how}").into()),
        (Some(note), None) => Some(note.clone()),
        (None, Some(how)) => Some(how.into()),
        (None, None) => None,
    }
}

impl<R: 'static> Render for Table<R> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let layout = self.layout(window, cx);
        let row_height = self.row_height(&layout, cx);
        let ranges: Vec<Option<(f64, f64)>> = layout
            .iter()
            .map(|&(i, _)| cell::range_of(&self.columns[i], &self.rows))
            .collect();
        // Sideways room: the shown columns past the pinned one against the band.
        let content: Pixels = layout.iter().skip(1).fold(px(0.), |sum, (_, w)| sum + *w);
        let band = self.width - layout.first().map_or(px(0.), |(_, w)| *w) - t.metrics.control;
        self.max_x = if self.scroll_x {
            (content - band).max(px(0.))
        } else {
            px(0.)
        };
        self.x_offset = self.x_offset.min(self.max_x);

        // Keys first: a request finds its row, a refresh keeps the first row in view.
        self.list_scroll.sync(self.entry_keys.clone(), 1);
        let entity = cx.entity();
        let sideways = (self.scroll_x && self.max_x > px(0.)).then(|| cx.entity());
        let measure = canvas(
            move |bounds, _, cx| {
                let size = bounds.size;
                let table = entity.read(cx);
                if table.width != size.width || table.height != size.height {
                    entity.update(cx, |table, cx| {
                        table.width = size.width;
                        table.height = size.height;
                        // A row held in view is revealed again at the new size.
                        table.list_scroll.resized(size.height);
                        cx.notify();
                    });
                }
            },
            move |bounds, _, window, _| {
                let Some(entity) = sideways else { return };
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !bounds.contains(&event.position) {
                        return;
                    }
                    let delta = event.delta.pixel_delta(window.line_height());
                    let dx = if delta.x != px(0.) {
                        delta.x
                    } else if event.modifiers.shift {
                        delta.y
                    } else {
                        return;
                    };
                    entity.update(cx, |table, cx| table.scroll_sideways(dx, cx));
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .size_full();

        let header = self.header(&layout, window, cx);
        let body: AnyElement = if let Some(count) = self.loading {
            div()
                .flex()
                .flex_col()
                .children((0..count).map(|n| {
                    let cells = layout
                        .iter()
                        .map(|&(i, width)| {
                            let column = &self.columns[i];
                            cell::skeleton(cell::frame(column, width), column, width, n)
                        })
                        .collect();
                    div()
                        .h(row_height)
                        .border_b_1()
                        .border_color(c.role.divider)
                        .child(self.band(cells, None, cx))
                }))
                .into_any_element()
        } else if self.rows.is_empty() {
            let (title, body) = self.empty.clone().unwrap_or_else(|| {
                (
                    kt!(cx, "kit-table-empty-title").into(),
                    kt!(cx, "kit-table-empty-body").into(),
                )
            });
            empty_state(title, body, cx).into_any_element()
        } else {
            let layout = Rc::new(layout.clone());
            let ranges = Rc::new(ranges);
            let list = uniform_list(
                SharedString::from(format!("{}-rows", self.id)),
                self.entries.len(),
                cx.processor(move |this, range: Range<usize>, _window, cx| {
                    range
                        .map(|ix| match this.entries[ix] {
                            Entry::Group(g) => div()
                                .id(("group", g))
                                .h(row_height)
                                .child(this.group_row(g, cx))
                                .into_any_element(),
                            Entry::Row(r) => div()
                                .h(row_height)
                                .child(this.row(r, &layout, &ranges, cx))
                                .into_any_element(),
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .with_sizing_behavior(ListSizingBehavior::Infer)
            .track_scroll(&self.scroll)
            .flex_shrink(1.)
            .min_h_0();
            // A tilt of the wheel is sideways, never down the rows. (`UniformList` has
            // no `restrict_scroll_to_axis` builder in GPUI 0.3; the style field is the
            // same switch.)
            let mut list = list;
            list.interactivity().base_style.restrict_scroll_to_axis = Some(true);
            // The rows' scrollbar, over the chooser's empty column; it shows only when
            // the rows do not fit.
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_shrink(1.)
                .min_h_0()
                .child(list)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .w(Scrollbar::width())
                        .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
                )
                .into_any_element()
        };
        let foot = self.foot.take();
        let has_foot = foot.is_some();
        let totals = self.totals_row(&layout, foot, cx);
        let thumb = (self.scroll_x && self.max_x > px(0.)).then(|| {
            let visible = band / (band + self.max_x);
            let start = self.x_offset / (band + self.max_x);
            div()
                .absolute()
                .bottom_0()
                .left(layout.first().map_or(px(0.), |(_, w)| *w) + band * start)
                .w(band * visible)
                .h(space::S4)
                .rounded(radius::CONTROL)
                .bg(c.role.faint)
        });
        div()
            .id(self.id.clone())
            .key_context("Table")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_scroll(cx.listener(Self::on_wheel))
            .role(crate::gpui::Role::Table)
            .when_some(self.label.clone(), |el, label| el.aria_label(label))
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .max_h_full()
            .min_h_0()
            .overflow_hidden()
            .type_body()
            // With the list's foot, the table fills its parent and the foot sits on
            // its bottom edge.
            .when(has_foot, |el| el.h_full())
            .child(measure)
            .child(header)
            .child(body)
            .when(has_foot, |el| el.child(div().flex_1()))
            .children(totals)
            .children(thumb)
    }
}
