//! Breakpoints: the one definition of how wide a window is, for every part that
//! changes its layout with the width (the frame's sidebar, bottom bar and title).
//!
//! - [`Breakpoint::Compact`], under 600 px: a phone. A bottom bar instead of the
//!   sidebar, the title bar's title switches the record.
//! - [`Breakpoint::Medium`], 600 px to under 1000 px: the sidebar collapses to icons.
//! - [`Breakpoint::Expanded`], 1000 px and wider: the sidebar with labels.
//!
//! Parts that only need to know whether their own content fits (record views in the
//! title bar, a list beside its detail) measure the room they get instead.

use crate::gpui::{Pixels, Window, px};

/// How wide the window is, in three steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Breakpoint {
    /// Under 600 px: a phone.
    Compact,
    /// 600 px to under 1000 px.
    Medium,
    /// 1000 px and wider.
    #[default]
    Expanded,
}

impl Breakpoint {
    /// The narrowest window that is no longer compact.
    pub const MEDIUM_FROM: Pixels = px(600.);
    /// The narrowest window that is expanded.
    pub const EXPANDED_FROM: Pixels = px(1000.);

    /// The breakpoint of a window `width` wide (logical pixels).
    pub fn from_width(width: Pixels) -> Self {
        if width < Self::MEDIUM_FROM {
            Self::Compact
        } else if width < Self::EXPANDED_FROM {
            Self::Medium
        } else {
            Self::Expanded
        }
    }

    /// The breakpoint of `window`, from its width.
    pub fn of(window: &Window) -> Self {
        Self::from_width(window.viewport_size().width)
    }

    pub fn is_compact(self) -> bool {
        self == Self::Compact
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_map_to_the_three_steps() {
        let at = |w: f32| Breakpoint::from_width(px(w));
        assert_eq!(at(0.), Breakpoint::Compact);
        assert_eq!(at(375.), Breakpoint::Compact);
        assert_eq!(at(599.9), Breakpoint::Compact);
        assert_eq!(at(600.), Breakpoint::Medium);
        assert_eq!(at(999.), Breakpoint::Medium);
        assert_eq!(at(1000.), Breakpoint::Expanded);
        assert_eq!(at(2560.), Breakpoint::Expanded);
    }

    #[test]
    fn steps_are_ordered_by_width() {
        assert!(Breakpoint::Compact < Breakpoint::Medium);
        assert!(Breakpoint::Medium < Breakpoint::Expanded);
        assert!(Breakpoint::Compact.is_compact() && !Breakpoint::Medium.is_compact());
    }
}
