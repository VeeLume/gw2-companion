use std::rc::Rc;

use super::Handler;
use crate::gpui::prelude::*;
use crate::gpui::{App, ElementId, MouseButton, Window, div, px};
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer, part_focus};
use crate::{space, tokens};

/// The Svelte kit's `Switch` (36 x 20): stateless, it reports the requested value.
/// A Tab stop while it can act; Enter or Space flips it, keyboard focus shows the
/// focus ring, and a mouse press flips it without taking focus.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    checked: bool,
    disabled: bool,
    on_change: Option<Handler<bool>>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            disabled: false,
            on_change: None,
        }
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn on_change(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = tokens(cx).color;
        let checked = self.checked;
        let interactive = !self.disabled && self.on_change.is_some();
        let focus = interactive.then(|| part_focus(self.id.clone(), window, cx));
        let ring = focus
            .as_ref()
            .is_some_and(|focus| focus_visible(focus, window, cx));
        div()
            .id(self.id)
            .when_some(focus, |el, focus| {
                el.track_focus(&focus).tab_index(0).on_mouse_down(
                    MouseButton::Left,
                    |_, window, cx| {
                        window.prevent_default();
                        note_pointer(window, cx);
                    },
                )
            })
            .focus_ring(ring, px(10.), cx)
            .relative()
            .flex_none()
            .w(px(36.))
            .h(px(20.))
            .rounded_full()
            .border_1()
            .map(|el| {
                if checked {
                    el.bg(c.primary).border_color(c.primary)
                } else {
                    // Off, the track's fill is quieter than 3:1 and the thumb's place
                    // in it is the state: the outline is what shows it (3:1).
                    el.bg(c.muted).border_color(c.role.border)
                }
            })
            .when(self.disabled, |el| el.opacity(0.5))
            .when(interactive, |el| el.cursor_pointer())
            .when_some(self.on_change.filter(|_| interactive), move |el, f| {
                el.on_click(move |_, window, cx| f(&!checked, window, cx))
            })
            .child(
                div()
                    .absolute()
                    .top(space::S2)
                    .left(if checked { px(18.) } else { space::S2 })
                    .size(px(14.))
                    .rounded_full()
                    .bg(if checked {
                        c.primary_foreground
                    } else {
                        c.background
                    }),
            )
    }
}
