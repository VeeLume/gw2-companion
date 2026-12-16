//! The bell and the center it opens.

use std::rc::Rc;

use chrono::{Local, NaiveDate};

use super::{ActivityInfo, Entry, NotificationId, NotifyState, Phase, log};
use crate::format::{Format, Formatted};
use crate::gpui::component::Sizable as _;
use crate::gpui::component::popover::Popover;
use crate::gpui::component::progress::Progress;
use crate::gpui::component::{Selectable, WindowExt as _};
use crate::gpui::prelude::*;
use crate::gpui::{
    Anchor, AnyElement, App, Div, ElementId, FocusHandle, Focusable as _, MouseButton, Pixels,
    SharedString, Window, div, px,
};
use crate::icons::{Icon, IconSize};
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer, part_focus};
use crate::l10n::kt;
use crate::overlay::OverlayKind;
use crate::parts::{
    Button, ButtonVariant, EmptyState, TypeScale as _, badge, icon, spinner, tabular_figures,
};
use crate::{space, tokens};

/// How wide the center is.
pub const CENTER_WIDTH: Pixels = px(360.);
/// How tall its list grows before it scrolls, at most: less in a short window.
const LIST_HEIGHT: Pixels = px(640.);
/// What a window keeps free beside the list: the title bar, the center's header, a margin.
const LIST_MARGIN: Pixels = px(160.);
/// The bottom sheet's height on a phone's width.
const SHEET_HEIGHT: Pixels = px(480.);

type Step = Rc<dyn Fn(&mut Window, &mut App)>;

/// The way into the notifications: a bell for the title bar, before the window
/// controls ([`crate::parts::TitleBar::bell`]).
///
/// It shows how many entries are unread (99+ past 99) and turns a ring while any
/// activity runs; its tooltip says both. Pressing it (or Enter and Space on it, a Tab
/// stop with the focus ring) opens the center below it, 360 px wide: "Now" above
/// "Earlier", unread rows marked with a dot, Clear all. Opening marks everything read; Esc closes
/// it and focus returns to the bell. On a phone's width the center opens as a bottom
/// sheet.
#[derive(IntoElement)]
pub struct Bell {
    id: ElementId,
    focus: Option<FocusHandle>,
    showing: Option<(usize, bool)>,
}

impl Default for Bell {
    fn default() -> Self {
        Self::new()
    }
}

impl Bell {
    pub fn new() -> Self {
        Self {
            id: "kit-notify-bell".into(),
            focus: None,
            showing: None,
        }
    }

    /// Another id, for more than one bell in a window (a gallery).
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Track this focus handle, to focus the bell from elsewhere.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone().tab_stop(true));
        self
    }

    /// Draw it in a state of its own instead of the session's, opening nothing: for a
    /// gallery or a screenshot.
    pub fn showing(mut self, unread: usize, busy: bool) -> Self {
        self.showing = Some((unread, busy));
        self
    }
}

/// The bell's tooltip: what is unread and what runs, a sentence each.
fn bell_tooltip(unread: usize, running: usize, cx: &App) -> SharedString {
    let mut lines = Vec::new();
    if unread > 0 {
        lines.push(kt!(cx, "kit-notify-bell-unread", count = unread));
    }
    if running > 0 {
        lines.push(kt!(cx, "kit-notify-bell-running", count = running));
    }
    if lines.is_empty() {
        kt!(cx, "kit-notify-title").into()
    } else {
        lines.join("\n").into()
    }
}

/// The unread count as the bell's badge shows it.
pub(crate) fn badge_text(unread: usize) -> Option<String> {
    match unread {
        0 => None,
        // l10n: literal (a count's cap, as every badge writes it)
        100.. => Some("99+".to_owned()),
        n => Some(n.to_string()),
    }
}

impl RenderOnce for Bell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let live = self.showing.is_none();
        let (unread, running) = match self.showing {
            Some((unread, busy)) => (unread, usize::from(busy)),
            None => (super::unread(cx), super::activities(cx).len()),
        };
        let trigger = BellButton {
            id: self.id.clone(),
            focus: self.focus,
            live,
            unread,
            busy: running > 0,
            tooltip: bell_tooltip(unread, running, cx),
            selected: false,
            on_click: None,
        };
        if !live {
            return trigger.into_any_element();
        }
        if crate::overlay::as_bottom_sheet(window) {
            return BellButton {
                on_click: Some(Rc::new(|window, cx| {
                    super::center_opened(window, cx);
                    let close: Step = Rc::new(|window, cx| {
                        if window.has_active_sheet(cx) {
                            window.close_sheet(cx);
                        }
                    });
                    crate::overlay::open_bottom_sheet(
                        OverlayKind::Popover,
                        SHEET_HEIGHT,
                        true,
                        move |window, cx| center(close.clone(), None, window, cx),
                        window,
                        cx,
                    );
                })),
                ..trigger
            }
            .into_any_element();
        }
        let key = ElementId::Name(format!("kit-notify-center-{:?}", self.id).into());

        let release_key = key.clone();
        let anchoring = crate::overlay::placement::Anchoring::of(&key, window, cx);
        let placement = anchoring.placement(window, cx);
        let widest = anchoring.widest(window);
        let trigger = crate::overlay::placement::Measured {
            control: trigger,
            anchoring: anchoring.clone(),
        };
        // By the placement rule: in the window's end corner, where the bell is, the
        // start edge has no room, so it lines up with the bell's end edge.
        crate::overlay::placement::bare(Popover::new(key.clone()))
            .anchor(placement.map_or(Anchor::TopRight, crate::overlay::Placement::anchor))
            .offset(crate::overlay::POPOVER_GAP)
            .trigger(trigger)
            .when(placement.is_none(), |p| p.opacity(0.))
            .on_open_change(move |open, window, cx| {
                if *open {
                    super::center_opened(window, cx);
                } else {
                    super::center_closed(cx);
                    crate::overlay::release(&release_key, window, cx);
                }
            })
            .content(move |state, window, cx| {
                let home = state.focus_handle(cx);
                let popover = cx.entity().downgrade();
                let close: Step = Rc::new(move |window, cx| {
                    if let Some(popover) = popover.upgrade() {
                        popover.update(cx, |state, cx| state.dismiss(window, cx));
                    }
                });
                crate::overlay::claim(
                    OverlayKind::Popover,
                    key.clone(),
                    {
                        let close = close.clone();
                        move |window, cx| close(window, cx)
                    },
                    window,
                    cx,
                );
                crate::overlay::placement::surface(cx)
                    .debug_selector(|| "kit-center-surface".into())
                    .relative()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .w(CENTER_WIDTH)
                    .when_some(widest, |d, widest| d.max_w(widest))
                    .when_some(placement, |d, placement| d.max_h(placement.room))
                    .child(anchoring.popup_probe())
                    .child(center(close, Some(home), window, cx))
            })
            .into_any_element()
    }
}

/// The bell's button: the title bar's chrome-button shape with a count and a ring.
#[derive(IntoElement)]
struct BellButton {
    id: ElementId,
    focus: Option<FocusHandle>,
    live: bool,
    unread: usize,
    busy: bool,
    tooltip: SharedString,
    selected: bool,
    on_click: Option<Step>,
}

impl Selectable for BellButton {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for BellButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let focus = self.live.then(|| {
            self.focus
                .unwrap_or_else(|| part_focus(self.id.clone(), window, cx))
        });
        let ring = focus
            .as_ref()
            .is_some_and(|focus| focus_visible(focus, window, cx));
        let tooltip = self.tooltip;
        let count = badge_text(self.unread);
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(t.metrics.control)
            .rounded(t.radius_control)
            .text_color(r.text)
            // No `occlude` here: it would hide the press from the popover around the
            // button, which opens the center. The title bar's slot blocks its drag area.
            .when(self.selected, |el| el.bg(r.hover))
            .when(self.live, |el| {
                el.cursor_pointer().hover(move |s| s.bg(r.hover))
            })
            .when_some(focus, |el, focus| {
                el.track_focus(&focus).tab_index(0).on_mouse_down(
                    MouseButton::Left,
                    |_, window, cx| {
                        window.prevent_default();
                        note_pointer(window, cx);
                    },
                )
            })
            .when_some(self.on_click, |el, f| {
                el.on_click(move |_, window, cx| f(window, cx))
            })
            .tooltip(move |window, cx| {
                crate::keyboard::tooltip_for(tooltip.clone(), None, window, cx)
            })
            .focus_ring(ring, t.radius_control, cx)
            .child(icon(Icon::Notifications).size(IconSize::Control))
            .when(self.busy, |el| {
                el.child(
                    div()
                        .absolute()
                        .right(px(1.))
                        .bottom(px(1.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(12.))
                        .rounded_full()
                        .bg(r.ground)
                        .child(spinner().size(px(10.)).color(r.accent)),
                )
            })
            .children(count.map(|count| {
                div()
                    .absolute()
                    .top(px(0.))
                    .right(px(0.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(16.))
                    .min_w(px(16.))
                    .px(space::S4)
                    .rounded_full()
                    .bg(r.accent)
                    .text_color(r.on_accent)
                    .type_caption()
                    .line_height(px(16.))
                    .semibold()
                    .font_features(tabular_figures())
                    .child(count)
            }))
    }
}

/// The center: its header, then "Now" above "Earlier", or the empty state. `home` is
/// where focus goes when the control it was on goes away (the popover's own focus, so
/// Esc still closes it).
fn center(close: Step, home: Option<FocusHandle>, window: &mut Window, cx: &mut App) -> AnyElement {
    let t = tokens(cx);
    let role = t.color.role;
    let pad = t.metrics.padding;
    let state = cx.global::<NotifyState>();
    let activities = state.shared.snapshot();
    let entries: Vec<Entry> = state.log.entries().cloned().collect();
    let fresh = state.fresh.clone();
    let format = Format::of(cx);

    let clear = (!entries.is_empty()).then(|| {
        let home = home.clone();
        Button::new("kit-notify-clear", kt!(cx, "kit-notify-clear-all"))
            .variant(ButtonVariant::Ghost)
            .on_click(move |_, window, cx| {
                if let Some(home) = &home {
                    home.focus(window, cx);
                }
                super::clear_all(cx);
            })
    });
    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(space::S8)
        .min_h(t.metrics.control)
        .px(pad)
        .py(space::S6)
        .border_b_1()
        .border_color(role.divider)
        .child(div().type_heading().child(kt!(cx, "kit-notify-title")))
        .children(clear);

    if activities.is_empty() && entries.is_empty() {
        return div()
            .flex()
            .flex_col()
            .w_full()
            .child(header)
            .child(
                EmptyState::nothing_yet("kit-notify-empty", kt!(cx, "kit-notify-empty-title"))
                    .body(kt!(cx, "kit-notify-empty-body"))
                    .icon(Icon::Notifications)
                    .compact(),
            )
            .into_any_element();
    }

    let headed = !activities.is_empty() && !entries.is_empty();
    let mut rows: Vec<AnyElement> = Vec::new();
    if headed {
        rows.push(heading(kt!(cx, "kit-notify-now"), cx));
    }
    // Rows line up their times when any of them has Cancel.
    let reserve = activities.iter().any(|a| a.cancellable);
    for activity in &activities {
        rows.push(activity_row(activity, reserve, home.clone(), &format, cx));
    }
    if headed {
        rows.push(heading(kt!(cx, "kit-notify-earlier"), cx));
    }

    // Each dismiss button's focus, so focus moves to the next row's when one goes.
    let dismiss_focus: Vec<FocusHandle> = entries
        .iter()
        .map(|e| part_focus(("kit-notify-dismiss-focus", e.id.0 as usize), window, cx))
        .collect();
    let next_focus = |ix: usize| -> Option<FocusHandle> {
        dismiss_focus
            .get(ix + 1)
            .or_else(|| ix.checked_sub(1).and_then(|i| dismiss_focus.get(i)))
            .cloned()
            .or_else(|| home.clone())
    };
    let days = log::by_day(entries.iter(), &Local);
    let grouped = days.len() > 1;
    let today = format.now().with_timezone(&Local).date_naive();
    let mut ix = 0;
    for (day, list) in &days {
        if grouped {
            rows.push(day_heading(*day, today, list[0], &format, cx));
        }
        for entry in list {
            let at = entry.at.with_timezone(&Local);
            let time = if !grouped || *day == today {
                format.age(&at).text
            } else {
                let mut time = format.time(&at);
                time.full = Some(format.date_time(&at).text);
                time
            };
            rows.push(entry_row(
                entry,
                fresh.contains(&entry.id),
                time,
                dismiss_focus[ix].clone(),
                next_focus(ix),
                close.clone(),
                cx,
            ));
            ix += 1;
        }
    }

    div()
        .flex()
        .flex_col()
        .w_full()
        .child(header)
        .child(
            div()
                .id("kit-notify-list")
                .flex()
                .flex_col()
                .max_h((window.viewport_size().height - LIST_MARGIN).clamp(px(240.), LIST_HEIGHT))
                .overflow_y_scroll()
                .pb(space::S4)
                .children(rows),
        )
        .into_any_element()
}

/// "Now" or "Earlier".
fn heading(text: String, cx: &App) -> AnyElement {
    let pad = tokens(cx).metrics.padding;
    div()
        .px(pad)
        .pt(space::S12)
        .pb(space::S4)
        .type_label()
        .child(text)
        .into_any_element()
}

/// A day under Earlier: Today, Yesterday, or its date with the weekday.
fn day_heading(
    day: NaiveDate,
    today: NaiveDate,
    first: &Entry,
    format: &Format,
    cx: &App,
) -> AnyElement {
    let t = tokens(cx);
    let text = if day == today {
        kt!(cx, "kit-notify-today")
    } else if today.pred_opt() == Some(day) {
        kt!(cx, "kit-age-yesterday")
    } else {
        format.weekday_date(&first.at.with_timezone(&Local)).text
    };
    div()
        .px(t.metrics.padding)
        .pt(space::S8)
        .pb(space::S2)
        .type_caption()
        .medium()
        .text_color(t.color.role.muted)
        .child(text)
        .into_any_element()
}

/// The leading mark of a row, centred on its first line.
fn lead(mark: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .type_label()
        .child("\u{200b}")
        .child(mark)
}

/// How wide the dot of an unread row is.
const UNREAD_DOT: Pixels = px(6.);

/// The quiet mark of an unread row: an accent dot in the row's start gutter, before
/// its level icon and title, centred on the first line, so read and unread titles
/// still line up.
fn unread_dot(gutter: Pixels, cx: &App) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(-(gutter + UNREAD_DOT) / 2.)
        .flex()
        .items_center()
        .child(
            div()
                .debug_selector(|| "notify-unread-dot".into())
                .size(UNREAD_DOT)
                .rounded_full()
                .bg(tokens(cx).color.role.accent),
        )
}

fn activity_row(
    activity: &ActivityInfo,
    reserve: bool,
    home: Option<FocusHandle>,
    format: &Format,
    cx: &App,
) -> AnyElement {
    let t = tokens(cx);
    let role = t.color.role;
    let (mark, line, progress, running) = match &activity.phase {
        Phase::Running { stage, progress } => {
            let line = if activity.cancelled {
                Some(kt!(cx, "kit-notify-cancelling").into())
            } else {
                stage.clone()
            };
            (
                spinner().color(role.accent).into_any_element(),
                line,
                *progress,
                true,
            )
        }
        Phase::Waiting { reason } => (
            icon(Icon::Clock)
                .size(IconSize::Text)
                .color(role.muted)
                .into_any_element(),
            Some(reason.clone()),
            None,
            false,
        ),
    };
    let id = activity.id;
    let elapsed = running.then(|| format.elapsed(activity.elapsed()).text);
    let count =
        progress.map(|(done, total)| kt!(cx, "kit-notify-progress", done = done, total = total));
    let second = (line.is_some() || count.is_some()).then(|| {
        div()
            .flex()
            .gap(space::S8)
            .type_caption()
            .text_color(role.muted)
            .child(div().flex_1().min_w_0().children(line))
            .children(count.map(|count| {
                div()
                    .flex_none()
                    .font_features(tabular_figures())
                    .child(count)
            }))
    });
    let bar = progress.map(|(done, total)| {
        let value = if total == 0 {
            0.
        } else {
            done as f32 / total as f32 * 100.
        };
        div().pt(space::S4).child(
            Progress::new(("kit-notify-progress", id.0 as usize))
                .value(value)
                .color(role.accent)
                .xsmall(),
        )
    });
    // A stop mark, never the dismiss X: stopping work must not look like hiding a row.
    let cancel = (activity.cancellable && !activity.cancelled).then(|| {
        Button::icon_only(
            ("kit-notify-cancel", id.0 as usize),
            icon(Icon::Stop).fill().size(IconSize::Exact(px(14.))),
        )
        .tooltip(kt!(cx, "kit-notify-cancel"))
        .on_click(move |_, window, cx| {
            if let Some(home) = &home {
                home.focus(window, cx);
            }
            super::cancel(id, cx);
        })
    });
    div()
        .flex()
        .items_start()
        .gap(space::S8)
        .px(t.metrics.padding)
        .py(space::S8)
        .child(lead(mark))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(space::S2)
                .child(
                    div()
                        .flex()
                        .gap(space::S8)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .type_label()
                                .child(activity.title.clone()),
                        )
                        .children(elapsed.map(|elapsed| {
                            div()
                                .flex_none()
                                .type_caption()
                                .font_features(tabular_figures())
                                .text_color(role.muted)
                                .child(elapsed)
                        })),
                )
                .children(second)
                .children(bar)
                .children(
                    activity
                        .source
                        .clone()
                        .map(|source| div().flex().pt(space::S2).child(badge(source, cx))),
                ),
        )
        .map(|el| match cancel {
            Some(cancel) => el.child(cancel),
            None if reserve => el.child(div().flex_none().size(t.metrics.control)),
            None => el,
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn entry_row(
    entry: &Entry,
    fresh: bool,
    time: Formatted,
    focus: FocusHandle,
    next: Option<FocusHandle>,
    close: Step,
    cx: &App,
) -> AnyElement {
    let t = tokens(cx);
    let role = t.color.role;
    let n = &entry.notification;
    let tone = n.level.tone();
    let id: NotificationId = entry.id;
    let full = time.full.clone();
    let when = div()
        .id(("kit-notify-time", id.0 as usize))
        .flex_none()
        .type_caption()
        .text_color(role.muted)
        .child(time.text)
        .when_some(full, |el, full| {
            el.tooltip(move |window, cx| {
                crate::keyboard::tooltip_for(full.clone(), None, window, cx)
            })
        });
    let action = n.action.clone().map(|action| {
        let run = action.run.clone();
        div().flex().pt(space::S4).child(
            Button::new(("kit-notify-action", id.0 as usize), action.label.clone())
                .variant(ButtonVariant::Outline)
                .on_click(move |_, window, cx| {
                    close(window, cx);
                    run(window, cx);
                }),
        )
    });
    div()
        .id(("kit-notify-entry", id.0 as usize))
        .flex()
        .items_start()
        .gap(space::S8)
        .px(t.metrics.padding)
        .py(space::S8)
        .child(
            lead(
                icon(n.level.icon())
                    .fill()
                    .size(IconSize::Text)
                    .color(tone.text(&t.color)),
            )
            .relative()
            .when(fresh, |el| el.child(unread_dot(t.metrics.padding, cx))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(space::S2)
                .child(div().type_label().child(n.title.clone()))
                .children(
                    n.body
                        .clone()
                        .map(|body| div().type_body().text_color(role.muted).child(body)),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space::S8)
                        .child(when)
                        .children(n.source.clone().map(|source| badge(source, cx))),
                )
                .children(action),
        )
        .child(
            Button::icon_only(
                ("kit-notify-dismiss", id.0 as usize),
                icon(Icon::Close).size(IconSize::Text),
            )
            .track_focus(&focus)
            .tooltip(kt!(cx, "kit-notify-dismiss"))
            .on_click(move |_, window, cx| {
                if focus.is_focused(window)
                    && let Some(next) = &next
                {
                    next.focus(window, cx);
                }
                super::dismiss(id, cx);
            }),
        )
        .into_any_element()
}
