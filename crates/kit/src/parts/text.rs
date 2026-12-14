use crate::gpui::{FontWeight, Styled, rems};

/// Tailwind's type scale (size and line height), the one the Svelte kit uses. In rems,
/// like Tailwind: the kit sets each window's rem to the density's `unit` (16 px
/// comfortable, 14 px compact), so text follows the density as it does in the Svelte kit.
pub trait TypeScale: Styled + Sized {
    /// 12 / 16 at 16 px: hints, captions.
    fn type_xs(self) -> Self {
        self.text_size(rems(0.75)).line_height(rems(1.))
    }
    /// 14 / 20: most UI text.
    fn type_sm(self) -> Self {
        self.text_size(rems(0.875)).line_height(rems(1.25))
    }
    /// 16 / 24: bar titles, body.
    fn type_base(self) -> Self {
        self.text_size(rems(1.)).line_height(rems(1.5))
    }
    /// 18 / 28: emphasised values.
    fn type_lg(self) -> Self {
        self.text_size(rems(1.125)).line_height(rems(1.75))
    }
    /// 24 / 32: page headings.
    fn type_2xl(self) -> Self {
        self.text_size(rems(1.5)).line_height(rems(2.))
    }
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled> TypeScale for T {}
