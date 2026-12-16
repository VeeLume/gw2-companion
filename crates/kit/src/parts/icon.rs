use crate::gpui::assets::IconName;
use crate::gpui::{App, Hsla, IntoElement, Pixels, RenderOnce, Styled, Window, px, svg};

/// A Lucide icon from the bundled set, in the current text colour unless coloured.
#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: Pixels,
    color: Option<Hsla>,
}

/// A 16 px icon; `.size(px(20.))` for nav and list icons, as the Svelte kit uses.
pub fn icon(name: IconName) -> Icon {
    Icon {
        name,
        size: px(16.),
        color: None,
    }
}

impl Icon {
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        svg()
            .path(self.name.path())
            .size(self.size)
            .flex_none()
            .text_color(color)
    }
}
