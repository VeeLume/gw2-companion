use std::sync::{Arc, LazyLock};

use crate::gpui::{App, FontFeatures, FontWeight, Styled, rems};

/// OpenType tabular figures: every digit the same width, so numbers line up in columns
/// and do not shift as they change.
pub fn tabular_figures() -> FontFeatures {
    static TNUM: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TNUM.clone()
}

/// The type roles, in rems: each window's rem is the density's text unit (13 px
/// compact, 14 px comfortable), so every role follows the density. Sizes below are at
/// comfortable.
///
/// - `type_caption`: 12 / 16, hints, captions, a fact's label.
/// - `type_body`: 14 / 20, most text.
/// - `type_label`: body, semibold: control text, a row's label, a group's header;
///   written in sentence case, never uppercased.
/// - `type_figure`: body with tabular figures, for numbers.
/// - `type_heading`: 16 / 22, semibold: bar and section titles.
/// - `type_title`: 20 / 28, semibold, in the title face (an app's display face, if it
///   set one): a page's title.
///
/// `type_xs` to `type_2xl` are the earlier Tailwind-named sizes, kept for older views:
/// each is now the size of the role it was used for, without its weight.
pub trait TypeScale: Styled + Sized {
    /// 12 / 16 at comfortable.
    fn type_caption(self) -> Self {
        self.text_size(rems(12. / 14.)).line_height(rems(16. / 14.))
    }
    /// 14 / 20 at comfortable: the rem itself.
    fn type_body(self) -> Self {
        self.text_size(rems(1.)).line_height(rems(20. / 14.))
    }
    /// Body, semibold.
    fn type_label(self) -> Self {
        self.type_body().semibold()
    }
    /// Body with tabular figures.
    fn type_figure(self) -> Self {
        self.type_body().font_features(tabular_figures())
    }
    /// 16 / 22 at comfortable, semibold.
    fn type_heading(self) -> Self {
        self.text_size(rems(16. / 14.))
            .line_height(rems(22. / 14.))
            .semibold()
    }
    /// 20 / 28 at comfortable, semibold, in the title face.
    fn type_title(self, cx: &App) -> Self {
        self.text_size(rems(20. / 14.))
            .line_height(rems(2.))
            .semibold()
            .font_family(crate::tokens(cx).font.title_face())
    }
    /// The interface face and body text: put it on a window's root so everything
    /// inside inherits them.
    fn type_root(self, cx: &App) -> Self {
        self.font_family(crate::tokens(cx).font.ui).type_body()
    }

    /// Caption size.
    fn type_xs(self) -> Self {
        self.type_caption()
    }
    /// Body size.
    fn type_sm(self) -> Self {
        self.type_body()
    }
    /// Heading size.
    fn type_base(self) -> Self {
        self.text_size(rems(16. / 14.)).line_height(rems(22. / 14.))
    }
    /// An emphasised value: 18 / 24 at comfortable.
    fn type_lg(self) -> Self {
        self.text_size(rems(18. / 14.)).line_height(rems(24. / 14.))
    }
    /// Title size.
    fn type_2xl(self) -> Self {
        self.text_size(rems(20. / 14.)).line_height(rems(2.))
    }
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled> TypeScale for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, StyleRefinement, Styled, px};

    struct Probe(StyleRefinement);
    impl Styled for Probe {
        fn style(&mut self) -> &mut StyleRefinement {
            &mut self.0
        }
    }

    fn size_px(probe: &mut Probe, rem: f32) -> f32 {
        let size = probe.text_style().font_size.expect("size set");
        f32::from(size.to_pixels(px(rem)))
    }

    #[test]
    fn caption_is_12_on_16_at_comfortable() {
        let mut probe = Probe(StyleRefinement::default()).type_caption();
        assert!((size_px(&mut probe, 14.) - 12.).abs() < 0.01);
        let line = probe.text_style().line_height.expect("line height set");
        let line = line.to_pixels(px(14.).into(), px(14.));
        assert!((f32::from(line) - 16.).abs() < 0.01);
    }

    #[test]
    fn roles_follow_the_rem() {
        let mut body = Probe(StyleRefinement::default()).type_body();
        assert_eq!(size_px(&mut body, 13.), 13.);
        assert_eq!(size_px(&mut body, 14.), 14.);
    }

    #[test]
    fn figures_are_tabular_and_labels_semibold() {
        let mut figure = Probe(StyleRefinement::default()).type_figure();
        let features = figure.text_style().font_features.clone().expect("features");
        assert!(features.tag_value_list().contains(&("tnum".into(), 1)));
        let mut label = Probe(StyleRefinement::default()).type_label();
        assert_eq!(label.text_style().font_weight, Some(FontWeight::SEMIBOLD));
    }

    #[gpui::test]
    fn titles_use_the_display_face(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            crate::fonts::set_display_face("Lekton", Vec::new(), cx).unwrap();
            let mut title = Probe(StyleRefinement::default()).type_title(cx);
            assert_eq!(
                title.text_style().font_family.as_ref().map(|f| f.as_ref()),
                Some("Lekton")
            );
        });
    }
}
