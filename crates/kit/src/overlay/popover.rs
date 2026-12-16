//! Popovers: a small surface beside a button, for a short summary, a small form or a
//! value changed in place.

use std::cell::Cell;
use std::rc::Rc;

use super::{
    AfterPress, Emphasis, OverlayAction, OverlayKind, POPOVER_WIDTH, Step, action_button, anatomy,
    as_bottom_sheet, clamp_width,
};
use crate::gpui::component::Selectable;
use crate::gpui::component::WindowExt as _;
use crate::gpui::component::popover::Popover;
use crate::gpui::prelude::*;
use crate::gpui::{
    Anchor, AnyElement, App, Bounds, ElementId, FocusHandle, KeyDownEvent, Pixels, SharedString,
    Size, Window, canvas, div, px,
};
use crate::parts::TypeScale as _;
use crate::{radius, space, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A popover's width unless the app sets another in [`POPOVER_WIDTH`]; an edit
/// popover ([`PopoverButton::confirm`]) hugs its content instead.
const DEFAULT_WIDTH: Pixels = px(320.);

/// The space between a popover and its trigger.
pub const POPOVER_GAP: Pixels = space::S4;

/// The space a popover keeps from the window's edges (gpui-component's).
const WINDOW_MARGIN: Pixels = px(8.);

/// A button that opens a popover below it (above when there is no room below); on a
/// phone's width, a bottom sheet.
///
/// Two anatomies:
/// - A summary or a small form: an optional title and sentence, the content, and
///   buttons ([`OverlayAction`]), each of which closes it and then runs its action
///   (or decides, [`OverlayAction::on_submit`]). 320 px wide unless set
///   ([`POPOVER_WIDTH`]).
/// - An edit ([`Self::confirm`]): the control at its natural width, at most a short
///   label above it, and one confirm button on the control's line (`[- 200 +]
///   [Apply]`); Enter applies too. It hugs its content. There is no cancel button:
///   Esc or a click outside cancels ([`Self::on_cancel`]). No title that repeats
///   the trigger and no sentence unless it says something the trigger does not.
///
/// It opens with a small gap ([`POPOVER_GAP`]) below its trigger, or above it when
/// the room below is short, and never covers the trigger: when neither side has the
/// room, it takes the larger one and scrolls. Its inset is the density's overlay
/// inset (`metrics.overlay`), so it holds its content closely.
///
/// Esc closes it, and a click outside does too unless the app says otherwise
/// ([`Self::dismiss_on_outside_click`]); focus returns to the button.
#[derive(IntoElement)]
pub struct PopoverButton {
    id: ElementId,
    label: SharedString,
    focus: Option<FocusHandle>,
    title: Option<SharedString>,
    body: Option<SharedString>,
    content: Option<Build>,
    actions: Vec<OverlayAction>,
    confirm: Option<OverlayAction>,
    on_cancel: Option<Step>,
    width: Option<Pixels>,
    dismiss_outside: bool,
    sheet_height: Pixels,
}

impl PopoverButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            focus: None,
            title: None,
            body: None,
            content: None,
            actions: Vec::new(),
            confirm: None,
            on_cancel: None,
            width: None,
            dismiss_outside: true,
            sheet_height: px(320.),
        }
    }

    /// A title naming what the popover shows or sets ("Order 42", "Show orders
    /// from"). In an edit popover it is a short label over the control, and only
    /// there when the trigger does not already say it.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A sentence under the title.
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Content under the title and sentence, built on every frame the popover draws:
    /// create its entities before.
    pub fn content<E: IntoElement>(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Rc::new(move |window, cx| {
            build(window, cx).into_any_element()
        }));
        self
    }

    /// A button at the bottom, in the order given (the action last).
    pub fn action(mut self, action: OverlayAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Make it an edit popover: `action` is its one button, on the control's line
    /// after the content, and Enter anywhere in it (but on another button) presses it.
    /// Cancelling is Esc or a click outside, never a button.
    pub fn confirm(mut self, action: OverlayAction) -> Self {
        self.confirm = Some(action);
        self
    }

    /// Run when it closes without one of its buttons (Esc, a click outside): an edit
    /// popover drops its draft here.
    pub fn on_cancel(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(f));
        self
    }

    /// A fixed width, held to [`POPOVER_WIDTH`].
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(clamp_width(width, &POPOVER_WIDTH));
        self
    }

    /// Whether a click outside closes it (yes unless set).
    pub fn dismiss_on_outside_click(mut self, dismiss: bool) -> Self {
        self.dismiss_outside = dismiss;
        self
    }

    /// Give the button this focus handle (to focus it from elsewhere).
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// The bottom sheet's height on a phone's width (320 px unless set).
    pub fn sheet_height(mut self, height: Pixels) -> Self {
        self.sheet_height = height;
        self
    }
}

/// Where a popover goes: below its trigger unless the room below is short and the
/// room above is not, or is larger. Either way it never covers the trigger; `room`
/// is the height it has on its side (it scrolls when it is taller).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub above: bool,
    pub room: Pixels,
}

/// Place a popover of `height` for a trigger at `trigger` in a window
/// `viewport_height` tall, `gap` from the trigger and at least `margin` from the
/// window's edges.
pub fn place_popover(
    trigger: Bounds<Pixels>,
    height: Pixels,
    viewport_height: Pixels,
    gap: Pixels,
    margin: Pixels,
) -> Placement {
    let below = (viewport_height - margin - trigger.bottom() - gap).max(px(0.));
    let above = (trigger.top() - gap - margin).max(px(0.));
    let goes_above = height > below && (height <= above || above > below);
    Placement {
        above: goes_above,
        room: if goes_above { above } else { below },
    }
}

/// What the placement measured last: the trigger's bounds and the popover's size.
#[derive(Clone, Copy, Default)]
struct Measured {
    trigger: Option<Bounds<Pixels>>,
    popup: Option<Size<Pixels>>,
}

/// The trigger, measured where it is drawn.
#[derive(IntoElement)]
struct Trigger {
    button: crate::parts::Button,
    measured: Rc<Cell<Measured>>,
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.button = self.button.selected(selected);
        self
    }

    fn is_selected(&self) -> bool {
        self.button.is_selected()
    }
}

impl RenderOnce for Trigger {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let measured = self.measured;
        div().relative().child(self.button).child(
            canvas(
                move |bounds, _, _| {
                    let mut m = measured.get();
                    m.trigger = Some(bounds);
                    measured.set(m);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
            .top_0()
            .left_0(),
        )
    }
}

/// What the popover draws, built on each frame.
struct Spec {
    title: Option<SharedString>,
    body: Option<SharedString>,
    content: Option<Build>,
    actions: Vec<OverlayAction>,
    confirm: Option<OverlayAction>,
    /// An edit popover's body takes focus as it opens (and hands it to its first
    /// control), so Enter reaches it.
    edit_focus: FocusHandle,
    /// Set while one of its buttons closes it, so the close is not a cancel.
    pressed: Rc<Cell<bool>>,
}

impl Spec {
    /// Press `action`: closes and runs it, or lets it decide ([`AfterPress`]).
    fn press(&self, action: &OverlayAction, close: &Step, window: &mut Window, cx: &mut App) {
        if let Some(submit) = &action.on_submit {
            if submit(window, cx) == AfterPress::Close {
                self.pressed.set(true);
                close(window, cx);
            }
            return;
        }
        self.pressed.set(true);
        close(window, cx);
        if let Some(on_press) = &action.on_press {
            on_press(window, cx);
        }
    }

    /// The anatomy, its buttons running `close` before their action.
    fn render(self: &Rc<Self>, close: Step, window: &mut Window, cx: &mut App) -> AnyElement {
        let content = self.content.as_ref().map(|build| build(window, cx));
        if let Some(confirm) = &self.confirm {
            let this = self.clone();
            let button = {
                let (this, close, confirm) = (self.clone(), close.clone(), confirm.clone());
                action_button("popover-confirm", confirm.label.clone(), confirm.emphasis)
                    .on_click(move |_, window, cx| this.press(&confirm, &close, window, cx))
            };
            let on_enter = {
                let (close, confirm) = (close.clone(), confirm.clone());
                move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                    let m = event.keystroke.modifiers;
                    if event.keystroke.key == "enter" && !m.control && !m.alt && !m.shift {
                        cx.stop_propagation();
                        // After the field it came from has taken what was typed.
                        let (this, close, confirm) = (this.clone(), close.clone(), confirm.clone());
                        window.defer(cx, move |window, cx| {
                            this.press(&confirm, &close, window, cx);
                        });
                    }
                }
            };
            let muted = tokens(cx).color.role.muted;
            return div()
                .track_focus(&self.edit_focus)
                .flex()
                .flex_col()
                .gap(space::S4)
                .on_key_down(on_enter)
                .children(self.title.clone().map(|t| div().type_label().child(t)))
                .children(
                    self.body
                        .clone()
                        .map(|b| div().type_caption().text_color(muted).child(b)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space::S8)
                        .children(content)
                        .child(button),
                )
                .into_any_element();
        }
        let buttons = self
            .actions
            .iter()
            .enumerate()
            .map(|(ix, action)| {
                let (this, close, action) = (self.clone(), close.clone(), action.clone());
                action_button(
                    ("popover-action", ix),
                    action.label.clone(),
                    action.emphasis,
                )
                .on_click(move |_, window, cx| this.press(&action, &close, window, cx))
                .into_any_element()
            })
            .collect();
        anatomy(self.title.clone(), self.body.clone(), content, buttons, cx).into_any_element()
    }
}

impl RenderOnce for PopoverButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let edit = self.confirm.is_some();
        let pressed = Rc::new(Cell::new(false));
        let on_cancel = self.on_cancel;
        let edit_focus = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "edit-focus".into()),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let spec = Rc::new(Spec {
            title: self.title,
            body: self.body,
            content: self.content,
            actions: self.actions,
            confirm: self.confirm,
            edit_focus: edit_focus.clone(),
            pressed: pressed.clone(),
        });
        let button = action_button(self.id.clone(), self.label, Emphasis::Secondary)
            .when_some(self.focus, |b, focus| b.track_focus(&focus));
        if as_bottom_sheet(window) {
            let height = self.sheet_height;
            let dismiss_outside = self.dismiss_outside;
            return button
                .on_click(move |_, window, cx| {
                    let spec = spec.clone();
                    let close: Step = Rc::new(|window, cx| {
                        if window.has_active_sheet(cx) {
                            window.close_sheet(cx);
                        }
                    });
                    super::sheet::open_bottom_sheet(
                        OverlayKind::Popover,
                        height,
                        dismiss_outside,
                        move |window, cx| spec.render(close.clone(), window, cx),
                        window,
                        cx,
                    );
                })
                .into_any_element();
        }
        let key = ElementId::Name(format!("kit-popover-{:?}", self.id).into());
        let measured = window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(key.clone()), "placement".into()),
                cx,
                |_, _| Rc::new(Cell::new(Measured::default())),
            )
            .read(cx)
            .clone();
        let viewport = window.viewport_size().height;
        let placement = match measured.get() {
            Measured {
                trigger: Some(trigger),
                popup: Some(popup),
            } => Some(place_popover(
                trigger,
                // Measured inside its inset and outline.
                popup.height + t.metrics.overlay * 2. + px(2.),
                viewport,
                POPOVER_GAP,
                WINDOW_MARGIN,
            )),
            _ => None,
        };
        let above = placement.is_some_and(|p| p.above);
        let release_key = key.clone();
        let trigger = Trigger {
            // The popover opens on the press and on Enter or Space; the click itself
            // does nothing more, but makes the button a Tab stop.
            button: button.on_click(|_, _, _| {}),
            measured: measured.clone(),
        };
        let width = self.width.or((!edit).then_some(DEFAULT_WIDTH));
        Popover::new(key.clone())
            .trigger(trigger)
            .anchor(if above {
                Anchor::BottomLeft
            } else {
                Anchor::TopLeft
            })
            .offset(POPOVER_GAP)
            .overlay_closable(self.dismiss_outside)
            .bg(t.color.role.overlay)
            .text_color(t.color.role.text)
            .border_color(t.color.role.divider)
            .rounded(radius::SURFACE)
            .p(t.metrics.overlay)
            .map(|p| match width {
                Some(width) => p.w(width),
                None => p.max_w(*POPOVER_WIDTH.end()),
            })
            .when_some(placement, |p, placement| p.max_h(placement.room))
            .flex()
            .flex_col()
            // Until it has been measured once it is drawn unseen, so it never shows on
            // the wrong side for a frame.
            .when(placement.is_none(), |p| p.opacity(0.))
            .on_open_change(move |open, window, cx| {
                if *open {
                    pressed.set(false);
                    if edit {
                        // Into the edit, after the popover has focused itself: its body
                        // first (Enter applies from anywhere in it), then its control.
                        let edit_focus = edit_focus.clone();
                        window.defer(cx, move |window, cx| {
                            edit_focus.focus(window, cx);
                            window.on_next_frame(|window, cx| window.focus_next(cx));
                        });
                    }
                    return;
                }
                super::release(&release_key, window, cx);
                if !pressed.replace(false)
                    && let Some(on_cancel) = &on_cancel
                {
                    on_cancel(window, cx);
                }
            })
            .content(move |_, window, cx| {
                // Claimed while it draws: the same key again changes nothing, and the
                // first frame closes whatever else was open.
                let state = cx.entity().downgrade();
                let close: Step = Rc::new({
                    let state = state.clone();
                    move |window, cx| {
                        if let Some(state) = state.upgrade() {
                            state.update(cx, |state, cx| state.dismiss(window, cx));
                        }
                    }
                });
                super::claim(
                    OverlayKind::Popover,
                    key.clone(),
                    {
                        let close = close.clone();
                        move |window, cx| close(window, cx)
                    },
                    window,
                    cx,
                );
                let measured = measured.clone();
                div()
                    .id("kit-popover-body")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(spec.render(close, window, cx))
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                let mut m = measured.get();
                                let size = bounds.size;
                                if m.popup != Some(size) {
                                    m.popup = Some(size);
                                    measured.set(m);
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full()
                        .top_0()
                        .left_0(),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{point, size};

    fn trigger(y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(100.), px(y)), size(px(120.), px(30.)))
    }

    fn covers(trigger: Bounds<Pixels>, p: Placement, height: Pixels) -> bool {
        let shown = height.min(p.room);
        let (top, bottom) = if p.above {
            (
                trigger.top() - POPOVER_GAP - shown,
                trigger.top() - POPOVER_GAP,
            )
        } else {
            (
                trigger.bottom() + POPOVER_GAP,
                trigger.bottom() + POPOVER_GAP + shown,
            )
        };
        top < trigger.bottom() && bottom > trigger.top()
    }

    #[test]
    fn below_when_it_fits_above_when_only_that_fits() {
        let viewport = px(600.);
        let near_top = place_popover(trigger(40.), px(200.), viewport, POPOVER_GAP, WINDOW_MARGIN);
        assert!(!near_top.above);
        let near_bottom = place_popover(
            trigger(520.),
            px(200.),
            viewport,
            POPOVER_GAP,
            WINDOW_MARGIN,
        );
        assert!(near_bottom.above);
        // Neither side has the room: the larger one, scrolled to fit.
        let tall = place_popover(
            trigger(200.),
            px(500.),
            viewport,
            POPOVER_GAP,
            WINDOW_MARGIN,
        );
        assert!(!tall.above);
        assert_eq!(tall.room, px(600. - 8. - 230. - 4.));
    }

    #[test]
    fn a_popover_never_covers_its_trigger() {
        let viewport = px(600.);
        for y in (0..=570).step_by(10) {
            for height in [40., 120., 260., 400., 700.] {
                let t = trigger(y as f32);
                let p = place_popover(t, px(height), viewport, POPOVER_GAP, WINDOW_MARGIN);
                assert!(!covers(t, p, px(height)), "trigger at {y}, {height} tall");
            }
        }
    }
}
