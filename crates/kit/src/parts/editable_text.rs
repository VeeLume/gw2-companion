//! A name edited where it stands: rename in place.

use super::TypeScale as _;
use crate::color::with_alpha;
use crate::gpui::component::input::{Input, InputEvent, InputState};
use crate::gpui::prelude::*;
use crate::gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    SharedString, Subscription, Window, div, px,
};
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer};
use crate::l10n::kt;
use crate::{space, tokens};

/// What an [`EditableText`] tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditableTextEvent {
    /// The user saved a new text (Enter, or leaving the field): store it.
    Saved(SharedString),
}

/// The type role the text is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextRole {
    /// A label: a row's name.
    #[default]
    Label,
    /// A heading: a pane's or a section's title.
    Heading,
}

/// A name the user renames where it stands, never in a dialog: the text itself
/// becomes a field of the same size and role, with the whole name selected. Enter
/// saves, Esc restores the name, leaving the field saves (as the Explorer does). An
/// empty name is not saved: the old one comes back.
///
/// It is a Tab stop showing the focus ring; Enter or F2 starts editing, as does a
/// click. Hovered, it shows the hover fill (reaching past the text's start, so the
/// text keeps its place) and a Rename tooltip. A menu's Rename calls [`Self::edit`].
///
/// An entity: create it once (`cx.new(|cx| EditableText::new(name, cx))`), subscribe
/// to [`EditableTextEvent::Saved`], and give it the stored name again with
/// [`Self::set_value`] when that changes elsewhere.
pub struct EditableText {
    value: SharedString,
    role: TextRole,
    focus: FocusHandle,
    editing: Option<Editing>,
}

struct Editing {
    input: Entity<InputState>,
    _subscription: Subscription,
}

impl EventEmitter<EditableTextEvent> for EditableText {}

/// How far gpui-component's input sets its text in from its start edge.
const INPUT_INSET: crate::gpui::Pixels = px(10.);

/// The narrowest the field gets while editing: room to type a name.
const EDIT_MIN_WIDTH: crate::gpui::Pixels = px(240.);

impl Focusable for EditableText {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EditableText {
    pub fn new(value: impl Into<SharedString>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            value: value.into(),
            role: TextRole::Label,
            focus: cx.focus_handle().tab_stop(true),
            editing: None,
        }
    }

    /// Draw it in this role (a label unless set).
    pub fn role(mut self, role: TextRole) -> Self {
        self.role = role;
        self
    }

    /// The text as last saved or given.
    pub fn value(&self) -> &SharedString {
        &self.value
    }

    /// Whether it is a field right now.
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    /// Show `value` (saved elsewhere); an edit in progress keeps what is typed.
    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<'_, Self>) {
        self.value = value.into();
        cx.notify();
    }

    /// Turn the text into a field holding it, all selected, and focus it.
    pub fn edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editing.is_some() {
            return;
        }
        let value = self.value.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.save(window, cx),
                InputEvent::Change | InputEvent::Focus => {}
            });
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.editing = Some(Editing {
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Save what the field holds, if it is a new, non-empty name, and show the text.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let typed = editing.input.read(cx).value().trim().to_string();
        let refocus = editing.input.focus_handle(cx).is_focused(window);
        if !typed.is_empty() && typed != self.value.as_ref() {
            self.value = typed.into();
            cx.emit(EditableTextEvent::Saved(self.value.clone()));
        }
        if refocus {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Drop the edit: the text shows the name it had.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editing.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let m = event.keystroke.modifiers;
        if m.control || m.alt || m.platform || m.shift {
            return;
        }
        match (self.editing.is_some(), event.keystroke.key.as_str()) {
            (true, "escape") => self.cancel(window, cx),
            (false, "enter" | "f2") => self.edit(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for EditableText {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let height = t.metrics.control;
        let styled = |el: crate::gpui::Stateful<crate::gpui::Div>| match self.role {
            TextRole::Label => el.type_label(),
            TextRole::Heading => el.type_heading(),
        };
        let base = div()
            .id("editable-text")
            .flex()
            .items_center()
            .min_w_0()
            .h(height)
            .on_key_down(cx.listener(Self::on_key));
        if let Some(editing) = &self.editing {
            // The field takes the text's place: same height, same role, the text at
            // the same x (the field's inset matches the text's).
            let focused = editing.input.focus_handle(cx).is_focused(window);
            return styled(base)
                // It grows into the room its row gives it, and has room to type in.
                .flex_1()
                .min_w(EDIT_MIN_WIDTH)
                // The field's text starts where the name's did: its frame reaches past
                // that by gpui-component's own inset and the border.
                .ml(-(INPUT_INSET + px(1.)))
                .pr(space::S2)
                .rounded(t.radius_control)
                .border_1()
                .border_color(role.focus)
                .bg(role.ground)
                .when(focused, |el| {
                    el.shadow(vec![crate::gpui::BoxShadow {
                        color: with_alpha(role.focus, 0.4),
                        offset: crate::gpui::point(px(0.), px(0.)),
                        blur_radius: px(0.),
                        spread_radius: px(2.),
                        inset: false,
                    }])
                })
                .child(
                    Input::new(&editing.input)
                        .appearance(false)
                        .map(styled_input(self.role))
                        .w_full(),
                )
                .into_any_element();
        }
        let ring = focus_visible(&self.focus, window, cx);
        styled(base)
            .relative()
            .track_focus(&self.focus)
            .tab_index(0)
            .px(space::S8)
            // The text keeps its place: the inset sits outside the text's start edge.
            .ml(-space::S8)
            .rounded(t.radius_control)
            .cursor_pointer()
            .hover(move |s| s.bg(role.hover))
            .on_mouse_down(MouseButton::Left, |_, window, cx| note_pointer(window, cx))
            .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx)))
            .tooltip({
                let label: SharedString = kt!(cx, "kit-rename").into();
                move |window, cx| crate::keyboard::tooltip_for(label.clone(), None, window, cx)
            })
            .focus_ring(ring, t.radius_control, cx)
            .child(div().min_w_0().truncate().child(self.value.clone()))
            .into_any_element()
    }
}

/// The field's text in the same role as the text it replaces.
fn styled_input(role: TextRole) -> impl FnOnce(Input) -> Input {
    move |input| match role {
        TextRole::Label => input.type_label(),
        TextRole::Heading => input.type_heading(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, TestAppContext, VisualTestContext};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn window(
        cx: &mut TestAppContext,
    ) -> (
        Entity<EditableText>,
        Rc<RefCell<Vec<SharedString>>>,
        &mut VisualTestContext,
    ) {
        cx.update(|cx| {
            crate::init(cx);
            crate::motion::set_enabled(false, cx);
        });
        let saved = Rc::new(RefCell::new(Vec::new()));
        let slot = Rc::new(RefCell::new(None));
        let (_, vcx) = cx.add_window_view({
            let (saved, slot) = (saved.clone(), slot.clone());
            move |window, cx| {
                let text = cx.new(|cx| EditableText::new("Workshop restock", cx));
                cx.subscribe(&text, move |_, _, event: &EditableTextEvent, _| {
                    let EditableTextEvent::Saved(name) = event;
                    saved.borrow_mut().push(name.clone());
                })
                .detach();
                *slot.borrow_mut() = Some(text.clone());
                crate::gpui::component::Root::new(text, window, cx)
            }
        });
        let text = slot.borrow().clone().expect("built");
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        (text, saved, vcx)
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn enter_saves_the_new_name(cx: &mut TestAppContext) {
        let (text, saved, cx) = window(cx);
        text.update_in(cx, |t, window, cx| t.edit(window, cx));
        settle(cx);
        assert!(text.read_with(cx, |t, _| t.is_editing()));
        cx.simulate_input("Spring list");
        cx.simulate_keystrokes("enter");
        settle(cx);
        text.read_with(cx, |t, _| {
            assert!(!t.is_editing());
            assert_eq!(t.value().as_ref(), "Spring list");
        });
        assert_eq!(saved.borrow().as_slice(), ["Spring list"]);
    }

    #[gpui::test]
    fn esc_restores_the_name(cx: &mut TestAppContext) {
        let (text, saved, cx) = window(cx);
        text.update_in(cx, |t, window, cx| t.edit(window, cx));
        settle(cx);
        cx.simulate_input("Something else");
        cx.simulate_keystrokes("escape");
        settle(cx);
        text.read_with(cx, |t, _| {
            assert!(!t.is_editing());
            assert_eq!(t.value().as_ref(), "Workshop restock");
        });
        assert!(saved.borrow().is_empty(), "nothing saved");
        let focus = text.read_with(cx, |t, _| t.focus.clone());
        assert!(
            cx.update(|window, _| focus.is_focused(window)),
            "focus back on the name"
        );
    }

    #[gpui::test]
    fn an_empty_name_is_not_saved_and_f2_starts_editing(cx: &mut TestAppContext) {
        let (text, saved, cx) = window(cx);
        let focus = text.read_with(cx, |t, _| t.focus.clone());
        cx.update(|window, cx| focus.focus(window, cx));
        settle(cx);
        cx.simulate_keystrokes("f2");
        settle(cx);
        assert!(text.read_with(cx, |t, _| t.is_editing()));
        cx.simulate_keystrokes("backspace enter");
        settle(cx);
        assert_eq!(
            text.read_with(cx, |t, _| t.value().clone()).as_ref(),
            "Workshop restock"
        );
        assert!(saved.borrow().is_empty());
    }
}
