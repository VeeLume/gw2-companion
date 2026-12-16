//! Overlays: what opens over a view. Menus (from a button, and on right click), dialogs,
//! toasts, popovers and sheets, on gpui-component's menu, context menu, dialog,
//! notification, popover and sheet, drawn with the kit's tokens and held to one set of
//! rules:
//!
//! - One overlay at a time: opening a menu, popover, dialog or sheet closes the one that
//!   was open. Toasts are not overlays in this sense: they stand beside whatever is open.
//! - Esc always closes the overlay and gives focus back to what opened it.
//! - Whether a click outside closes it is the app's choice per overlay
//!   (`dismiss_on_outside_click`). By default it closes menus, popovers and dialogs
//!   without input (a question: the click means the other choice); it never closes a
//!   dialog with input (it would be lost) or a sheet (the content beside it stays
//!   usable) unless the app says so.
//! - Only dialogs dim the window behind them, with the palette's scrim
//!   (`role.scrim`).
//! - Buttons carry verbs ("Delete 3 orders", "Keep them"), never OK and Cancel.
//! - In a menu, the destructive item comes last, after a separator, in the bad status's
//!   text colour; items show their shortcut on the right and a check when they toggle.
//! - On a phone's width ([`crate::Breakpoint::Compact`]) menus and popovers open as
//!   bottom sheets.
//!
//! Popovers and dialogs share one anatomy: the density's padding around (16 px, 12 px
//! compact); a title (`type_heading`), 4 px to its sentence (muted body), 12 px to the
//! content (fields full width), 16 px to the buttons, right-aligned 8 px apart with the
//! action last. A popover is 280 to 360 px wide ([`POPOVER_WIDTH`]), a dialog 400 to
//! 520 px ([`DIALOG_WIDTH`]).
//!
//! Destructive actions go through [`Removal`]: the app declares per action how it is
//! guarded ([`Guard::Undo`] or [`Guard::Confirm`]), the kit runs the flow.
//!
//! Surfaces are the overlay role (`role.overlay`) with a soft shadow; menus and
//! popovers have the surface radius, dialogs and sheets the panel radius. Motion is
//! [`crate::motion`]'s `MENU`, `TOAST` and `PANE`, and none when motion is off.
//!
//! [`init`] (run by [`crate::init`]) binds the keys: Shift+F10 and the Menu key open
//! the focused element's context menu; Ctrl+Alt+T focuses the latest toast
//! ([`FocusToast`]), where Enter runs its action and Esc dismisses it.

mod dialog;
mod guard;
mod menu;
mod popover;
mod sheet;
mod toast;

pub use dialog::Dialog;
pub use guard::{Guard, Removal};
pub use menu::{Menu, MenuButton, MenuEntry, MenuItem, context_menu};
pub use popover::PopoverButton;
pub use sheet::Sheet;
pub(crate) use toast::toast_has_focus;
pub use toast::{
    FocusToast, Toast, ToastAct, ToastDismiss, ToastEnd, act_on_latest_toast, dismiss_toasts,
    focus_latest_toast, toast_count,
};

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::rc::Rc;

use crate::gpui::component::button::{
    Button, ButtonCustomVariant, ButtonVariant, ButtonVariants as _,
};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Div, ElementId, Global, KeyBinding, Pixels, SharedString, Window, WindowId,
    div, px,
};
use crate::parts::TypeScale as _;
use crate::{Breakpoint, radius, space, tokens};

/// How wide a popover is: 320 px unless the app sets another width in this range.
pub const POPOVER_WIDTH: RangeInclusive<Pixels> = px(280.)..=px(360.);
/// How wide a dialog is: 440 px unless the app sets another width in this range.
pub const DIALOG_WIDTH: RangeInclusive<Pixels> = px(400.)..=px(520.);

/// `width` held to `range`.
pub(crate) fn clamp_width(width: Pixels, range: &RangeInclusive<Pixels>) -> Pixels {
    width.clamp(*range.start(), *range.end())
}

/// Whether menus and popovers open as bottom sheets in `window` (a phone's width).
pub(crate) fn as_bottom_sheet(window: &Window) -> bool {
    Breakpoint::of(window).is_compact()
}

/// Whether a press outside an overlay that is not modal (a sheet, a detail pane) may
/// close it: not while a popup (a menu, a popover, a select's list) or a dialog is
/// open, which the press is for.
pub(crate) fn press_may_dismiss(window: &mut Window, cx: &mut App) -> bool {
    use crate::gpui::component::WindowExt as _;
    !crate::gpui::component::GlobalState::is_in_deferred_context(cx)
        && !window.has_active_dialog(cx)
}

/// Something run on a press: an action, or closing an overlay.
pub(crate) type Step = Rc<dyn Fn(&mut Window, &mut App)>;

/// One of an overlay's buttons: a verb ("Delete 3 orders", "Keep them", "Rename",
/// "Apply"), never OK or Cancel. Every button closes its overlay, then runs its action.
#[derive(Clone)]
pub struct OverlayAction {
    pub(crate) label: SharedString,
    pub(crate) emphasis: Emphasis,
    pub(crate) on_press: Option<Step>,
}

impl OverlayAction {
    pub fn new(label: impl Into<SharedString>, emphasis: Emphasis) -> Self {
        Self {
            label: label.into(),
            emphasis,
            on_press: None,
        }
    }

    pub fn on_press(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }
}

/// The overlays' one anatomy, inside the surface's padding: the title, 4 px to its
/// sentence, 12 px to the content (full width), 16 px to the buttons (right-aligned,
/// 8 px apart, in the order given: the other choice first, the action last). Each part
/// is optional; the space before a part is there only when something comes before it.
pub(crate) fn anatomy(
    title: Option<SharedString>,
    body: Option<SharedString>,
    content: Option<AnyElement>,
    buttons: Vec<AnyElement>,
    cx: &App,
) -> Div {
    let role = tokens(cx).color.role;
    let head = (title.is_some() || body.is_some()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(space::S4)
            .children(title.map(|t| div().type_heading().child(t)))
            .children(body.map(|b| div().type_body().text_color(role.muted).child(b)))
    });
    let above_content = head.is_some();
    let above_buttons = above_content || content.is_some();
    div()
        .flex()
        .flex_col()
        .w_full()
        .children(head)
        .children(content.map(|content| {
            div()
                .flex()
                .flex_col()
                .w_full()
                .when(above_content, |d| d.mt(space::S12))
                .child(content)
        }))
        .when(!buttons.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space::S8)
                    .when(above_buttons, |d| d.mt(space::S16))
                    .children(buttons),
            )
        })
}

/// Bind the overlays' keys and set gpui-component's overlay settings the kit decides.
/// Run by [`crate::init`].
pub fn init(cx: &mut App) {
    use crate::keyboard::{GENERAL, Shortcut, bind};
    // The Menu key opens a context menu as Shift+F10 does (gpui-component binds that).
    cx.bind_keys([KeyBinding::new(
        "menu",
        crate::gpui::component::menu::ShowContextMenu,
        None,
    )]);
    bind(
        [
            Shortcut::new(FocusToast, "ctrl-alt-t", "Go to the latest message")
                .group(GENERAL)
                .description(
                    "Move focus to the newest toast; Enter runs its action, Esc closes it.",
                )
                .palette(false),
        ],
        cx,
    );
    toast::init(cx);
    let theme = crate::gpui::component::Theme::global_mut(cx);
    // The kit draws no title bar of gpui-component's, so sheets start at the top.
    theme.sheet.margin_top = px(0.);
    theme.notification.width = px(360.);
}

/// Which kind of overlay is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayKind {
    Menu,
    Popover,
    Dialog,
    Sheet,
}

type CloseFn = Rc<dyn Fn(&mut Window, &mut App)>;

struct OpenOverlay {
    kind: OverlayKind,
    /// Tells a reopened overlay from another: the same menu rebuilt does not close itself.
    key: ElementId,
    close: CloseFn,
}

/// The overlay open in each window.
#[derive(Default)]
struct OpenOverlays(HashMap<WindowId, OpenOverlay>);

impl Global for OpenOverlays {}

/// Record that `kind` (named `key`) opened in `window`, closing the overlay that was
/// open before, if it is another one. `close` closes the new one; it must do nothing
/// when that is already closed. Call it before opening the new overlay: the old one
/// closes at once, so its focus return lands before the new one takes focus.
pub(crate) fn claim(
    kind: OverlayKind,
    key: impl Into<ElementId>,
    close: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let key = key.into();
    let id = window.window_handle().window_id();
    let previous = cx.default_global::<OpenOverlays>().0.insert(
        id,
        OpenOverlay {
            kind,
            key: key.clone(),
            close: Rc::new(close),
        },
    );
    if let Some(previous) = previous.filter(|p| p.key != key) {
        tracing::trace!(closing = ?previous.kind, opening = ?kind, "one overlay at a time");
        (previous.close)(window, cx);
    }
}

/// Forget the overlay `key` if it is the one recorded as open (it closed itself).
pub(crate) fn release(key: &ElementId, window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let overlays = cx.default_global::<OpenOverlays>();
    if overlays.0.get(&id).is_some_and(|open| &open.key == key) {
        overlays.0.remove(&id);
    }
}

/// The kind of overlay the kit last opened in `window`, if it has not been closed
/// through the kit since. An overlay closed by the user (Esc, a click outside) may
/// still be named here until the next one opens.
pub fn open_overlay(window: &Window, cx: &App) -> Option<OverlayKind> {
    cx.try_global::<OpenOverlays>()?
        .0
        .get(&window.window_handle().window_id())
        .map(|open| open.kind)
}

/// Close whatever overlay the kit opened in `window`.
pub fn close_overlay(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if let Some(open) = cx.default_global::<OpenOverlays>().0.remove(&id) {
        (open.close)(window, cx);
    }
}

/// How a button in an overlay weighs: the one action, a destructive one, or the other
/// choice (keep, close).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Emphasis {
    #[default]
    Primary,
    Destructive,
    Secondary,
}

/// A focusable button in the kit's geometry (the density's control height, control
/// corners, a verb for its label), for overlays, where keyboard focus must reach every
/// action. gpui-component's button, so Tab, Enter and Space work on it.
pub fn overlay_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    emphasis: Emphasis,
    cx: &App,
) -> Button {
    let t = tokens(cx);
    let button = Button::new(id)
        .label(label)
        .h(t.metrics.control)
        .px(space::S12)
        .rounded(radius::CONTROL);
    match emphasis {
        Emphasis::Primary => button.primary(),
        // A solid fill in the bad status's colour, its label on it.
        Emphasis::Destructive => {
            let bad = t.color.role.bad;
            button
                .with_variant(ButtonVariant::Custom(
                    ButtonCustomVariant::new(cx)
                        .color(bad.solid)
                        .foreground(bad.on_solid)
                        .hover(crate::color::with_alpha(bad.solid, 0.9))
                        .active(bad.solid),
                ))
                // The custom variant tints its colour at rest; the action is solid.
                .bg(bad.solid)
        }
        Emphasis::Secondary => button.outline(),
    }
}

#[cfg(test)]
mod tests;
