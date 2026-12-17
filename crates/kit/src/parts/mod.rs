//! The kit's parts: controls and composites drawn with the Svelte kit's geometry.
//!
//! Heights come from the density's set ([`crate::Tokens::metrics`]: control, rows, nav
//! item, bar), spacing from [`crate::space`], corners from [`crate::radius`] and text
//! from the type roles ([`TypeScale`]); a part takes no sizes of its own.
//!
//! Surfaces follow one rule (see [`layout`]'s docs): a page's content sits on its
//! ground, a [`card`] is the one surface above it and never nests, and a table or a
//! list in a section has no frame of its own. Bars and section headers share one set
//! of header metrics ([`crate::metrics::Header`]).
//!
//! Every part is a `RenderOnce` value or a plain function returning an element: no
//! part holds app state, and no part knows an app. Callbacks receive `&mut Window` and
//! `&mut App`, so a view wires them with `cx.listener(...)`.

mod button;
mod chrome;
mod dashboard;
mod data;
mod editable_text;
mod feedback;
mod field;
pub mod form;
mod icon;
pub mod layout;
mod nav_rail;
mod progress;
pub mod search;
mod segmented;
mod settings;
mod states;
mod stepper;
mod switch;
mod text;

pub use crate::Tone;
pub use crate::icons::{Icon, IconSize, IconWeight};
pub use button::{Button, ButtonSize, ButtonVariant, DONE_FOR};
pub use chrome::*;
pub(crate) use chrome::{label_width, text_width};
pub use dashboard::{
    Arrangement, ChartKind, ChartPoint, Dashboard, DashboardEvent, Direction, FigureTile,
    FigureTileSkeleton, GridCell, NextStep, Placed, Removed, RowShelf, TimeChart, WidgetCard,
    WidgetContent, WidgetLoad, WidgetSize, WidgetSpec, grid_columns, row_height,
};
pub use data::{
    AlignedRows, Column, ColumnNeed, DataRow, Fact, Inline, ListRow, ListRowSkeleton, ListScroll,
    Reveal, RowList, Segment, Shelf, SortKey, SortValue, Table, TableEvent, Tile, TileGrid,
    TileSkeleton, Total, ViewState, Width, badge, cap_drop, facts, fit_columns, heat, parse_number,
    pill_height, section_header, skeleton_list, sort_order, sparkline, stacked_bar, toned_badge,
    value_bar, value_text,
};
pub use editable_text::{EditableText, EditableTextEvent, TextRole};
#[cfg(debug_assertions)]
pub use feedback::placeholder;
pub use feedback::{EmptyState, EmptyVoice, empty_state, status_text};
pub use field::{TextField, text_field_state};
pub use form::{
    Choice, Entry, Field, Form, FormEvent, FormField, FormStatus, SaveError, SaveMark, Value,
    ValueList, destructive_section, value_list,
};
pub use icon::{AnyIcon, IconElement, icon};
pub use layout::{
    CENTRED_WIDTH, PageWidth, READABLE_WIDTH, bar, card, detail_header, page, page_heading,
    page_of, scroll_area, section, toolbar,
};
pub use nav_rail::{NavItem, NavRail, NavShortcut};
pub use progress::{
    Spinner, loading, skeleton, skeleton_caption, skeleton_facts, skeleton_rows, skeleton_text,
    spinner,
};
pub use search::{
    Facet, FacetKind, FacetState, Facets, SearchBar, SearchEvent, SortOption, SortWords,
};
pub use segmented::{Segmented, SegmentedOption};
pub use settings::{SettingsCategory, SettingsList, settings_page, settings_row, settings_section};
pub use states::{
    FailedPage, Load, LoadParts, LoadState, LoadView, OfflineBanner, Problem, ProblemNote,
    SKELETON_DELAY, SKELETON_MIN, Shown,
};
pub use stepper::Stepper;
pub use switch::Switch;
pub use text::{TypeScale, tabular_figures};

use std::rc::Rc;

use crate::gpui::{App, Window};

/// A callback a part calls on the user's behalf.
pub type Handler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
