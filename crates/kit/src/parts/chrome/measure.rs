//! The width text needs, measured with the window's text system: a control that
//! keeps the width of its widest label, tokens that may not fit their field.

use crate::gpui::{App, FontWeight, Hsla, Pixels, SharedString, TextRun, Window, font};
use crate::tokens;

/// The width `text` takes in the label role (body size, semibold) in this window.
pub(crate) fn label_width(text: &SharedString, window: &Window, cx: &App) -> Pixels {
    text_width(text, 1., FontWeight::SEMIBOLD, window, cx)
}

/// The width `text` takes in the interface face at `size` rems and `weight`.
pub(crate) fn text_width(
    text: &SharedString,
    size: f32,
    weight: FontWeight,
    window: &Window,
    cx: &App,
) -> Pixels {
    let mut face = font(tokens(cx).font.ui);
    face.weight = weight;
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
        .shape_line(text.clone(), window.rem_size() * size, &[run], None)
        .width
}
