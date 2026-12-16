//! The date picker's month: a grid of days the kit draws itself, so its month and
//! weekday names come from the catalogue and its week starts on the locale's first day.

use chrono::{Datelike as _, Days, Local, Months, NaiveDate, Weekday};

use crate::format::Format;
use crate::gpui::prelude::*;
use crate::gpui::{
    Context, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, SharedString, Window, div,
};
use crate::icons::{Icon, IconSize};
use crate::keyboard::{FocusRing as _, focus_visible};
use crate::l10n::{Locale, kt};
use crate::parts::{Button, ButtonVariant, TypeScale as _, icon};
use crate::{radius, space, tokens};

/// What a [`MonthGrid`] tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonthGridEvent {
    /// A day was picked: clicked, or Enter or Space on it.
    Picked(NaiveDate),
}

/// A month of days to pick one from: the month and year over it with buttons to the
/// month before and after, the weekdays' short names, then the weeks. Today is
/// marked, the selected day is in the accent colour, days of the months around are
/// faint.
///
/// The keyboard: the arrows move a day or a week, Page Up and Page Down a month
/// (with Shift a year), Home and End to the start and end of the week, Enter or Space
/// picks. Esc is left to the popover holding it, which closes. The day under the
/// keyboard shows the kit's focus ring.
pub struct MonthGrid {
    focus: FocusHandle,
    /// The day the keyboard is on; its month is the one shown.
    cursor: NaiveDate,
    selected: Option<NaiveDate>,
    /// Today, fixed for tests; the local date otherwise.
    today: Option<NaiveDate>,
}

impl EventEmitter<MonthGridEvent> for MonthGrid {}

impl MonthGrid {
    /// A grid on today's month, nothing selected.
    pub fn new(cx: &mut Context<'_, Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            cursor: Local::now().date_naive(),
            selected: None,
            today: None,
        }
    }

    /// The grid's focus: what the popover moves focus into as it opens.
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Select `day` and show its month; `None` selects nothing and keeps the month.
    pub fn set_date(&mut self, day: Option<NaiveDate>, cx: &mut Context<'_, Self>) {
        self.selected = day;
        if let Some(day) = day {
            self.cursor = day;
        }
        cx.notify();
    }

    /// Fix "today", for tests and snapshots.
    pub fn set_today(&mut self, today: NaiveDate, cx: &mut Context<'_, Self>) {
        self.today = Some(today);
        cx.notify();
    }

    pub fn selected(&self) -> Option<NaiveDate> {
        self.selected
    }

    /// The day the keyboard is on.
    pub fn cursor(&self) -> NaiveDate {
        self.cursor
    }

    fn today(&self) -> NaiveDate {
        self.today.unwrap_or_else(|| Local::now().date_naive())
    }

    fn pick(&mut self, day: NaiveDate, cx: &mut Context<'_, Self>) {
        self.selected = Some(day);
        self.cursor = day;
        cx.emit(MonthGridEvent::Picked(day));
        cx.notify();
    }

    fn show_month(&mut self, months: i32, cx: &mut Context<'_, Self>) {
        self.cursor = add_months(self.cursor, months);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        let m = keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let key = keystroke.key.as_str();
        if matches!(key, "enter" | "space") {
            cx.stop_propagation();
            self.pick(self.cursor, cx);
            return;
        }
        let first = Locale::current(cx).first_weekday();
        if let Some(day) = moved(self.cursor, key, m.shift, first) {
            cx.stop_propagation();
            self.cursor = day;
            cx.notify();
        }
    }
}

/// Where a key moves the cursor from `day`, the week starting on `first`: the arrows a
/// day or a week, Page Up and Page Down a month (a year with `shift`), Home and End the
/// week's first and last day. `None` for another key.
pub fn moved(day: NaiveDate, key: &str, shift: bool, first: Weekday) -> Option<NaiveDate> {
    let into_week = days_into_week(day, first);
    Some(match key {
        "left" => day.pred_opt()?,
        "right" => day.succ_opt()?,
        "up" => day.checked_sub_days(Days::new(7))?,
        "down" => day.checked_add_days(Days::new(7))?,
        "pageup" => add_months(day, if shift { -12 } else { -1 }),
        "pagedown" => add_months(day, if shift { 12 } else { 1 }),
        "home" => day.checked_sub_days(Days::new(into_week))?,
        "end" => day.checked_add_days(Days::new(6 - into_week))?,
        _ => return None,
    })
}

/// The weeks shown for the month of `day`, each from `first`: from the week holding
/// the 1st to the week holding the last day, days of the months around included.
pub fn month_weeks(day: NaiveDate, first: Weekday) -> Vec<[NaiveDate; 7]> {
    let start = day.with_day(1).unwrap_or(day);
    let end = add_months(start, 1).pred_opt().unwrap_or(start);
    let mut week_start = start - Days::new(days_into_week(start, first));
    let mut weeks = Vec::new();
    while week_start <= end {
        let week: [NaiveDate; 7] = std::array::from_fn(|i| week_start + Days::new(i as u64));
        weeks.push(week);
        week_start = week_start + Days::new(7);
    }
    weeks
}

/// The weekdays from `first`, a week long.
pub fn week_days(first: Weekday) -> [Weekday; 7] {
    let mut day = first;
    std::array::from_fn(|_| {
        let this = day;
        day = day.succ();
        this
    })
}

fn days_into_week(day: NaiveDate, first: Weekday) -> u64 {
    u64::from((day.weekday().num_days_from_monday() + 7 - first.num_days_from_monday()) % 7)
}

/// `day` moved by whole months, the day of the month kept where the month has it
/// (31 January and a month is 28 or 29 February).
fn add_months(day: NaiveDate, months: i32) -> NaiveDate {
    let moved = if months >= 0 {
        day.checked_add_months(Months::new(months.unsigned_abs()))
    } else {
        day.checked_sub_months(Months::new(months.unsigned_abs()))
    };
    moved.unwrap_or(day)
}

impl Render for MonthGrid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let format = Format::of(cx);
        let first = format.locale.first_weekday();
        let today = self.today();
        let cursor = self.cursor;
        let shown_month = cursor.month();
        let ring = focus_visible(&self.focus, window, cx);
        let cell = t.metrics.control;

        let heading = format.month_heading(cursor.year(), shown_month).text;
        let step = |id: &'static str, glyph: Icon, label: String, months: i32| {
            let this = cx.entity().downgrade();
            Button::icon_only(id, icon(glyph).size(IconSize::Text))
                .variant(ButtonVariant::Ghost)
                .tooltip(label)
                .on_click(move |_, _, cx| {
                    this.update(cx, |grid, cx| grid.show_month(months, cx)).ok();
                })
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(space::S4)
            .h(cell)
            .child(step(
                "kit-month-previous",
                Icon::Previous,
                kt!(cx, "kit-calendar-previous-month"),
                -1,
            ))
            .child(
                div()
                    .flex_1()
                    .text_center()
                    .type_label()
                    .child(SharedString::from(heading)),
            )
            .child(step(
                "kit-month-next",
                Icon::Next,
                kt!(cx, "kit-calendar-next-month"),
                1,
            ));

        let weekdays = div().flex().children(week_days(first).map(|day| {
            div()
                .w(cell)
                .h(cell)
                .flex()
                .items_center()
                .justify_center()
                .type_caption()
                .text_color(role.muted)
                .child(format.weekday_narrow(day))
        }));

        let weeks = month_weeks(cursor, first).into_iter().map(|week| {
            div().flex().children(week.map(|day| {
                let selected = self.selected == Some(day);
                let in_month = day.month() == shown_month;
                let is_cursor = day == cursor;
                let text = if selected {
                    role.on_accent
                } else if !in_month {
                    role.faint
                } else if day == today {
                    role.accent
                } else {
                    role.text
                };
                let hover = role.hover;
                div()
                    .id(("kit-day", day.num_days_from_ce() as u32))
                    .relative()
                    .w(cell)
                    .h(cell)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::CONTROL)
                    .type_figure()
                    .text_color(text)
                    .cursor_pointer()
                    .when(selected, |el| el.bg(role.accent))
                    .when(!selected, move |el| el.hover(move |s| s.bg(hover)))
                    .when(day == today, |el| {
                        el.font_weight(crate::gpui::FontWeight::SEMIBOLD)
                            .border_1()
                            .border_color(role.accent)
                    })
                    .focus_ring(ring && is_cursor, radius::CONTROL, cx)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |grid, _, _, cx| grid.pick(day, cx)))
                    .child(day.day().to_string())
            }))
        });

        div()
            .id("kit-month-grid")
            .debug_selector(|| "kit-month-grid".into())
            .key_context("MonthGrid")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .flex()
            .flex_col()
            .gap(space::S2)
            .child(header)
            .child(weekdays)
            .children(weeks)
    }
}
