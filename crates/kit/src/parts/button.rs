use std::rc::Rc;

use super::{Handler, IconElement, TypeScale as _};
use crate::color::with_alpha;
use crate::gpui::prelude::*;
use crate::gpui::{App, ClickEvent, ElementId, MouseButton, SharedString, Window, div};
use crate::icons::IconSize;
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer, part_focus};
use crate::{space, tokens};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Primary,
    Outline,
    Ghost,
    Destructive,
}

/// Every size is the density's control height (30 px compact, 36 px comfortable), so a
/// button sits level with a text field and fits a bar: `chrome` and `field` differ in
/// name only, kept for the places that say which they mean; `icon` is a square.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    #[default]
    Chrome,
    Field,
    Icon,
}

/// The Svelte kit's `Button`: four variants, three sizes, 40 % opacity when disabled.
/// While `loading`, a spinner takes the icon's place, the label stays, and it ignores
/// clicks: the button says what is running, not "Saving…".
///
/// It is a Tab stop while it can act (not disabled, not loading, with a click
/// handler); Enter and Space press it, and keyboard focus shows the kit's focus ring.
/// A mouse press does not take focus, so clicking it leaves focus where it was.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<IconElement>,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    loading: bool,
    on_click: Option<Handler<ClickEvent>>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: Some(label.into()),
            icon: None,
            variant: ButtonVariant::Primary,
            size: ButtonSize::Chrome,
            disabled: false,
            loading: false,
            on_click: None,
        }
    }

    /// A square icon-only button (ghost by default).
    pub fn icon_only(id: impl Into<ElementId>, icon: IconElement) -> Self {
        Self {
            label: None,
            icon: Some(icon),
            variant: ButtonVariant::Ghost,
            size: ButtonSize::Icon,
            ..Self::new(id, "")
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }
    /// Drawn at [`IconSize::Control`] unless the icon was given a size.
    pub fn icon(mut self, icon: IconElement) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let (bg, fg, border, hover_bg, hover_fg) = match self.variant {
            ButtonVariant::Primary => (
                Some(c.primary),
                c.primary_foreground,
                None,
                Some(with_alpha(c.primary, 0.9)),
                None,
            ),
            ButtonVariant::Outline => (
                Some(c.background),
                c.foreground,
                Some(c.input),
                Some(c.muted),
                None,
            ),
            ButtonVariant::Ghost => (
                None,
                c.muted_foreground,
                None,
                Some(c.accent),
                Some(c.accent_foreground),
            ),
            ButtonVariant::Destructive => (
                Some(c.destructive),
                c.destructive_foreground,
                None,
                Some(with_alpha(c.destructive, 0.9)),
                None,
            ),
        };
        let interactive = !self.disabled && !self.loading && self.on_click.is_some();
        let icon = if self.loading {
            Some(
                super::spinner()
                    .size(IconSize::Control)
                    .color(fg)
                    .into_any_element(),
            )
        } else {
            self.icon
                .map(|icon| icon.default_size(IconSize::Control).into_any_element())
        };
        let on_click = self.on_click;
        let focus = interactive.then(|| part_focus(self.id.clone(), window, cx));
        let ring = focus
            .as_ref()
            .is_some_and(|focus| focus_visible(focus, window, cx));
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(space::S6)
            .rounded(t.radius_control)
            .type_label()
            .text_color(fg)
            .when_some(bg, |el, bg| el.bg(bg))
            .when_some(border, |el, border| el.border_1().border_color(border))
            .map(|el| match self.size {
                ButtonSize::Chrome | ButtonSize::Field => el.h(t.metrics.control).px(space::S12),
                ButtonSize::Icon => el.size(t.metrics.control),
            })
            .when(self.disabled, |el| el.opacity(0.4))
            .when(interactive, |el| {
                el.cursor_pointer().hover(move |style| {
                    let style = match hover_bg {
                        Some(bg) => style.bg(bg),
                        None => style,
                    };
                    match hover_fg {
                        Some(fg) => style.text_color(fg),
                        None => style,
                    }
                })
            })
            .when_some(focus, |el, focus| {
                el.track_focus(&focus)
                    .tab_index(0)
                    // A press does not move focus to the button.
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        note_pointer(window, cx);
                    })
            })
            .when_some(on_click.filter(|_| interactive), |el, f| {
                el.on_click(move |event, window, cx| f(event, window, cx))
            })
            .focus_ring(ring, t.radius_control, cx)
            .children(icon)
            .children(self.label)
    }
}
