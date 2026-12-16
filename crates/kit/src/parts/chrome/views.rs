use std::rc::Rc;

use super::measure::label_width;
use crate::gpui::prelude::*;
use crate::gpui::{App, ElementId, Pixels, SharedString, Window, div, px};
use crate::parts::{Handler, TypeScale as _};
use crate::{space, tokens};

/// One view of a record: Overview, Orders, Notes.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordView {
    pub id: SharedString,
    pub label: SharedString,
}

impl RecordView {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Where a record's views go: in the title bar's centre while they fit there, in a
/// toolbar row under it when they do not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewsPlacement {
    TitleBar,
    Toolbar,
}

impl ViewsPlacement {
    /// The title bar while views `needed` wide fit the `room` its centre has; the title
    /// bar too while the room is not measured yet (the first frame).
    pub fn for_room(needed: Pixels, room: Option<Pixels>) -> Self {
        match room {
            Some(room) if needed > room => Self::Toolbar,
            _ => Self::TitleBar,
        }
    }
}

/// A tab's inset on each side of its label, border included.
const TAB_INSET: Pixels = px(13.);
/// The gap between two tabs.
const TAB_GAP: Pixels = space::S4;

/// How wide tabs with labels this wide are side by side.
pub fn tabs_width(labels: impl IntoIterator<Item = Pixels>) -> Pixels {
    let mut total = px(0.);
    let mut count = 0;
    for label in labels {
        total += label + TAB_INSET * 2.;
        count += 1;
    }
    if count > 1 {
        total += TAB_GAP * (count - 1) as f32;
    }
    total
}

/// A record's views as tabs: the selected one in the text colour over an accent
/// line, the others muted. [`super::AppFrame`] puts them in the title bar while they
/// fit and in a toolbar row under it when they do not.
#[derive(IntoElement)]
pub struct RecordViews {
    id: ElementId,
    views: Vec<RecordView>,
    selected: Option<SharedString>,
    on_select: Option<Handler<SharedString>>,
}

impl RecordViews {
    pub fn new(id: impl Into<ElementId>, views: Vec<RecordView>) -> Self {
        Self {
            id: id.into(),
            views,
            selected: None,
            on_select: None,
        }
    }

    pub fn selected(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }

    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// The width the tabs take side by side in `window`.
    pub fn width(&self, window: &Window, cx: &App) -> Pixels {
        tabs_width(self.views.iter().map(|v| label_width(&v.label, window, cx)))
    }
}

impl RenderOnce for RecordViews {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let on_select = self.on_select;
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .gap(TAB_GAP)
            .children(self.views.into_iter().enumerate().map(|(ix, view)| {
                let selected = self.selected.as_ref() == Some(&view.id);
                let id = view.id.clone();
                let on_select = on_select.clone();
                div()
                    .id(("record-view", ix))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(t.metrics.control)
                    .px(TAB_INSET - px(1.))
                    .rounded(t.radius_control)
                    .border_1()
                    .border_color(crate::gpui::transparent_black())
                    .type_label()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .occlude()
                    .tab_index(0)
                    .focus_visible(move |s| s.border_color(r.focus))
                    .text_color(if selected { r.text } else { r.muted })
                    .hover(move |s| s.bg(r.hover).text_color(r.text))
                    .when_some(on_select, move |el, f| {
                        el.on_click(move |_, window, cx| f(&id, window, cx))
                    })
                    .child(view.label)
                    .when(selected, |el| {
                        el.child(
                            div()
                                .absolute()
                                .bottom(px(-1.))
                                .left(space::S12)
                                .right(space::S12)
                                .h(space::S2)
                                .rounded(px(1.))
                                .bg(r.accent),
                        )
                    })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_take_their_labels_insets_and_gaps() {
        assert_eq!(tabs_width([]), px(0.));
        assert_eq!(tabs_width([px(50.)]), px(76.));
        // 3 labels of 50, each with 26 of inset, two gaps of 4.
        assert_eq!(tabs_width([px(50.); 3]), px(236.));
    }

    #[test]
    fn views_stay_in_the_title_bar_while_they_fit() {
        let needed = tabs_width([px(60.), px(48.), px(40.)]);
        assert_eq!(
            ViewsPlacement::for_room(needed, Some(px(400.))),
            ViewsPlacement::TitleBar
        );
        assert_eq!(
            ViewsPlacement::for_room(needed, Some(needed)),
            ViewsPlacement::TitleBar,
            "exactly fitting is fitting"
        );
        assert_eq!(
            ViewsPlacement::for_room(needed, Some(needed - px(1.))),
            ViewsPlacement::Toolbar
        );
        assert_eq!(
            ViewsPlacement::for_room(needed, None),
            ViewsPlacement::TitleBar,
            "before the first measure"
        );
    }
}
