//! Toasts: one line saying what just happened, with at most one action (Undo).
//!
//! They stand at the bottom centre (bottom right from [`Breakpoint::Expanded`] on), leave after about
//! five seconds, and wait while hovered or focused. Ctrl+Alt+T ([`FocusToast`])
//! focuses the latest; pressed again, the one before it. A focused toast runs its
//! action on Enter and leaves on Esc, and focus goes back where it was.
//!
//! A toast is never the place for an error that needs the user to act: that is a
//! dialog, or a state in the view.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Emphasis, overlay_button};
use crate::Breakpoint;
use crate::gpui::component::WindowExt as _;
use crate::gpui::component::notification::Notification;
use crate::gpui::prelude::*;
use crate::gpui::{
    Anchor, App, FocusHandle, Global, KeyBinding, SharedString, WeakEntity, Window, WindowId,
    actions, div,
};
use crate::parts::TypeScale as _;
use crate::{radius, space, tokens};

actions!(
    kit_toast,
    [
        /// Focus the latest toast; again, the one before it (Ctrl+Alt+T).
        FocusToast,
        /// Run the focused toast's action (Enter).
        ToastAct,
        /// Dismiss the focused toast (Esc).
        ToastDismiss,
    ]
);

const CONTEXT: &str = "KitToast";

pub(super) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", ToastAct, Some(CONTEXT)),
        KeyBinding::new("space", ToastAct, Some(CONTEXT)),
        KeyBinding::new("escape", ToastDismiss, Some(CONTEXT)),
    ]);
    // A toast is not on the focus path of whatever is focused, so the shortcut is
    // the app's: it acts in the active window once the key's dispatch is over.
    cx.on_action(|_: &FocusToast, cx| {
        if let Some(handle) = cx.active_window() {
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| focus_latest_toast(window, cx))
                    .ok();
            });
        }
    });
}

/// How a toast ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastEnd {
    /// The user chose its action (Undo).
    Acted,
    /// Its time ran out, or the user dismissed it.
    Closed,
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type End = Rc<dyn Fn(ToastEnd, &mut Window, &mut App)>;

/// A toast: a one-line message, and optionally one action.
#[derive(Clone)]
pub struct Toast {
    message: SharedString,
    action: Option<(SharedString, Act)>,
    on_end: Option<End>,
}

/// Each toast's id among the notifications.
struct KitToast;

static NEXT_TOAST: AtomicU64 = AtomicU64::new(0);

/// A toast that is showing, for the keyboard to reach.
struct Live {
    window: WindowId,
    seq: u64,
    focus: FocusHandle,
    act: Act,
    dismiss: Act,
}

#[derive(Default)]
struct LiveToasts {
    toasts: Vec<Live>,
    /// Where focus was before the keyboard went to a toast, per window.
    returns: Vec<(WindowId, FocusHandle)>,
}

impl Global for LiveToasts {}

impl Toast {
    /// What happened, in one line: "3 orders deleted", "Settings saved".
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
            action: None,
            on_end: None,
        }
    }

    /// Its one action, a verb ("Undo"); the toast leaves once it runs.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(f)));
        self
    }

    /// Called once, when the toast has gone.
    pub fn on_end(mut self, f: impl Fn(ToastEnd, &mut Window, &mut App) + 'static) -> Self {
        self.on_end = Some(Rc::new(f));
        self
    }

    /// Show it. Toasts stand beside any open overlay and beside each other.
    pub fn show(self, window: &mut Window, cx: &mut App) {
        let t = tokens(cx);
        let role = t.color.role;
        let seq = NEXT_TOAST.fetch_add(1, Ordering::Relaxed);
        let window_id = window.window_handle().window_id();
        let focus = cx.focus_handle();
        let acted = Rc::new(Cell::new(false));
        let note_slot: Rc<RefCell<Option<WeakEntity<Notification>>>> = Rc::default();

        let dismiss: Act = {
            let note_slot = note_slot.clone();
            let focus = focus.clone();
            Rc::new(move |window, cx| {
                if focus.contains_focused(window, cx) {
                    return_focus(window, cx);
                }
                let note = note_slot.borrow().as_ref().and_then(WeakEntity::upgrade);
                if let Some(note) = note {
                    note.update(cx, |note, cx| note.dismiss(window, cx));
                }
            })
        };
        let act: Act = {
            let dismiss = dismiss.clone();
            let acted = acted.clone();
            let action = self.action.as_ref().map(|(_, f)| f.clone());
            Rc::new(move |window, cx| {
                let Some(action) = &action else {
                    return;
                };
                if acted.replace(true) {
                    return;
                }
                dismiss(window, cx);
                action(window, cx);
            })
        };
        cx.default_global::<LiveToasts>().toasts.push(Live {
            window: window_id,
            seq,
            focus: focus.clone(),
            act: act.clone(),
            dismiss: dismiss.clone(),
        });

        let placement = if Breakpoint::of(window) == Breakpoint::Expanded {
            Anchor::BottomRight
        } else {
            Anchor::BottomCenter
        };
        let message = self.message;
        let label = self.action.map(|(label, _)| label);
        let on_end = self.on_end;
        let note = Notification::new()
            .id1::<KitToast>(seq as usize)
            .placement(placement)
            .autohide(true)
            .bg(role.overlay)
            .text_color(role.text)
            .border_color(role.divider)
            .rounded(radius::SURFACE)
            .py(space::S8)
            .px(space::S12)
            .content(move |_, window, cx| {
                *note_slot.borrow_mut() = Some(cx.entity().downgrade());
                let focused = focus.contains_focused(window, cx);
                let act = act.clone();
                let on_act = act.clone();
                let dismiss = dismiss.clone();
                div()
                    .id(("kit-toast", seq as usize))
                    .track_focus(&focus)
                    .key_context(CONTEXT)
                    .on_action(move |_: &ToastAct, window, cx| act(window, cx))
                    .on_action(move |_: &ToastDismiss, window, cx| dismiss(window, cx))
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .w_full()
                    .p(space::S2)
                    .rounded(radius::CONTROL)
                    .border_1()
                    .border_color(if focused { role.focus } else { role.overlay })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .type_body()
                            .child(message.clone()),
                    )
                    .children(label.clone().map(|label| {
                        overlay_button(
                            ("kit-toast-action", seq as usize),
                            label,
                            Emphasis::Secondary,
                            cx,
                        )
                        .on_click(move |_, window, cx| on_act(window, cx))
                    }))
                    .into_any_element()
            })
            .on_close(move |window, cx| {
                cx.default_global::<LiveToasts>()
                    .toasts
                    .retain(|live| live.seq != seq);
                let end = if acted.get() {
                    ToastEnd::Acted
                } else {
                    ToastEnd::Closed
                };
                if let Some(on_end) = &on_end {
                    on_end(end, window, cx);
                }
            });
        window.push_notification(note, cx);
    }
}

fn return_focus(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let toasts = cx.default_global::<LiveToasts>();
    let back = toasts
        .returns
        .iter()
        .position(|(w, _)| *w == id)
        .map(|ix| toasts.returns.remove(ix).1);
    match back {
        Some(handle) => window.focus(&handle, cx),
        None => window.blur(cx),
    }
}

/// Focus the latest toast in `window`, or the one before the focused toast. Whether
/// there was one. What Ctrl+Alt+T does.
pub fn focus_latest_toast(window: &mut Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let toasts = cx.default_global::<LiveToasts>();
    let handles: Vec<FocusHandle> = toasts
        .toasts
        .iter()
        .filter(|live| live.window == id)
        .map(|live| live.focus.clone())
        .collect();
    if handles.is_empty() {
        return false;
    }
    let current = handles.iter().position(|h| h.contains_focused(window, cx));
    let target = match current {
        Some(0) => handles.len() - 1,
        Some(ix) => ix - 1,
        None => {
            if let Some(focused) = window.focused(cx) {
                let toasts = cx.default_global::<LiveToasts>();
                toasts.returns.retain(|(w, _)| *w != id);
                toasts.returns.push((id, focused));
            }
            handles.len() - 1
        }
    };
    window.focus(&handles[target], cx);
    true
}

/// Whether focus is on or in one of `window`'s toasts.
pub(crate) fn toast_has_focus(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<LiveToasts>().is_some_and(|t| {
        t.toasts
            .iter()
            .any(|l| l.window == id && l.focus.contains_focused(window, cx))
    })
}

/// How many toasts are showing in `window`.
pub fn toast_count(window: &Window, cx: &App) -> usize {
    let id = window.window_handle().window_id();
    cx.try_global::<LiveToasts>()
        .map_or(0, |t| t.toasts.iter().filter(|l| l.window == id).count())
}

/// Run the action of the latest toast in `window` as if chosen. Whether it had one.
pub fn act_on_latest_toast(window: &mut Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let act = cx.try_global::<LiveToasts>().and_then(|t| {
        t.toasts
            .iter()
            .rev()
            .find(|l| l.window == id)
            .map(|l| l.act.clone())
    });
    act.map(|act| act(window, cx)).is_some()
}

/// Dismiss every toast in `window` (each ends as [`ToastEnd::Closed`]).
pub fn dismiss_toasts(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let dismiss: Vec<Act> = cx.try_global::<LiveToasts>().map_or_else(Vec::new, |t| {
        t.toasts
            .iter()
            .filter(|l| l.window == id)
            .map(|l| l.dismiss.clone())
            .collect()
    });
    for dismiss in dismiss {
        dismiss(window, cx);
    }
}
