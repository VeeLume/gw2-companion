//! Search and filter: one facet model behind one scope field.
//!
//! The app declares a [`Facets`] model per scope: the text fields its words search,
//! its facets ([`Facet`]: a key, a label, a kind and how to read a record's value),
//! its sorts ([`SortOption`], worded with their direction) and the noun its result
//! count is in. The model filters records by a [`FacetState`] (the words, the filters
//! that are on, the sort) and counts each facet's choices against the other facets
//! that are on, never its own.
//!
//! [`SearchBar`] draws it on one row: the field with a token per filter that is on,
//! the Filters button with their count, the result count and the Sort menu; every
//! facet lives in the panel below. In a list page's bar ([`SearchBar::in_list_bar`],
//! [`crate::parts::ListPage`]) the count goes to the list's foot and the bar keeps one
//! line, folding Sort, then Filters, to their icons as it narrows. A filter that is on shows in one place only, as
//! its token in the field.
//!
//! Words match the start of any word of the text fields, without case or accents
//! ("muller" finds "Müller"), and a record needs every word.
//!
//! With a list, read [`SearchBar::matches`] (indices into the rows, in the sort); with
//! a [`crate::parts::Table`], set [`SearchBar::matching_rows`] on it and its view
//! state's sort from [`FacetState::sort`]. When the words and filters leave nothing,
//! show [`crate::parts::EmptyState::no_matches`] with [`SearchBar::clear`] behind its
//! "Clear filters".
//!
//! ```ignore
//! let facets = Facets::new("Search orders by number or customer", "order", "orders")
//!     .text(|o: &Order| o.number.clone())
//!     .text(|o: &Order| o.customer.clone())
//!     .facet(Facet::any("status", "Status", |o: &Order| o.status.into()).values(STATUSES))
//!     .facet(Facet::yes_no("rush", "Rush", |o: &Order| o.rush))
//!     .sort_both("due", "Due date", SortWords::Upcoming, |o: &Order| SortValue::Number(o.due_day()));
//! let bar = cx.new(|cx| SearchBar::new("orders-search", facets, orders, window, cx));
//! cx.subscribe(&bar, |this, bar, SearchEvent::Changed(state), cx| { /* store state, redraw */ })
//!     .detach();
//! ```

mod bar;
mod model;
mod words;

#[cfg(test)]
mod tests;

pub use bar::{
    FocusSearch, Fold, INPUT_MIN_WIDTH, LIST_BAR_MIN_WIDTH, SCOPE, SearchBar, SearchEvent,
    focus_shown, forget_shown, init,
};
pub use model::{
    Band, Choice, ChoiceCount, Facet, FacetCounts, FacetKind, FacetState, Facets, Filter, Pick,
    SortOption, SortWords, Token,
};
pub use words::{all_words_match, fold, words};
