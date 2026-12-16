//! Popovers: a small surface below a button, for a date picker or a short form.

use std::rc::Rc;

use super::{Emphasis, OverlayKind, is_compact, overlay_button};
use crate::gpui::component::popover::Popover;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ElementId, FocusHandle, Pixels, SharedString, Window, px};
use crate::{radius, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A button that opens a popover below it; on a phone's width, a bottom sheet.
///
/// A click outside or Esc closes it, and focus returns to the button.
#[derive(IntoElement)]
pub struct PopoverButton {
    id: ElementId,
    label: SharedString,
    focus: Option<FocusHandle>,
    content: Build,
    sheet_height: Pixels,
}

impl PopoverButton {
    /// `content` is built on every frame the popover draws: create its entities before.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        content: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            focus: None,
            content: Rc::new(move |window, cx| content(window, cx).into_any_element()),
            sheet_height: px(320.),
        }
    }

    /// Give the button this focus handle (to focus it from elsewhere).
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// The bottom sheet's height on a phone's width (320 px unless set).
    pub fn sheet_height(mut self, height: Pixels) -> Self {
        self.sheet_height = height;
        self
    }
}

impl RenderOnce for PopoverButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let content = self.content;
        let trigger = overlay_button(self.id.clone(), self.label, Emphasis::Secondary, cx)
            .when_some(self.focus, |b, focus| b.track_focus(&focus));
        if is_compact(window) {
            let height = self.sheet_height;
            return trigger
                .on_click(move |_, window, cx| {
                    let content = content.clone();
                    super::sheet::open_bottom_sheet(
                        OverlayKind::Popover,
                        height,
                        move |window, cx| content(window, cx),
                        window,
                        cx,
                    );
                })
                .into_any_element();
        }
        let key = ElementId::Name(format!("kit-popover-{:?}", self.id).into());
        let release_key = key.clone();
        Popover::new(key.clone())
            .trigger(trigger)
            .bg(t.color.role.overlay)
            .text_color(t.color.role.text)
            .rounded(radius::SURFACE)
            .p(t.metrics.padding)
            .on_open_change(move |open, window, cx| {
                if !*open {
                    super::release(&release_key, window, cx);
                }
            })
            .content(move |_, window, cx| {
                // Claimed while it draws: the same key again changes nothing, and the
                // first frame closes whatever else was open.
                let state = cx.entity().downgrade();
                super::claim(
                    OverlayKind::Popover,
                    key.clone(),
                    move |window, cx| {
                        if let Some(state) = state.upgrade() {
                            state.update(cx, |state, cx| state.dismiss(window, cx));
                        }
                    },
                    window,
                    cx,
                );
                content(window, cx)
            })
            .into_any_element()
    }
}
