//! Dialogs: a question the user answers before going on, over a dimmed window.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{
    AfterPress, DIALOG_WIDTH, OverlayAction, OverlayKind, action_button, anatomy, clamp_width,
};
use crate::gpui::component::WindowExt as _;
use crate::gpui::component::dialog::DialogEntrance;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, Pixels, SharedString, Window, px,
};
use crate::{radius, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
/// Presses the button at an index.
type PressAt = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A dialog's width unless the app sets another in [`DIALOG_WIDTH`].
const DEFAULT_WIDTH: Pixels = px(440.);

/// A dialog: a title naming the thing ("Delete 3 orders?", "Rename list"), a body
/// sentence, optional content (a form), and its buttons, right-aligned in the order
/// given (the other choice first, the action last).
///
/// It dims the window (the palette's scrim) and holds focus until answered. Esc closes
/// it and focus returns to what opened it. A click outside closes a dialog without
/// content (a question; the click means the other choice) and leaves one with content,
/// whose input would be lost, unless the app decides otherwise
/// ([`Self::dismiss_on_outside_click`]). Focus starts on the first button, so Enter
/// never confirms by accident.
///
/// Laid out in the overlays' anatomy (see [`super`]), 440 px wide unless set.
#[derive(Clone)]
pub struct Dialog {
    title: SharedString,
    body: Option<SharedString>,
    content: Option<Build>,
    actions: Vec<OverlayAction>,
    width: Pixels,
    dismiss_outside: Option<bool>,
}

static NEXT_DIALOG: AtomicU64 = AtomicU64::new(0);

impl Dialog {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: None,
            content: None,
            actions: Vec::new(),
            width: DEFAULT_WIDTH,
            dismiss_outside: None,
        }
    }

    /// A sentence under the title: what happens, what is lost.
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Content under the body, built on every frame the dialog draws: create its
    /// entities (an `InputState`) before opening and only render them here.
    pub fn content<E: IntoElement>(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Rc::new(move |window, cx| {
            build(window, cx).into_any_element()
        }));
        self
    }

    pub fn action(mut self, action: OverlayAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Its width, held to [`DIALOG_WIDTH`].
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = clamp_width(width, &DIALOG_WIDTH);
        self
    }

    /// Whether a click outside closes it (as the other choice). Unless set: yes for a
    /// question, no for a dialog with content.
    pub fn dismiss_on_outside_click(mut self, dismiss: bool) -> Self {
        self.dismiss_outside = Some(dismiss);
        self
    }

    /// Whether a click outside closes it, as it opens.
    pub fn dismisses_on_outside_click(&self) -> bool {
        self.dismiss_outside.unwrap_or(self.content.is_none())
    }

    /// Open it, closing any other overlay.
    pub fn open(self, window: &mut Window, cx: &mut App) {
        let key = ElementId::NamedInteger(
            "kit-dialog".into(),
            NEXT_DIALOG.fetch_add(1, Ordering::Relaxed),
        );
        let closable_outside = self.dismisses_on_outside_click();
        let opened = Rc::new(Cell::new(None));
        // Close the open overlay first, so its focus return lands before this one's.
        super::claim(
            OverlayKind::Dialog,
            key.clone(),
            {
                let opened = opened.clone();
                move |window, cx| {
                    if let Some(id) = opened.get() {
                        window.close_dialog_by_id(id, cx);
                    }
                }
            },
            window,
            cx,
        );
        let spec = Rc::new(self);
        let release_key = key.clone();
        // Every button has a focus handle of its own, made once per opening: Enter
        // presses the focused one (the dialog's own Enter would close it otherwise).
        // They are the kit's buttons, Tab stops with the focus ring.
        let handles: Rc<Vec<FocusHandle>> =
            Rc::new(spec.actions.iter().map(|_| cx.focus_handle()).collect());
        let press: PressAt = {
            let spec = spec.clone();
            let opened = opened.clone();
            Rc::new(move |ix, window, cx| {
                let Some(action) = spec.actions.get(ix) else {
                    return;
                };
                // A button that may be refused decides while the dialog is open.
                if let Some(submit) = action.on_submit.clone() {
                    if submit(window, cx) == AfterPress::Close
                        && let Some(id) = opened.get()
                    {
                        window.close_dialog_by_id(id, cx);
                    }
                    return;
                }
                if let Some(id) = opened.get() {
                    window.close_dialog_by_id(id, cx);
                }
                if let Some(on_press) = action.on_press.clone() {
                    on_press(window, cx);
                }
            })
        };
        let dialog_id = window.open_dialog(cx, move |dialog, window, cx| {
            let t = tokens(cx);
            let role = t.color.role;
            let release_key = release_key.clone();
            let buttons: Vec<AnyElement> = spec
                .actions
                .iter()
                .enumerate()
                .map(|(ix, action)| {
                    let press = press.clone();
                    action_button(("dialog-action", ix), action.label.clone(), action.emphasis)
                        .track_focus(&handles[ix])
                        .on_click(move |_, window, cx| press(ix, window, cx))
                        .into_any_element()
                })
                .collect();
            let on_enter = {
                let press = press.clone();
                let handles = handles.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    if let Some(ix) = handles.iter().position(|h| h.is_focused(window)) {
                        press(ix, window, cx);
                    }
                    // Closed already when a button closed it; kept open otherwise (no
                    // button focused, or one that refused).
                    false
                }
            };
            let content = spec.content.as_ref().map(|build| build(window, cx));
            // The whole anatomy is the dialog's one child: gpui-component's own title
            // and footer slots space themselves by its padding, not the kit's steps.
            dialog
                .w(spec.width)
                .overlay(true)
                .overlay_closable(closable_outside)
                .keyboard(true)
                .close_button(false)
                .entrance(DialogEntrance::FadeSlide)
                .bg(role.overlay)
                .text_color(role.text)
                .border_color(role.divider)
                .rounded(radius::PANEL)
                .p(t.metrics.padding)
                .child(anatomy(
                    Some(spec.title.clone()),
                    spec.body.clone(),
                    content,
                    buttons,
                    cx,
                ))
                .on_ok(on_enter)
                .on_close(move |_, window, cx| super::release(&release_key, window, cx))
        });
        opened.set(Some(dialog_id));
    }
}
