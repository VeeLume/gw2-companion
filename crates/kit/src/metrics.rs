//! Sizes: the density sets, the spacing scale and the corner radii.
//!
//! A density is a whole set of metrics the user picks; parts read their heights and
//! insets from it and never take sizes of their own. Spacing between and inside parts
//! comes from one scale on a 2 px grid ([`space`]), nothing between its steps. Corners
//! go by the size of what they round, not by density ([`radius`]).

use crate::gpui::{Pixels, px};

/// Compact (the default: a desktop tool, mouse first) or comfortable (more room).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Density {
    Comfortable,
    #[default]
    Compact,
}

/// One density's set: everything a part sizes itself by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Body text size, and each window's rem: the type roles are in rems, so text
    /// follows the density.
    pub unit: Pixels,
    /// Height of a control: button, text field, segmented, select.
    pub control: Pixels,
    /// Height of a list row with two lines (title over a caption).
    pub list_row: Pixels,
    /// Height of a one-line table or data row.
    pub table_row: Pixels,
    /// Height of a nav rail item.
    pub nav_item: Pixels,
    /// A page's inset, and a card's.
    pub padding: Pixels,
    /// The gap between blocks of a page.
    pub gap: Pixels,
    /// Height of a bar: the header over a list or a detail page.
    pub title_bar: Pixels,
    /// The same as `control`, under its earlier name.
    pub target: Pixels,
}

impl Density {
    pub fn metrics(self) -> Metrics {
        match self {
            Self::Compact => Metrics {
                unit: px(13.),
                control: px(30.),
                list_row: px(42.),
                table_row: px(30.),
                nav_item: px(30.),
                padding: space::S12,
                gap: space::S8,
                title_bar: px(34.),
                target: px(30.),
            },
            Self::Comfortable => Metrics {
                unit: px(14.),
                control: px(36.),
                list_row: px(52.),
                table_row: px(36.),
                nav_item: px(36.),
                padding: space::S16,
                gap: space::S12,
                title_bar: px(40.),
                target: px(36.),
            },
        }
    }
}

/// The spacing scale, on a 2 px grid: gaps, insets and margins take one of these.
/// Named by their size in px, so a view reads what it gets.
pub mod space {
    use crate::gpui::{Pixels, px};

    pub const S2: Pixels = px(2.);
    pub const S4: Pixels = px(4.);
    pub const S6: Pixels = px(6.);
    pub const S8: Pixels = px(8.);
    pub const S12: Pixels = px(12.);
    pub const S16: Pixels = px(16.);
    pub const S24: Pixels = px(24.);
    pub const S32: Pixels = px(32.);
    pub const S48: Pixels = px(48.);

    /// Every step, smallest first.
    pub const SCALE: [Pixels; 9] = [S2, S4, S6, S8, S12, S16, S24, S32, S48];
}

/// Corner radii by the size of what they round, the same in every density. Only
/// badges are pill-shaped (`rounded_full`).
pub mod radius {
    use crate::gpui::{Pixels, px};

    /// Controls and chips: buttons, segmented options, nav items, skeleton bars.
    pub const CONTROL: Pixels = px(4.);
    /// Menus, cards and fields.
    pub const SURFACE: Pixels = px(6.);
    /// Panes and dialogs.
    pub const PANEL: Pixels = px(8.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_is_the_default() {
        assert_eq!(Density::default(), Density::Compact);
    }

    #[test]
    fn the_sets_are_as_decided() {
        let compact = Density::Compact.metrics();
        let sizes = |m: Metrics| {
            [
                m.unit,
                m.control,
                m.list_row,
                m.table_row,
                m.nav_item,
                m.padding,
                m.gap,
                m.title_bar,
            ]
            .map(f32::from)
        };
        assert_eq!(sizes(compact), [13., 30., 42., 30., 30., 12., 8., 34.]);
        let comfortable = Density::Comfortable.metrics();
        assert_eq!(sizes(comfortable), [14., 36., 52., 36., 36., 16., 12., 40.]);
        for m in [compact, comfortable] {
            assert_eq!(m.target, m.control);
        }
    }

    #[test]
    fn every_size_is_on_the_2px_grid() {
        let on_grid = |p: Pixels| f32::from(p) % 2. == 0.;
        assert!(space::SCALE.into_iter().all(on_grid));
        assert!(space::SCALE.windows(2).all(|w| w[0] < w[1]));
        for m in [Density::Compact.metrics(), Density::Comfortable.metrics()] {
            for p in [m.control, m.list_row, m.table_row, m.nav_item, m.title_bar] {
                assert!(on_grid(p), "{p:?}");
            }
            assert!(space::SCALE.contains(&m.padding) && space::SCALE.contains(&m.gap));
        }
    }
}
