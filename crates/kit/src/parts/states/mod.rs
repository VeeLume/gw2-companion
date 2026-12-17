//! The states around data: what a part shows while its data is on its way, when it
//! failed, when there is none, and how old it is.
//!
//! A view keeps one [`LoadState`] per part of its data (a list, a section, a page):
//! the part's [`Load`] (loading, ready, refreshing, failed, refresh failed) with the
//! timing that keeps a wait from flashing. [`LoadState::view`] then draws the right
//! thing from the part's own forms, its data and its skeleton:
//!
//! - Loading: nothing for the first 300 ms ([`SKELETON_DELAY`]), then the part's
//!   skeleton, kept at least 400 ms once shown ([`SKELETON_MIN`]). Never a spinner in
//!   place of content; a spinner only in a button that works (`Button::loading`).
//! - Refreshing: the data stays; a small spinner and "Refreshing" beside the section
//!   header, after the same 300 ms. Nothing jumps: the header is a control high either
//!   way.
//! - Failed: in the place of the data, the cause in a sentence and "Try again"
//!   ([`ProblemNote`]); a whole page that failed keeps its title ([`FailedPage`]).
//! - Refresh failed: the last data stays, and the header says "Could not refresh, from
//!   14:20". A row of a list that failed on its own stays named like the others
//!   ([`ListRow::failed`](super::ListRow::failed),
//!   [`ListRow::refresh_failed`](super::ListRow::refresh_failed)).
//! - Needs a permission: an instruction with "Open settings", not an error
//!   ([`Problem::Permission`]).
//! - Offline: [`OfflineBanner`] under the title bar; the data stays usable.
//! - Empty is the view's to say, in one of three voices: [`EmptyState`](super::EmptyState).
//! - Freshness: the data's age beside the header once it passes the page's limit
//!   ([`LoadView::stale_after`]).
//!
//! The kit's words here ("Try again", "Could not refresh") follow the app's locale; the
//! cause and the instruction are the app's, already in its language.

mod load;
mod notes;
#[cfg(test)]
mod tests;
mod view;
mod words;

pub use load::{Load, LoadState, Problem, SKELETON_DELAY, SKELETON_MIN, Shown};
pub use notes::{FailedPage, OfflineBanner, ProblemNote};
pub(crate) use view::Status;
pub use view::{LoadParts, LoadView};

pub(crate) use words::{RowProblem, failure_line, open_settings, row_problem, try_again};
