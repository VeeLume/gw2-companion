//! Sheets: a side panel over the content, for detail or a longer form; and, on a
//! phone's width, the bottom sheets menus and popovers open as.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::OverlayKind;
use crate::gpui::component::{Placement, WindowExt as _};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, MouseDownEvent, Pixels, SharedString,
    Window, canvas, div, px,
};
use crate::parts::TypeScale as _;
use crate::{radius, space, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

static NEXT_SHEET: AtomicU64 = AtomicU64::new(0);

/// A side sheet: a panel at the window's right edge, over the content, with a title
/// naming what it shows.
///
/// It does not dim the window, and a click outside does not close it unless the app
/// says so ([`Self::dismiss_on_outside_click`]): the content beside it stays usable.
/// Esc closes it and focus returns to what opened it.
#[derive(Clone)]
pub struct Sheet {
    title: SharedString,
    content: Option<Build>,
    width: Pixels,
    dismiss_outside: bool,
}

impl Sheet {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            content: None,
            width: px(360.),
            dismiss_outside: false,
        }
    }

    /// Its content, built on every frame it draws: create entities before opening.
    pub fn content<E: IntoElement>(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Rc::new(move |window, cx| {
            build(window, cx).into_any_element()
        }));
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    /// Whether a press beside it (on the content it leaves usable) closes it; no
    /// unless set. A press that closes a menu or popover opened from it does not.
    pub fn dismiss_on_outside_click(mut self, dismiss: bool) -> Self {
        self.dismiss_outside = dismiss;
        self
    }

    /// Open it, closing any other overlay.
    pub fn open(self, window: &mut Window, cx: &mut App) {
        claim_sheet(window, cx);
        let spec = Rc::new(self);
        window.open_sheet_at(Placement::Right, cx, move |sheet, window, cx| {
            let role = tokens(cx).color.role;
            sheet
                .title(div().type_heading().child(spec.title.clone()))
                .size(spec.width)
                .resizable(false)
                .overlay(false)
                .overlay_closable(false)
                .bg(role.overlay)
                .text_color(role.text)
                .border_color(role.divider)
                .rounded_l(radius::PANEL)
                .p(space::S16)
                .when(spec.dismiss_outside, |s| {
                    s.child(press_outside(|bounds, position| position.x < bounds.left()))
                })
                .when_some(spec.content.clone(), |s, build| s.child(build(window, cx)))
        });
    }
}

/// An empty element over the sheet's body that closes the sheet on a press `outside`
/// it. `outside` gets the body's bounds (the sheet's width, its border aside) and
/// where the press landed. The sheet's own surface takes no listener of the kit's,
/// so the body stands for it.
fn press_outside(
    outside: impl Fn(Bounds<Pixels>, crate::gpui::Point<Pixels>) -> bool + 'static,
) -> impl IntoElement {
    let outside = std::rc::Rc::new(outside);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let outside = outside.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && outside(bounds, event.position)
                    && super::press_may_dismiss(window, cx)
                    && window.has_active_sheet(cx)
                {
                    window.close_sheet(cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

fn claim_sheet(window: &mut Window, cx: &mut App) {
    let key = ElementId::NamedInteger(
        "kit-sheet".into(),
        NEXT_SHEET.fetch_add(1, Ordering::Relaxed),
    );
    super::claim(
        OverlayKind::Sheet,
        key,
        |window, cx| {
            if window.has_active_sheet(cx) {
                window.close_sheet(cx);
            }
        },
        window,
        cx,
    );
}

/// Open `content` as a bottom sheet of `height`: how a menu or popover opens on a
/// phone's width. A click outside it closes it when `dismiss_outside`, as it would the
/// menu or popover; it does not dim the window.
pub(crate) fn open_bottom_sheet(
    kind: OverlayKind,
    height: Pixels,
    dismiss_outside: bool,
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    claim_sheet(window, cx);
    tracing::trace!(?kind, "opening as a bottom sheet");
    window.open_sheet_at(Placement::Bottom, cx, move |sheet, window, cx| {
        let role = tokens(cx).color.role;
        sheet
            .size(height)
            .resizable(false)
            .overlay(false)
            .overlay_closable(false)
            .bg(role.overlay)
            .text_color(role.text)
            .border_color(role.divider)
            .rounded_t(radius::PANEL)
            .p(space::S8)
            .child(
                div()
                    .id("bottom-sheet")
                    .size_full()
                    .when(dismiss_outside, |d| {
                        d.on_mouse_down_out(|_, window, cx| {
                            if window.has_active_sheet(cx) {
                                window.close_sheet(cx);
                            }
                        })
                    })
                    .child(content(window, cx)),
            )
    });
}
