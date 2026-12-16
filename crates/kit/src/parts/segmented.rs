use super::{Handler, TypeScale as _};
use crate::gpui::prelude::*;
use crate::gpui::{App, ElementId, SharedString, Window, div, px};
use crate::{space, tokens};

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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let on_change = self.on_change;
        let current = self.selected;
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .p(space::S2)
            .rounded(t.radius_surface)
            .border_1()
            .border_color(c.input)
            .children(self.options.into_iter().enumerate().map(|(i, option)| {
                let selected = option.value == current;
                let on_change = on_change.clone();
                let value = option.value;
                div()
                    .id(i)
                    .flex()
                    .items_center()
                    .px(space::S12)
                    // The control height less the padding and the 1 px border.
                    .h(t.metrics.control - space::S4 - px(2.))
                    .rounded(t.radius_control)
                    .type_label()
                    .cursor_pointer()
                    .when(selected, |el| {
                        el.bg(c.primary).text_color(c.primary_foreground)
                    })
                    .when(!selected, |el| {
                        el.text_color(c.muted_foreground)
                            .hover(move |s| s.text_color(c.foreground))
                    })
                    .when_some(on_change.filter(|_| !selected), move |el, f| {
                        el.on_click(move |_, window, cx| f(&value, window, cx))
                    })
                    .child(option.label)
            }))
    }
}
