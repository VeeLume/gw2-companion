//! Dashboards: an overview page of widgets the user arranges.
//!
//! What an overview shows depends wholly on the app and its goal, so the kit gives
//! only the general shapes and the container:
//!
//! - The shapes, each in a card whose title names the thing (never its state), with
//!   an optional count and one action in its header: [`FigureTile`] (one figure, its
//!   change, a sparkline), [`NextStep`] (one sentence and its primary action),
//!   [`RowShelf`] (a few [`crate::parts::ListRow`]s and "Show all"), and
//!   [`TimeChart`] (bars or a line over time). Each has a skeleton form, and draws
//!   from a [`crate::parts::LoadState`] through [`WidgetContent::load`]: the
//!   skeleton while it loads, the problem and "Try again" where it failed; empty
//!   shelves and charts say so with an [`crate::parts::EmptyState`].
//! - [`Dashboard`]: the app declares its widgets ([`WidgetSpec`]: id, title, sizes,
//!   how to draw) and a default [`Arrangement`]; the user adds, removes (with Undo),
//!   resizes and reorders them (dragging, the widget's menu, Alt and the arrows). The
//!   arrangement is a plain value the app stores (`serde` feature).
//! - Sizes ([`WidgetSize`]) on a grid of four columns expanded, two medium and one
//!   compact ([`grid_columns`]); a row is a small widget's height ([`row_height`]).

mod arrangement;
mod chart;
mod container;
mod widgets;
mod words;

#[cfg(test)]
mod tests;

pub use arrangement::{
    Arrangement, Direction, GridCell, Placed, Removed, WidgetSize, grid_columns,
};
pub use chart::{ChartKind, ChartPoint, TimeChart};
pub use container::{Dashboard, DashboardEvent, WidgetSpec, row_height};
pub use widgets::{
    FigureTile, FigureTileSkeleton, NextStep, RowShelf, WidgetCard, WidgetContent, WidgetLoad,
};
