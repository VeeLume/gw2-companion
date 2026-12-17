use super::{Handler, TypeScale as _};
use crate::gpui::prelude::*;
use crate::gpui::{
    App, ElementId, FocusHandle, KeyDownEvent, MouseButton, SharedString, Window, div, px,
};
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer};
use crate::{space, tokens};

/// Where the keyboard is in a [`Segmented`] while it has focus.
struct SegmentedKeys {
    focus: FocusHandle,
    /// The option the ring is on; the selected one until an arrow moves it.
    cursor: Option<usize>,
}

/// One choice in a [`Segmented`]: the value it stands for and its label.
#[derive(Clone, Debug)]
pub struct SegmentedOption<T> {
    pub value: T,
    pub label: SharedString,
}

impl<T> SegmentedOption<T> {
    pub fn new(value: T, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
        }
    }
}

/// The Svelte kit's `Segmented`: a bordered group whose selected option is filled with
/// the primary colour, as tall as any control. Stateless and typed: it reports the
/// value the user picked.
///
/// A value or a setting (a theme, a density, a unit), never navigation: a page's
/// views are sub pages in the sidebar ([`super::NavItem::sub_pages`]), a record's
/// views are its tabs ([`super::RecordViews`]).
///
/// The group is one Tab stop. Left and Right (Home, End) move the keyboard's ring
/// between the options, Enter or Space picks the ringed one. A mouse press picks
/// without taking focus.
#[derive(IntoElement)]
pub struct Segmented<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<SegmentedOption<T>>,
    selected: T,
    on_change: Option<Handler<T>>,
}

impl<T: Clone + PartialEq + 'static> Segmented<T> {
    pub fn new(id: impl Into<ElementId>, options: Vec<SegmentedOption<T>>, selected: T) -> Self {
        Self {
            id: id.into(),
            options,
            selected,
            on_change: None,
        }
    }
    pub fn on_change(mut self, f: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(std::rc::Rc::new(f));
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for Segmented<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let on_change = self.on_change;
        let current = self.selected;
        let keys = window.use_keyed_state(self.id.clone(), cx, |_, cx| SegmentedKeys {
            focus: cx.focus_handle().tab_stop(true),
            cursor: None,
        });
        let focus = keys.read(cx).focus.clone();
        let ring = focus_visible(&focus, window, cx);
        let selected_ix = self.options.iter().position(|o| o.value == current);
        if !focus.is_focused(window) {
            keys.update(cx, |k, _| k.cursor = None);
        }
        let cursor = keys.read(cx).cursor.or(selected_ix).unwrap_or(0);
        let values: Vec<T> = self.options.iter().map(|o| o.value.clone()).collect();
        let count = values.len();
        let radius = t.radius_control;
        let on_key = {
            let keys = keys.clone();
            let on_change = on_change.clone();
            let current = current.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let m = event.keystroke.modifiers;
                if count == 0 || m.control || m.alt || m.platform {
                    return;
                }
                let next = match event.keystroke.key.as_str() {
                    "left" | "up" => cursor.saturating_sub(1),
                    "right" | "down" => (cursor + 1).min(count - 1),
                    "home" => 0,
                    "end" => count - 1,
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if values[cursor] != current
                            && let Some(f) = &on_change
                        {
                            f(&values[cursor], window, cx);
                        }
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                keys.update(cx, |k, cx| {
                    k.cursor = Some(next);
                    cx.notify();
                });
            }
        };
        div()
            .id(self.id)
            .track_focus(&focus)
            .tab_index(0)
            .on_key_down(on_key)
            .flex()
            .flex_none()
            .p(space::S2)
            // Concentric with the selected option's corners: its radius plus the
            // padding and the border between them, so the frame's inset reads the
            // same along the edges and around the corners.
            .rounded(radius + space::S2 + px(1.))
            // Drawn by fill, not outline: the selected option's accent shows the
            // choice. The border stays, clear, so the geometry above holds.
            .bg(c.role.control)
            .border_1()
            .border_color(crate::gpui::transparent_black())
            .children(self.options.into_iter().enumerate().map(|(i, option)| {
                let selected = option.value == current;
                let on_change = on_change.clone();
                let value = option.value;
                div()
                    .id(i)
                    .relative()
                    .flex()
                    .items_center()
                    .px(space::S12)
                    // The control height less the padding and the 1 px border.
                    .h(t.metrics.control - space::S4 - px(2.))
                    .rounded(radius)
                    .type_label()
                    .cursor_pointer()
                    .when(selected, |el| {
                        el.bg(c.primary).text_color(c.primary_foreground)
                    })
                    .when(!selected, |el| {
                        el.text_color(c.muted_foreground)
                            .hover(move |s| s.text_color(c.foreground).bg(c.role.control))
                    })
                    // A press picks without taking focus.
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        note_pointer(window, cx);
                    })
                    .when_some(on_change.filter(|_| !selected), move |el, f| {
                        el.on_click(move |_, window, cx| f(&value, window, cx))
                    })
                    .focus_ring(ring && i == cursor, radius, cx)
                    .child(option.label)
            }))
    }
}
