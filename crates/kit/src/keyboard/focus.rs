//! The focus ring: 2 px in the focus colour (`role.focus`), just outside the
//! control, drawn only while focus came from the keyboard. A click never shows
//! it, and once a ring shows, moving the mouse does not take it away (as CSS's
//! `:focus-visible`, not GPUI's own modality, which hides it on any mouse move).

use std::collections::HashMap;

use crate::gpui::prelude::*;
use crate::gpui::{
    App, ElementId, FocusHandle, Global, Pixels, Window, WindowId, deferred, div, px,
};
use crate::tokens;

/// The ring's width.
pub const RING_WIDTH: Pixels = px(2.);
/// The space between the control's edge and its ring.
pub const RING_GAP: Pixels = px(2.);

/// How focus came to the focused element of each window: by the keyboard or not.
#[derive(Default)]
struct FocusOrigins(HashMap<WindowId, Origin>);

#[derive(Clone)]
struct Origin {
    focus: FocusHandle,
    keyboard: bool,
}

impl Global for FocusOrigins {}

/// Whether `handle` holds focus and got it from the keyboard (Tab, an arrow key, F6, a
/// shortcut): the condition for its focus ring. Parts call it while they render.
///
/// How focus came is noted when focus is first seen somewhere new: after every key
/// (by [`super::init`]'s keystroke observer), and whenever a part draws. What the last
/// input was then (a key or the mouse) decides, until focus moves again or
/// [`note_pointer`] says the mouse acted on it.
pub fn focus_visible(handle: &FocusHandle, window: &Window, cx: &mut App) -> bool {
    let origin = sync_focus_origin(window, cx);
    handle.is_focused(window) && origin
}

/// Note how focus came to the focused element of `window` if it is new there; whether
/// that was by the keyboard.
pub(crate) fn sync_focus_origin(window: &Window, cx: &mut App) -> bool {
    let Some(focused) = window.focused(cx) else {
        return false;
    };
    let id = window.window_handle().window_id();
    let keyboard = window.last_input_was_keyboard();
    let origins = cx.default_global::<FocusOrigins>();
    match origins.0.get(&id) {
        Some(origin) if origin.focus == focused => origin.keyboard,
        _ => {
            origins.0.insert(
                id,
                Origin {
                    focus: focused,
                    keyboard,
                },
            );
            keyboard
        }
    }
}

/// The mouse acted on what has focus in `window` (a click on a row of a focused
/// list): its ring goes until the keyboard moves focus again.
pub fn note_pointer(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if let Some(focused) = window.focused(cx) {
        cx.default_global::<FocusOrigins>().0.insert(
            id,
            Origin {
                focus: focused,
                keyboard: false,
            },
        );
    }
}

/// Record that focus moved to `handle` from the keyboard, for focus moved by code on a
/// key's behalf before the element draws (F6, a list's arrow keys).
pub(crate) fn note_keyboard(handle: &FocusHandle, window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    cx.default_global::<FocusOrigins>().0.insert(
        id,
        Origin {
            focus: handle.clone(),
            keyboard: true,
        },
    );
}

/// The focus handle of a stateless part, a Tab stop, kept in the window's element
/// state under `id` while the part draws in consecutive frames.
///
/// GPUI takes a tracked handle's Tab stop from the handle itself, not from the
/// element's `tab_index`: a part tracking a handle of its own must make it one.
pub fn part_focus(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> FocusHandle {
    keyed_focus(id, true, window, cx)
}

/// A focus handle kept in element state under `id`; a Tab stop or not.
pub(crate) fn keyed_focus(
    id: impl Into<ElementId>,
    tab_stop: bool,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    window
        .use_keyed_state(id, cx, |_, cx| cx.focus_handle().tab_stop(tab_stop))
        .read(cx)
        .clone()
}

/// Draws the focus ring around an element.
pub trait FocusRing: ParentElement + Styled + Sized {
    /// Draw the ring around this element when `visible` (from [`focus_visible`]),
    /// following its corners (`radius`, the element's own). The element must be
    /// positioned (`relative`); the ring is painted above later siblings and is not
    /// clipped by a scrolling parent, so neighbours never cut it.
    fn focus_ring(self, visible: bool, radius: Pixels, cx: &App) -> Self {
        if !visible {
            return self;
        }
        ring(
            self,
            RING_WIDTH + RING_GAP,
            radius + RING_WIDTH + RING_GAP,
            cx,
        )
    }

    /// The ring inside the element's edge instead, for a control at the window's edge
    /// (a window control), where a ring outside would be cut off.
    fn focus_ring_inset(self, visible: bool, radius: Pixels, cx: &App) -> Self {
        if !visible {
            return self;
        }
        ring(
            self,
            -RING_GAP,
            (radius - RING_GAP).max(crate::gpui::px(0.)),
            cx,
        )
    }
}

/// The ring `out` outside the element's edges (inside when negative).
fn ring<E: ParentElement>(el: E, out: Pixels, radius: Pixels, cx: &App) -> E {
    let color = tokens(cx).color.role.focus;
    el.child(
        deferred(
            div()
                .debug_selector(|| "focus-ring".into())
                .absolute()
                .top(-out)
                .left(-out)
                .right(-out)
                .bottom(-out)
                .rounded(radius)
                .border(RING_WIDTH)
                .border_color(color),
        )
        // Above popups (gpui-component's 100), so a control in a popover shows its
        // ring; below tooltips (200).
        .with_priority(RING_PRIORITY),
    )
}

/// Where rings paint among deferred draws: above popups and dialogs, below tooltips.
const RING_PRIORITY: usize = crate::gpui::base::POPUP_PRIORITY + 1;

impl<E: ParentElement + Styled + Sized> FocusRing for E {}
