//! Popovers: a small surface below a button, for a short summary, a small form or a
//! setting changed in place.

use std::rc::Rc;

use super::{
    Emphasis, OverlayAction, OverlayKind, POPOVER_WIDTH, Step, action_button, anatomy,
    as_bottom_sheet, clamp_width,
};
use crate::gpui::component::WindowExt as _;
use crate::gpui::component::popover::Popover;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ElementId, FocusHandle, Pixels, SharedString, Window, px};
use crate::{radius, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A popover's width unless the app sets another in [`POPOVER_WIDTH`].
const DEFAULT_WIDTH: Pixels = px(320.);

/// A button that opens a popover below it; on a phone's width, a bottom sheet.
///
/// The popover is laid out in the overlays' anatomy (see [`super`]): an optional title
/// and sentence, the content, and buttons ([`OverlayAction`]), each of which closes it
/// and then runs its action. 320 px wide unless set ([`POPOVER_WIDTH`]).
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
    width: Pixels,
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
            width: DEFAULT_WIDTH,
            dismiss_outside: true,
            sheet_height: px(320.),
        }
    }

    /// A title naming what the popover shows or sets ("Order 42", "Show orders from").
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

    /// Its width, held to [`POPOVER_WIDTH`].
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = clamp_width(width, &POPOVER_WIDTH);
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

/// What the popover draws, built on each frame.
struct Spec {
    title: Option<SharedString>,
    body: Option<SharedString>,
    content: Option<Build>,
    actions: Vec<OverlayAction>,
}

impl Spec {
    /// The anatomy, its buttons running `close` before their action.
    fn render(&self, close: Step, window: &mut Window, cx: &mut App) -> AnyElement {
        let buttons = self
            .actions
            .iter()
            .enumerate()
            .map(|(ix, action)| {
                let close = close.clone();
                let on_press = action.on_press.clone();
                action_button(
                    ("popover-action", ix),
                    action.label.clone(),
                    action.emphasis,
                )
                .on_click(move |_, window, cx| {
                    close(window, cx);
                    if let Some(on_press) = &on_press {
                        on_press(window, cx);
                    }
                })
                .into_any_element()
            })
            .collect();
        let content = self.content.as_ref().map(|build| build(window, cx));
        anatomy(self.title.clone(), self.body.clone(), content, buttons, cx).into_any_element()
    }
}

impl RenderOnce for PopoverButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let spec = Rc::new(Spec {
            title: self.title,
            body: self.body,
            content: self.content,
            actions: self.actions,
        });
        let trigger = action_button(self.id.clone(), self.label, Emphasis::Secondary)
            .when_some(self.focus, |b, focus| b.track_focus(&focus));
        if as_bottom_sheet(window) {
            let height = self.sheet_height;
            let dismiss_outside = self.dismiss_outside;
            return trigger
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
        let release_key = key.clone();
        Popover::new(key.clone())
            // The popover opens on the press and on Enter or Space; the click itself
            // does nothing more, but makes the button a Tab stop.
            .trigger(trigger.on_click(|_, _, _| {}))
            .overlay_closable(self.dismiss_outside)
            .bg(t.color.role.overlay)
            .text_color(t.color.role.text)
            .border_color(t.color.role.divider)
            .rounded(radius::SURFACE)
            .p(t.metrics.padding)
            .w(self.width)
            .on_open_change(move |open, window, cx| {
                if !*open {
                    super::release(&release_key, window, cx);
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
                spec.render(close, window, cx)
            })
            .into_any_element()
    }
}
