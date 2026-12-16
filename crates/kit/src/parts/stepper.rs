//! The stepper: a whole number changed a step at a time, or typed.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Handler, TypeScale as _, icon};
use crate::color::with_alpha;
use crate::format::Format;
use crate::gpui::base::NumberInput as BaseNumberInput;
use crate::gpui::component::input::{Input, InputEvent, InputState, MaskPattern};
use crate::gpui::prelude::*;
use crate::gpui::{
    App, Context, ElementId, Entity, Focusable as _, Pixels, SharedString, Subscription, TextAlign,
    Window, div, px,
};
use crate::icons::{Icon, IconSize};
use crate::tokens;

/// One joined control for a whole number: minus, the value, plus, a fixed width (four
/// controls wide, so it does not jump as the value grows), as tall as any control.
/// Counts and quantities: in a row it edits the row's value in place; in an edit
/// popover it sits beside the popover's one confirm button.
///
/// The value is the app's: the stepper reports a new one ([`Self::on_change`]) and
/// shows whatever it is given. Minus and plus move it a step and are not Tab stops
/// (the value is); Up and Down step from the keyboard. A typed value is reported as
/// soon as it is a number in range, and when the field is left (or Enter is pressed)
/// one out of range is held to the range, and text that is not a number gives way
/// to the value again. Grouping follows the locale.
#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    value: i64,
    min: Option<i64>,
    max: Option<i64>,
    step: i64,
    label: Option<SharedString>,
    disabled: bool,
    on_change: Option<Handler<i64>>,
}

impl Stepper {
    pub fn new(id: impl Into<ElementId>, value: i64) -> Self {
        Self {
            id: id.into(),
            value,
            min: None,
            max: None,
            step: 1,
            label: None,
            disabled: false,
            on_change: None,
        }
    }

    /// The lowest and highest value: minus and plus stop there.
    pub fn range(mut self, min: i64, max: i64) -> Self {
        self.min = Some(min);
        self.max = Some(max.max(min));
        self
    }

    /// How far minus and plus move it (1 unless set).
    pub fn step(mut self, step: i64) -> Self {
        self.step = step.max(1);
        self
    }

    /// What a screen reader calls it when no label beside it says ("Quantity").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(&i64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The stepper's width at the current density: four controls.
    pub fn width(cx: &App) -> Pixels {
        tokens(cx).metrics.control * 4.
    }
}

/// What a stepper keeps between frames: its field, and what it reports to.
struct StepperState {
    input: Entity<InputState>,
    /// The last value the app gave, the range, and its handler, as of the last frame.
    current: Rc<RefCell<Current>>,
    _subscription: Subscription,
}

#[derive(Default)]
struct Current {
    value: i64,
    min: Option<i64>,
    max: Option<i64>,
    /// The step given to the field, once it has one.
    step: Option<i64>,
    on_change: Option<Handler<i64>>,
}

impl Current {
    fn clamp(&self, value: i64) -> i64 {
        let value = self.min.map_or(value, |min| value.max(min));
        self.max.map_or(value, |max| value.min(max))
    }

    fn in_range(&self, value: i64) -> bool {
        self.clamp(value) == value
    }

    fn report(&self, value: i64, window: &mut Window, cx: &mut App) {
        if value != self.value
            && let Some(f) = self.on_change.clone()
        {
            f(&value, window, cx);
        }
    }
}

/// The whole number in a field's text, grouping and spaces ignored.
fn parse(text: &str) -> Option<i64> {
    let digits: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '\u{2212}')
        .map(|c| if c == '\u{2212}' { '-' } else { c })
        .collect();
    digits.parse().ok()
}

impl StepperState {
    fn new(group: char, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).mask_pattern(MaskPattern::Number {
                separator: Some(group),
                fraction: None,
            })
        });
        let current = Rc::new(RefCell::new(Current::default()));
        let subscription = cx.subscribe_in(&input, window, {
            let current = current.clone();
            move |_, input, event: &InputEvent, window, cx| {
                let typed = parse(&input.read(cx).unmask_value());
                let current = current.borrow();
                match event {
                    // A number in range counts at once (steps arrive here too).
                    InputEvent::Change => {
                        if let Some(value) = typed.filter(|v| current.in_range(*v)) {
                            current.report(value, window, cx);
                        }
                    }
                    // Leaving it settles it: held to the range, or back to the value.
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        let value = typed.map_or(current.value, |v| current.clamp(v));
                        current.report(value, window, cx);
                        let text = value.to_string();
                        input.update(cx, |state, cx| state.set_value(text, window, cx));
                    }
                    InputEvent::Focus => {}
                }
            }
        });
        Self {
            input,
            current,
            _subscription: subscription,
        }
    }
}

impl RenderOnce for Stepper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let group = Format::of(cx).locale.style().group_separator();
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            StepperState::new(group, window, cx)
        });
        let (input, current) = {
            let s = state.read(cx);
            (s.input.clone(), s.current.clone())
        };
        let (min, max, step) = (self.min, self.max, self.step);
        // The field's step and range change only when the app's do: setting them
        // redraws the field.
        let unchanged = {
            let old = current.borrow();
            old.step == Some(step) && old.min == min && old.max == max
        };
        *current.borrow_mut() = Current {
            value: self.value,
            min,
            max,
            step: Some(step),
            on_change: self.on_change,
        };
        let focused = input.focus_handle(cx).is_focused(window);
        input.update(cx, |field, cx| {
            if !unchanged {
                field.set_step(Some((step as f64).into()), window, cx);
                field.set_min(min.map(|v| v as f64), window, cx);
                field.set_max(max.map(|v| v as f64), window, cx);
            }
            // The app's value shows unless the user is typing.
            if !focused && parse(&field.unmask_value()) != Some(self.value) {
                field.set_value(self.value.to_string(), window, cx);
            }
        });
        let height = t.metrics.control;
        let (edge, hovered) = super::field::field_edge(focused, false, cx);
        let cx_colors = StepColors {
            text: role.text,
            hover: role.hover,
            faint: role.faint,
        };
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .w(Stepper::width(cx))
            .h(height)
            .rounded(t.radius_surface)
            // A field (`field_edge`): the control fill, a quiet edge at rest,
            // stronger on hover, the ring when focused.
            .border_1()
            .border_color(edge)
            .hover(move |s| s.border_color(hovered))
            .bg(role.control)
            .overflow_hidden()
            .type_figure()
            .text_color(role.text)
            .when(focused, |el| {
                el.shadow(vec![crate::gpui::BoxShadow {
                    color: with_alpha(role.focus, 0.4),
                    offset: crate::gpui::point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: false,
                }])
            })
            .when(self.disabled, |el| el.opacity(0.5))
            .child(
                BaseNumberInput::new(&input)
                    .disabled(self.disabled)
                    .when_some(self.label, |el, label| el.accessibility_label(label))
                    .size_full()
                    .decrement_button(move |b| step_button(b, Icon::Remove, height, cx_colors))
                    .input(
                        Input::new(&input)
                            .appearance(false)
                            .disabled(self.disabled)
                            .type_figure()
                            .text_align(TextAlign::Center)
                            .h_full()
                            .w_full(),
                    )
                    .increment_button(move |b| step_button(b, Icon::Add, height, cx_colors)),
            )
    }
}

/// The colours a step button paints with.
#[derive(Clone, Copy)]
struct StepColors {
    text: crate::gpui::Hsla,
    hover: crate::gpui::Hsla,
    faint: crate::gpui::Hsla,
}

/// A step button: square, the control's height, the icon centred; its hover fill
/// stays inside the frame's corners; at a bound it is disabled and faint.
fn step_button(
    button: crate::gpui::base::Button,
    glyph: Icon,
    height: Pixels,
    colors: StepColors,
) -> crate::gpui::base::Button {
    button
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(height - px(2.))
        .h_full()
        .text_color(colors.text)
        .hover(move |s| s.bg(colors.hover))
        .styles(move |styles| styles.disabled(move |s| s.text_color(colors.faint)))
        .child(icon(glyph).size(IconSize::Text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, TestAppContext, VisualTestContext};
    use std::cell::Cell;

    /// A view holding a quantity, shown by a stepper from 0 to 50 in fives.
    struct Host {
        value: Rc<Cell<i64>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let value = self.value.clone();
            div().size_full().p(px(10.)).flex().items_start().child(
                div().debug_selector(|| "stepper".into()).child(
                    Stepper::new("quantity", self.value.get())
                        .range(0, 50)
                        .step(5)
                        .on_change(cx.listener(move |_, v: &i64, _, cx| {
                            value.set(*v);
                            cx.notify();
                        })),
                ),
            )
        }
    }

    fn window(start: i64, cx: &mut TestAppContext) -> (Rc<Cell<i64>>, &mut VisualTestContext) {
        cx.update(|cx| {
            crate::init(cx);
            crate::motion::set_enabled(false, cx);
        });
        let value = Rc::new(Cell::new(start));
        let (_, vcx) = cx.add_window_view({
            let value = value.clone();
            move |window, cx| {
                let view = cx.new(|_| Host { value });
                crate::gpui::component::Root::new(view, window, cx)
            }
        });
        vcx.simulate_resize(gpui::size(px(600.), px(400.)));
        settle(vcx);
        (value, vcx)
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..2 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
    }

    fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
        cx.simulate_click(gpui::point(px(x), px(y)), gpui::Modifiers::default());
        settle(cx);
    }

    #[test]
    fn typed_numbers_read_past_grouping() {
        assert_eq!(parse("1,450"), Some(1450));
        assert_eq!(parse("1.450"), Some(1450));
        assert_eq!(parse("\u{2212}20"), Some(-20));
        assert_eq!(parse("ten"), None);
    }

    /// One joined control of fixed width: minus at its start, plus at its end, each
    /// a step, held to the range.
    #[gpui::test]
    fn minus_and_plus_step_within_the_range(cx: &mut TestAppContext) {
        let (value, cx) = window(45, cx);
        let bounds = cx.debug_bounds("stepper").expect("drawn");
        let width = cx.update(|_, cx| Stepper::width(cx));
        assert_eq!(bounds.size.width, width, "a fixed width");
        let (y, left, right) = (
            f32::from(bounds.center().y),
            f32::from(bounds.left()) + 8.,
            f32::from(bounds.right()) - 8.,
        );
        click(cx, right, y);
        assert_eq!(value.get(), 50);
        click(cx, right, y);
        assert_eq!(value.get(), 50, "held to the range");
        click(cx, left, y);
        assert_eq!(value.get(), 45);
    }

    #[gpui::test]
    fn a_typed_value_counts_and_leaving_holds_it_to_the_range(cx: &mut TestAppContext) {
        let (value, cx) = window(10, cx);
        let bounds = cx.debug_bounds("stepper").expect("drawn");
        click(cx, bounds.center().x.into(), bounds.center().y.into());
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("30");
        settle(cx);
        assert_eq!(value.get(), 30, "a number in range counts at once");
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("80");
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert_eq!(value.get(), 50, "Enter holds it to the range");
        cx.simulate_keystrokes("up");
        settle(cx);
        assert_eq!(value.get(), 50);
        cx.simulate_keystrokes("down");
        settle(cx);
        assert_eq!(value.get(), 45, "Down steps");
    }
}
