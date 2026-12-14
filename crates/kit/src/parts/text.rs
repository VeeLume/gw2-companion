use crate::gpui::{FontWeight, Styled, px};

/// Tailwind's type scale (size and line height), the one the Svelte kit uses.
pub trait TypeScale: Styled + Sized {
    /// 12 / 16: hints, captions.
    fn type_xs(self) -> Self {
        self.text_size(px(12.)).line_height(px(16.))
    }
    /// 14 / 20: most UI text.
    fn type_sm(self) -> Self {
        self.text_size(px(14.)).line_height(px(20.))
    }
    /// 16 / 24: bar titles, body.
    fn type_base(self) -> Self {
        self.text_size(px(16.)).line_height(px(24.))
    }
    /// 18 / 28: emphasised values.
    fn type_lg(self) -> Self {
        self.text_size(px(18.)).line_height(px(28.))
    }
    /// 24 / 32: page headings.
    fn type_2xl(self) -> Self {
        self.text_size(px(24.)).line_height(px(32.))
    }
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled> TypeScale for T {}
