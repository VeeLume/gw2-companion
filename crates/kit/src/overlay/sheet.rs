//! Sheets: a side panel over the content, for detail or a longer form; and, on a
//! phone's width, the bottom sheets menus and popovers open as.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::OverlayKind;
use crate::gpui::component::{Placement, WindowExt as _};
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ElementId, Pixels, SharedString, Window, div, px};
use crate::parts::TypeScale as _;
use crate::{radius, space, tokens};

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

static NEXT_SHEET: AtomicU64 = AtomicU64::new(0);

/// A side sheet: a panel at the window's right edge, over the content, with a title
/// naming what it shows.
///
/// It does not dim the window and a click outside does not close it: the content
/// beside it stays usable. Esc closes it and focus returns to what opened it.
#[derive(Clone)]
pub struct Sheet {
    title: SharedString,
    content: Option<Build>,
    width: Pixels,
}

impl Sheet {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            content: None,
            width: px(360.),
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
                .when_some(spec.content.clone(), |s, build| s.child(build(window, cx)))
        });
    }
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
/// phone's width. A click outside it closes it, as it would the menu or popover;
/// it does not dim the window.
pub(crate) fn open_bottom_sheet(
    kind: OverlayKind,
    height: Pixels,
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
                    .on_mouse_down_out(|_, window, cx| {
                        if window.has_active_sheet(cx) {
                            window.close_sheet(cx);
                        }
                    })
                    .child(content(window, cx)),
            )
    });
}
