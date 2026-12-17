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
//! - A menu or popover opened from a control opens by that control at every width, a
//!   phone's too: a bottom sheet would put it far from the finger that opened it. A
//!   context menu, opened at a spot in the content, opens as a bottom sheet on a
//!   phone's width ([`crate::Breakpoint::Compact`]).
//!
//! Dialogs keep the full anatomy: the density's padding around (16 px, 12 px compact);
//! a title (`type_heading`), 4 px to its sentence (muted body), 12 px to the content
//! (fields full width), 16 px to the buttons, right-aligned 8 px apart with the action
//! last. A dialog is 400 to 520 px wide ([`DIALOG_WIDTH`]). A button that may be
//! refused (a save that checks its input) keeps the dialog open
//! ([`OverlayAction::on_submit`]).
//!
//! Popovers are smaller and hold their content closely (`metrics.overlay`, 6 px). A summary or small form takes the same anatomy, 280 to 360
//! px wide ([`POPOVER_WIDTH`]). An edit popover ([`PopoverButton::confirm`]) hugs its
//! control: no title repeating its trigger, no sentence unless it adds something,
//! one confirm button on the control's line or Enter, and Esc or a click outside to
//! cancel. Editing in place comes first: a name becomes its own input
//! ([`crate::parts::EditableText`]), a quantity in a row gets its stepper in the row
//! ([`crate::parts::Stepper`]).
//!
//! Every popup anchored to a control (menus, popovers, pickers, the notification
//! center, the search's facet panel) opens by one rule ([`placement`]): below it with
//! one gap ([`POPOVER_GAP`]), above only when it fits only there; its edge on the
//! control's start edge, or its end edge when the start has no room; never clamped in
//! between, never over the control.
//!
//! Insets follow what a surface holds, the space around it the same as between its
//! parts: rows (a menu's items, the facet panel's choices) 4 px, since each row
//! carries its own padding; controls and text (a popover, an edit, a picker) the
//! density's `metrics.overlay`, 6 px in both densities, which is also the space
//! between an edit's controls.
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
pub mod placement;
mod popover;
mod sheet;
mod toast;

pub use dialog::Dialog;
pub use guard::{Guard, Removal};
pub(crate) use menu::AnchoredMenu;
pub use menu::{Menu, MenuButton, MenuEntry, MenuItem, context_menu};
pub use placement::{
    Edge, POPOVER_GAP, Placement, RING, WINDOW_MARGIN, place, right_to_left, widest,
};
pub use popover::PopoverButton;
pub use sheet::Sheet;
pub(crate) use toast::{Detail, toast_has_focus};
pub use toast::{
    FocusToast, Toast, ToastAct, ToastDismiss, ToastEnd, act_on_latest_toast, dismiss_toasts,
    focus_latest_toast, toast_count,
};

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::rc::Rc;

use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Div, ElementId, Global, KeyBinding, Pixels, SharedString, Window, WindowId,
    div, px,
};
use crate::parts::TypeScale as _;
use crate::{Breakpoint, space, tokens};

/// How wide a popover is: 320 px unless the app sets another width in this range.
pub const POPOVER_WIDTH: RangeInclusive<Pixels> = px(280.)..=px(360.);
/// How wide a dialog is: 440 px unless the app sets another width in this range.
pub const DIALOG_WIDTH: RangeInclusive<Pixels> = px(400.)..=px(520.);

/// `width` held to `range`.
pub(crate) fn clamp_width(width: Pixels, range: &RangeInclusive<Pixels>) -> Pixels {
    width.clamp(*range.start(), *range.end())
}

/// Whether context menus open as bottom sheets in `window` (a phone's width).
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

/// What a pressed overlay button does with its overlay ([`OverlayAction::on_submit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterPress {
    /// The action is done: the overlay closes.
    Close,
    /// The action was refused (a save whose values are wrong): the overlay stays
    /// open, with its input, so the user can fix it. The app closes it later with
    /// [`close_overlay`] if it finishes elsewhere.
    StayOpen,
}

/// Something run on a press that decides whether its overlay closes.
pub(crate) type Submit = Rc<dyn Fn(&mut Window, &mut App) -> AfterPress>;

/// One of an overlay's buttons: a verb ("Delete 3 orders", "Keep them", "Rename",
/// "Apply"), never OK or Cancel. A button closes its overlay, then runs its action
/// ([`Self::on_press`]); one that may be refused runs first and decides
/// ([`Self::on_submit`]).
#[derive(Clone)]
pub struct OverlayAction {
    pub(crate) label: SharedString,
    pub(crate) emphasis: Emphasis,
    pub(crate) on_press: Option<Step>,
    pub(crate) on_submit: Option<Submit>,
}

impl OverlayAction {
    pub fn new(label: impl Into<SharedString>, emphasis: Emphasis) -> Self {
        Self {
            label: label.into(),
            emphasis,
            on_press: None,
            on_submit: None,
        }
    }

    /// Run `f` once the overlay has closed.
    pub fn on_press(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }

    /// Run `f` while the overlay is still open, and close it only when `f` says
    /// [`AfterPress::Close`]: a save that checks its input keeps the dialog open, with
    /// what the user typed, when it refuses ([`AfterPress::StayOpen`]). Replaces
    /// [`Self::on_press`].
    pub fn on_submit(mut self, f: impl Fn(&mut Window, &mut App) -> AfterPress + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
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
    use crate::l10n::kt;
    // The Menu key opens a context menu as Shift+F10 does (gpui-component binds that).
    cx.bind_keys([KeyBinding::new(
        "menu",
        crate::gpui::component::menu::ShowContextMenu,
        None,
    )]);
    bind(
        [
            Shortcut::new(FocusToast, "ctrl-alt-t", kt!(cx, "kit-shortcut-toast"))
                .group(GENERAL)
                .description(kt!(cx, "kit-shortcut-toast-description"))
                .palette(false),
        ],
        cx,
    );
    // Its name follows the locale.
    crate::l10n::observe_app(cx, |cx| {
        let (name, description) = (
            kt!(cx, "kit-shortcut-toast"),
            kt!(cx, "kit-shortcut-toast-description"),
        );
        crate::keyboard::rename(&FocusToast, name, Some(description.into()), cx);
    })
    .detach();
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

/// The overlays open in each window: at most one sheet or dialog, and at most one
/// popup (a menu or popover), which may stand over the sheet it was opened from.
#[derive(Default)]
struct OpenOverlays(HashMap<WindowId, Layers>);

#[derive(Default)]
struct Layers {
    /// A sheet or a dialog.
    base: Option<OpenOverlay>,
    /// A menu or a popover.
    popup: Option<OpenOverlay>,
}

impl Global for OpenOverlays {}

impl OverlayKind {
    /// A menu or popover: anchored to a control, it may open over a sheet without
    /// closing it.
    fn is_popup(self) -> bool {
        matches!(self, OverlayKind::Menu | OverlayKind::Popover)
    }
}

/// Record that `kind` (named `key`) opened in `window`, closing the overlay that was
/// open before, if it is another one. A menu or popover closes the menu or popover that
/// was open, and leaves a sheet open (it may have been opened from the sheet: a date
/// field's calendar, a select's list); a sheet or dialog closes everything. `close`
/// closes the new one; it must do nothing when that is already closed. Call it before
/// opening the new overlay: the old one closes at once, so its focus return lands
/// before the new one takes focus.
pub(crate) fn claim(
    kind: OverlayKind,
    key: impl Into<ElementId>,
    close: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let key = key.into();
    let id = window.window_handle().window_id();
    let open = OpenOverlay {
        kind,
        key: key.clone(),
        close: Rc::new(close),
    };
    let layers = cx.default_global::<OpenOverlays>().0.entry(id).or_default();
    let mut closing = Vec::new();
    if kind.is_popup() {
        closing.extend(layers.popup.replace(open));
    } else {
        closing.extend(layers.popup.take());
        closing.extend(layers.base.replace(open));
    }
    for previous in closing.into_iter().filter(|p| p.key != key) {
        tracing::trace!(closing = ?previous.kind, opening = ?kind, "one overlay at a time");
        (previous.close)(window, cx);
    }
}

/// Forget the overlay `key` if it is one recorded as open (it closed itself).
pub(crate) fn release(key: &ElementId, window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let overlays = cx.default_global::<OpenOverlays>();
    if let Some(layers) = overlays.0.get_mut(&id) {
        if layers.popup.as_ref().is_some_and(|open| &open.key == key) {
            layers.popup = None;
        }
        if layers.base.as_ref().is_some_and(|open| &open.key == key) {
            layers.base = None;
        }
    }
}

/// The kind of overlay the kit last opened in `window` (a popup over a sheet names the
/// popup), if it has not been closed through the kit since. An overlay closed by the
/// user (Esc, a click outside) may still be named here until the next one opens.
pub fn open_overlay(window: &Window, cx: &App) -> Option<OverlayKind> {
    let layers = cx
        .try_global::<OpenOverlays>()?
        .0
        .get(&window.window_handle().window_id())?;
    layers
        .popup
        .as_ref()
        .or(layers.base.as_ref())
        .map(|open| open.kind)
}

/// Close whatever overlays the kit opened in `window`: a popup and the sheet or
/// dialog under it.
pub fn close_overlay(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if let Some(layers) = cx.default_global::<OpenOverlays>().0.remove(&id) {
        for open in layers.popup.into_iter().chain(layers.base) {
            (open.close)(window, cx);
        }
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

impl Emphasis {
    /// The kit button variant that draws it: primary, destructive (the bad status's
    /// solid fill) or outline.
    pub fn variant(self) -> crate::parts::ButtonVariant {
        use crate::parts::ButtonVariant;
        match self {
            Emphasis::Primary => ButtonVariant::Primary,
            Emphasis::Destructive => ButtonVariant::Destructive,
            Emphasis::Secondary => ButtonVariant::Outline,
        }
    }
}

/// An overlay's button: the kit's [`crate::parts::Button`] in the emphasis's variant,
/// a Tab stop with the focus ring.
pub(crate) fn action_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    emphasis: Emphasis,
) -> crate::parts::Button {
    crate::parts::Button::new(id, label).variant(emphasis.variant())
}

// Named `tests.rs`, as the UI text check knows test files by.
#[cfg(test)]
#[path = "anchor/tests.rs"]
mod anchor_tests;
#[cfg(test)]
#[path = "click/tests.rs"]
mod click_tests;
#[cfg(test)]
mod tests;
