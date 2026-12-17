//! Buttons, drawn by fill, never by outline:
//! - `Primary`: the accent fill, one per view.
//! - `Outline` (the secondary button; the name is older than the rule): the palette's
//!   quiet `control` fill, a wash that reads on every surface, `control_hover` when
//!   hovered or open. No border: its label and its fill show it is a button, and a
//!   row of outlined buttons reads as a grid of boxes.
//! - `Ghost`: no fill until hovered; for toolbars and icon buttons.
//! - `Destructive`: the bad status's fill.
//!
//! Keyboard focus draws the focus ring, the one 3:1 outline a button gets (see
//! [`crate::palette::generate`] for where outlines go).

use std::rc::Rc;

use super::{Handler, IconElement, TypeScale as _};
use crate::color::with_alpha;
use crate::gpui::component::Selectable;
use crate::gpui::prelude::*;
use crate::gpui::{
    Action, App, ClickEvent, ElementId, FocusHandle, MouseButton, Pixels, SharedString, Window, div,
};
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
/// handler); Enter and Space press it, and keyboard focus shows the kit's focus ring. A mouse press does not take focus, so
/// clicking it leaves focus where it was.
///
/// It is `Selectable`, so it can be the trigger of gpui-component's popover: selected,
/// it shows its hover fill while what it opened is open.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<IconElement>,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    loading: bool,
    done: Option<SharedString>,
    selected: bool,
    caret: bool,
    trailing: Option<crate::gpui::AnyElement>,
    focus: Option<FocusHandle>,
    tooltip: Option<(SharedString, Option<Box<dyn Action>>)>,
    label_width: Option<Pixels>,
    on_click: Option<Handler<ClickEvent>>,
}

/// How long a button shows that its action worked ([`Button::done`]) before it
/// returns to its label: the caller's timer.
pub const DONE_FOR: std::time::Duration = std::time::Duration::from_millis(1500);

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
            done: None,
            selected: false,
            caret: false,
            trailing: None,
            focus: None,
            tooltip: None,
            label_width: None,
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
    /// The action worked: a Done icon and `label` ("Saved") take the button's icon
    /// and label, appearing over `motion::MENU` (at once without motion), and it
    /// ignores clicks. The caller shows it for [`DONE_FOR`], then drops it.
    pub fn done(mut self, label: impl Into<SharedString>) -> Self {
        self.done = Some(label.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
    /// A caret after the label: the button opens a menu.
    pub fn dropdown_caret(mut self, caret: bool) -> Self {
        self.caret = caret;
        self
    }
    /// Something after the label: a count's badge.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }
    /// Track this focus handle (made a Tab stop) instead of one of its own: to focus
    /// the button from elsewhere, or to tell which of several has focus.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone().tab_stop(true));
        self
    }
    /// Keep the label at least this wide: a button whose label changes (a sort, a
    /// picked option) takes the width of its widest label, so what follows it stays.
    pub fn label_width(mut self, width: Pixels) -> Self {
        self.label_width = Some(width);
        self
    }
    /// A tooltip on hover: what the button does, for an icon-only button.
    pub fn tooltip(mut self, label: impl Into<SharedString>) -> Self {
        self.tooltip = Some((label.into(), None));
        self
    }
    /// A tooltip naming what the button does with the shortcut of `action` in key
    /// caps, read from the registry ([`crate::keyboard::tooltip`]).
    pub fn tooltip_shortcut(mut self, label: impl Into<SharedString>, action: &dyn Action) -> Self {
        self.tooltip = Some((label.into(), Some(action.boxed_clone())));
        self
    }
}

impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        // Fill, label, hover fill, hover label: no variant has an outline.
        let (bg, fg, hover_bg, hover_fg) = match self.variant {
            ButtonVariant::Primary => (
                Some(c.primary),
                c.primary_foreground,
                Some(with_alpha(c.primary, 0.9)),
                None,
            ),
            ButtonVariant::Outline => (
                Some(c.role.control),
                c.foreground,
                Some(c.role.control_hover),
                None,
            ),
            ButtonVariant::Ghost => (
                None,
                c.muted_foreground,
                Some(c.accent),
                Some(c.accent_foreground),
            ),
            ButtonVariant::Destructive => (
                Some(c.destructive),
                c.destructive_foreground,
                Some(with_alpha(c.destructive, 0.9)),
                None,
            ),
        };
        let interactive =
            !self.disabled && !self.loading && self.done.is_none() && self.on_click.is_some();
        let done = self.done.map(|label| {
            let content = div()
                .flex()
                .items_center()
                .gap(space::S6)
                .child(
                    super::icon(crate::icons::Icon::Done)
                        .size(IconSize::Control)
                        .color(fg),
                )
                .child(label);
            let duration = crate::motion::motion(cx).menu();
            if duration.is_zero() {
                content.into_any_element()
            } else {
                use crate::gpui::AnimationExt as _;
                content
                    .with_animation(
                        "kit-button-done",
                        crate::gpui::Animation::new(duration).with_easing(crate::motion::ease_out),
                        |el, delta| el.opacity(delta),
                    )
                    .into_any_element()
            }
        });
        let caret = self.caret && done.is_none();
        let trailing = self.trailing.filter(|_| done.is_none());
        let (label, icon) = if done.is_some() {
            (None, None)
        } else {
            (self.label, self.icon)
        };
        let icon = if done.is_some() {
            None
        } else if self.loading {
            Some(
                super::spinner()
                    .size(IconSize::Control)
                    .color(fg)
                    .into_any_element(),
            )
        } else {
            icon.map(|icon| icon.default_size(IconSize::Control).into_any_element())
        };
        let on_click = self.on_click;
        let own_focus = self.focus;
        let focus = interactive.then(|| match own_focus {
            Some(focus) => focus,
            None => part_focus(self.id.clone(), window, cx),
        });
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
            .map(|el| match self.size {
                ButtonSize::Chrome | ButtonSize::Field => el.h(t.metrics.control).px(space::S12),
                ButtonSize::Icon => el.size(t.metrics.control),
            })
            .when(self.disabled, |el| el.opacity(0.4))
            .when(self.selected, |el| {
                el.when_some(hover_bg, |el, bg| el.bg(bg))
                    .when_some(hover_fg, |el, fg| el.text_color(fg))
            })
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
            // Not while its menu or popover is open (selected): the tip would sit on
            // top of what the press opened.
            .when_some(
                self.tooltip.filter(|_| !self.selected),
                |el, (label, action)| {
                    el.tooltip(move |window, cx| {
                        crate::keyboard::tooltip_for(label.clone(), action.as_deref(), window, cx)
                    })
                },
            )
            .focus_ring(ring, t.radius_control, cx)
            .children(icon)
            .children(label.map(|label| {
                match self.label_width {
                    Some(width) => div()
                        .min_w(width)
                        .whitespace_nowrap()
                        .child(label)
                        .into_any_element(),
                    None => label.into_any_element(),
                }
            }))
            .children(trailing)
            .when(caret, |el| {
                el.child(
                    super::icon(crate::icons::Icon::Expand)
                        .size(IconSize::Text)
                        .color(fg),
                )
            })
            .children(done)
    }
}
