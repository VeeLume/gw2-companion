//! Room an element gets, measured in the last frame, and the width a label needs.
//!
//! GPUI has no container queries: a part that changes its layout with the room it
//! gets (record views that leave the title bar, a detail that stops fitting beside
//! its list) records its laid-out width in keyed state and redraws once when it
//! changes. The measured element must not change size with the layout it picks.

use crate::gpui::prelude::*;
use crate::gpui::{
    App, ElementId, Entity, FontWeight, Hsla, Pixels, SharedString, TextRun, Window, canvas, font,
    px,
};
use crate::tokens;

/// The width an element was laid out at in the last frame; `None` before its first.
pub(crate) struct Room(Option<Pixels>);

impl Room {
    pub(crate) fn width(&self) -> Option<Pixels> {
        self.0
    }
}

/// The room kept under `key` for the view being rendered.
pub(crate) fn room(key: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Entity<Room> {
    window.use_keyed_state(key, cx, |_, _| Room(None))
}

/// An invisible child that fills its parent and records the parent's width into
/// `room`, redrawing the window once when it changes. The parent must be `relative`.
pub(crate) fn probe(room: Entity<Room>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = bounds.size.width;
            let changed = room.update(cx, |room, _| {
                let changed = room.0.is_none_or(|old| (old - width).abs() >= px(0.5));
                room.0 = Some(width);
                changed
            });
            if changed {
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The width `text` takes in the label role (body size, semibold) in this window.
pub(crate) fn label_width(text: &SharedString, window: &Window, cx: &App) -> Pixels {
    let mut face = font(tokens(cx).font.ui);
    face.weight = FontWeight::SEMIBOLD;
    let run = TextRun {
        len: text.len(),
        font: face,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.clone(), window.rem_size(), &[run], None)
        .width
}
