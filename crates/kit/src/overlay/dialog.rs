//! Dialogs: a question the user answers before going on, over a dimmed window.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Emphasis, OverlayKind, overlay_button};
use crate::gpui::component::WindowExt as _;
use crate::gpui::component::dialog::DialogEntrance;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, Pixels, SharedString, Window, div,
};
use crate::parts::TypeScale as _;
use crate::{radius, space, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Press = Rc<dyn Fn(&mut Window, &mut App)>;
/// Presses the button at an index.
type PressAt = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// One of a dialog's buttons: a verb ("Delete 3 orders", "Keep them", "Rename"), never
/// OK or Cancel. Every button closes the dialog, then runs its action.
#[derive(Clone)]
pub struct DialogAction {
    label: SharedString,
    emphasis: Emphasis,
    on_press: Option<Press>,
}

impl DialogAction {
    pub fn new(label: impl Into<SharedString>, emphasis: Emphasis) -> Self {
        Self {
            label: label.into(),
            emphasis,
            on_press: None,
        }
    }

    pub fn on_press(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }
}

/// A dialog: a title naming the thing ("Delete 3 orders?", "Rename list"), a body
/// sentence, optional content (a form), and its buttons, right-aligned in the order
/// given (the other choice first, the action last).
///
/// It dims the window and holds focus until answered. Esc closes it and focus returns
/// to what opened it. A click outside closes a dialog without content (a question; the
/// click means the other choice), never one with content, whose input would be lost.
/// Focus starts on the first button, so Enter never confirms by accident.
#[derive(Clone)]
pub struct Dialog {
    title: SharedString,
    body: Option<SharedString>,
    content: Option<Build>,
    actions: Vec<DialogAction>,
    width: Option<Pixels>,
}

static NEXT_DIALOG: AtomicU64 = AtomicU64::new(0);

impl Dialog {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: None,
            content: None,
            actions: Vec::new(),
            width: None,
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

    pub fn action(mut self, action: DialogAction) -> Self {
        self.actions.push(action);
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// Open it, closing any other overlay.
    pub fn open(self, window: &mut Window, cx: &mut App) {
        let key = ElementId::NamedInteger(
            "kit-dialog".into(),
            NEXT_DIALOG.fetch_add(1, Ordering::Relaxed),
        );
        let closable_outside = self.content.is_none();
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
        let handles: Rc<Vec<FocusHandle>> =
            Rc::new(spec.actions.iter().map(|_| cx.focus_handle()).collect());
        let press: PressAt = {
            let spec = spec.clone();
            let opened = opened.clone();
            Rc::new(move |ix, window, cx| {
                if let Some(id) = opened.get() {
                    window.close_dialog_by_id(id, cx);
                }
                if let Some(on_press) = spec.actions.get(ix).and_then(|a| a.on_press.clone()) {
                    on_press(window, cx);
                }
            })
        };
        let dialog_id = window.open_dialog(cx, move |dialog, window, cx| {
            let t = tokens(cx);
            let role = t.color.role;
            let release_key = release_key.clone();
            let buttons: Vec<_> = spec
                .actions
                .iter()
                .enumerate()
                .map(|(ix, action)| {
                    let press = press.clone();
                    overlay_button(
                        ("dialog-action", ix),
                        action.label.clone(),
                        action.emphasis,
                        cx,
                    )
                    .track_focus(&handles[ix])
                    .on_click(move |_, window, cx| press(ix, window, cx))
                })
                .collect();
            let on_enter = {
                let press = press.clone();
                let handles = handles.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    if let Some(ix) = handles.iter().position(|h| h.is_focused(window)) {
                        press(ix, window, cx);
                    }
                    // Closed already when a button was pressed; kept open otherwise.
                    false
                }
            };
            dialog
                .title(div().type_heading().child(spec.title.clone()))
                .when_some(spec.width, |d, w| d.w(w))
                .overlay(true)
                .overlay_closable(closable_outside)
                .keyboard(true)
                .close_button(false)
                .entrance(DialogEntrance::FadeSlide)
                .bg(role.overlay)
                .text_color(role.text)
                .border_color(role.divider)
                .rounded(radius::PANEL)
                .p(space::S16)
                .when_some(spec.body.clone(), |d, body| {
                    d.child(div().type_body().text_color(role.muted).child(body))
                })
                .when_some(spec.content.clone(), |d, build| d.child(build(window, cx)))
                .footer(div().flex().justify_end().gap(space::S8).children(buttons))
                .on_ok(on_enter)
                .on_close(move |_, window, cx| super::release(&release_key, window, cx))
        });
        opened.set(Some(dialog_id));
    }
}
