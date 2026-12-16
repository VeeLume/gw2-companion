use super::TypeScale as _;
use crate::color::with_alpha;
use crate::gpui::component::input::{Input, InputState};
use crate::gpui::prelude::*;
use crate::gpui::{App, Context, Entity, Focusable as _, SharedString, Window, div, px};
use crate::{space, tokens};

/// A single-line text input state for [`TextField`]; `masked` hides the value (API
/// keys, passwords). Create it once in the owning view, not per render.
pub fn text_field_state<V>(
    placeholder: impl Into<SharedString>,
    masked: bool,
    window: &mut Window,
    cx: &mut Context<'_, V>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .masked(masked)
    })
}

/// The Svelte kit's text field: the density's control height, `input` border, ring when focused.
/// The editing engine is gpui-component's; the frame is the kit's.
#[derive(IntoElement)]
pub struct TextField {
    state: Entity<InputState>,
    disabled: bool,
}

impl TextField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            disabled: false,
        }
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let focused = self.state.focus_handle(cx).is_focused(window);
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(t.metrics.control)
            .px(space::S4)
            .rounded(t.radius_surface)
            .border_1()
            .border_color(if focused { c.ring } else { c.input })
            .bg(c.background)
            .type_body()
            .text_color(c.foreground)
            .when(focused, |el| {
                el.shadow(vec![crate::gpui::BoxShadow {
                    color: with_alpha(c.ring, 0.4),
                    offset: crate::gpui::point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: false,
                }])
            })
            .when(self.disabled, |el| el.opacity(0.5))
            .child(
                Input::new(&self.state)
                    .appearance(false)
                    .disabled(self.disabled)
                    .w_full(),
            )
    }
}
