use super::TypeScale as _;
use crate::color::with_alpha;
use crate::gpui::component::input::{Input, InputState};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Context, Entity, Focusable as _, Hsla, SharedString, Window, div, px,
};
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

/// The kit's text field: the density's control height, the control border, the focus
/// ring when focused, the bad status's border when its value is wrong. A unit sits
/// inside on the right, muted ("h", "%", "€"); numbers take tabular figures.
///
/// The editing engine is gpui-component's; the frame is the kit's. A form's fields
/// ([`super::FormField`]) draw their text, number and money controls with it.
#[derive(IntoElement)]
pub struct TextField {
    state: Entity<InputState>,
    disabled: bool,
    unit: Option<SharedString>,
    invalid: bool,
    figures: bool,
    suffix: Option<AnyElement>,
}

impl TextField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            disabled: false,
            unit: None,
            invalid: false,
            figures: false,
            suffix: None,
        }
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// The unit of the value, inside the field on the right, muted.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }
    /// The value is wrong: the border takes the bad status's colour (the error itself
    /// is said under the field).
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
    /// An element at the right end inside the field, after the unit: the button that
    /// opens a date or time picker.
    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.suffix = Some(suffix.into_any_element());
        self
    }
    /// Tabular figures, for numbers: digits keep their place while typing.
    pub fn figures(mut self, figures: bool) -> Self {
        self.figures = figures;
        self
    }
}

/// The frame a control of a field sits in: border by state, ring when focused.
pub(crate) fn field_frame(focused: bool, invalid: bool, cx: &App) -> crate::gpui::Div {
    let t = tokens(cx);
    let role = t.color.role;
    let border = match (focused, invalid) {
        (true, _) => role.focus,
        (false, true) => role.bad.solid,
        (false, false) => role.border,
    };
    div()
        .flex()
        .w_full()
        .min_w_0()
        .items_center()
        .min_h(t.metrics.control)
        // gpui-component's input keeps its own inset on the left.
        .pl(space::S2)
        .pr(space::S8)
        .gap(space::S6)
        .rounded(t.radius_surface)
        .border_1()
        .border_color(border)
        .bg(role.ground)
        .type_body()
        .text_color(role.text)
        .when(focused, |el| el.shadow(vec![ring(role.focus)]))
}

fn ring(color: Hsla) -> crate::gpui::BoxShadow {
    crate::gpui::BoxShadow {
        color: with_alpha(color, 0.4),
        offset: crate::gpui::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: false,
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let focused = self.state.focus_handle(cx).is_focused(window);
        field_frame(focused, self.invalid, cx)
            .flex_1()
            .h(t.metrics.control)
            .when(self.figures, |el| el.type_figure())
            .when(self.disabled, |el| el.opacity(0.5))
            .child(
                Input::new(&self.state)
                    .appearance(false)
                    .disabled(self.disabled)
                    // The body role, not gpui-component's smaller input text.
                    .type_body()
                    .w_full(),
            )
            .children(
                self.unit
                    .map(|unit| div().flex_none().text_color(t.color.role.muted).child(unit)),
            )
            .children(self.suffix)
    }
}
