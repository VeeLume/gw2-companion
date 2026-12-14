use std::rc::Rc;

use super::{Handler, TypeScale as _};
use crate::gpui::prelude::*;
use crate::gpui::{App, ElementId, SharedString, Window, div, px};
use crate::tokens;

#[derive(Clone, Debug)]
pub struct SegmentedOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl SegmentedOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// The Svelte kit's `Segmented`: a bordered group whose selected option is filled with
/// the primary colour. Stateless: it reports the value the user picked.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    options: Vec<SegmentedOption>,
    selected: SharedString,
    on_change: Option<Handler<SharedString>>,
}

impl Segmented {
    pub fn new(
        id: impl Into<ElementId>,
        options: Vec<SegmentedOption>,
        selected: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            options,
            selected: selected.into(),
            on_change: None,
        }
    }
    pub fn on_change(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let on_change = self.on_change;
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .p(px(2.))
            .rounded(t.radius_lg)
            .border_1()
            .border_color(c.input)
            .children(self.options.into_iter().enumerate().map(|(i, option)| {
                let selected = option.value == self.selected;
                let on_change = on_change.clone();
                let value = option.value.clone();
                div()
                    .id(i)
                    .flex()
                    .items_center()
                    .px(px(12.))
                    .h(t.metrics.target - px(8.))
                    .rounded(t.radius_md)
                    .type_sm()
                    .medium()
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
