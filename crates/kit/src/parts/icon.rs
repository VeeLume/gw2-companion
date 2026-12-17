use crate::gpui::assets::IconName;
use crate::gpui::{App, Hsla, IntoElement, RenderOnce, SharedString, Styled, Window, svg};
use crate::icons::{self, Icon, IconSize, IconWeight};
use crate::tokens;

/// What a part draws as its icon: a kit [`Icon`], or a Lucide [`IconName`] (served as
/// its Phosphor equivalent where there is one, see [`crate::icons`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnyIcon {
    Kit(Icon),
    Lucide(IconName),
}

impl AnyIcon {
    /// The asset path that draws it in `weight`. A Lucide icon without a Phosphor
    /// equivalent has only its Lucide weight.
    pub fn path(self, weight: IconWeight) -> SharedString {
        match self {
            Self::Kit(icon) => icon.path(weight),
            Self::Lucide(name) => {
                icons::lucide_as_phosphor(name, weight).map_or_else(|| name.path(), Into::into)
            }
        }
    }
}

impl From<Icon> for AnyIcon {
    fn from(icon: Icon) -> Self {
        Self::Kit(icon)
    }
}

impl From<IconName> for AnyIcon {
    fn from(name: IconName) -> Self {
        Self::Lucide(name)
    }
}

/// An icon element, in the current text colour unless coloured.
#[derive(IntoElement)]
pub struct IconElement {
    icon: AnyIcon,
    weight: IconWeight,
    size: Option<IconSize>,
    color: Option<Hsla>,
}

/// An icon: [`IconSize::Text`] (16 px) on its own; parts that hold one (buttons, nav,
/// settings list) draw it at [`IconSize::Control`] unless it was given a size.
pub fn icon(icon: impl Into<AnyIcon>) -> IconElement {
    IconElement {
        icon: icon.into(),
        weight: IconWeight::Regular,
        size: None,
        color: None,
    }
}

impl IconElement {
    /// An [`IconSize`], or exact pixels: `.size(IconSize::Control)`, `.size(px(24.))`.
    pub fn size(mut self, size: impl Into<IconSize>) -> Self {
        self.size = Some(size.into());
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
    pub fn weight(mut self, weight: IconWeight) -> Self {
        self.weight = weight;
        self
    }
    /// The fill weight: the selected nav item, status icons.
    pub fn fill(self) -> Self {
        self.weight(IconWeight::Fill)
    }
    /// The size a part draws it at unless the caller chose one.
    pub(crate) fn default_size(mut self, size: IconSize) -> Self {
        self.size.get_or_insert(size);
        self
    }
}

impl RenderOnce for IconElement {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        let size = self.size.unwrap_or_default().px(tokens(cx).density);
        svg()
            .path(self.icon.path(self.weight))
            .size(size)
            .flex_none()
            .text_color(color)
    }
}
