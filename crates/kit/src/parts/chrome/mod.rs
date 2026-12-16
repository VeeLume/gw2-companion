//! Window chrome and navigation: the window's own title bar with its breadcrumb
//! switcher and a record's views, the sidebar (a bottom bar on a phone), the list
//! with its detail, and [`AppFrame`], which puts them together by the window's
//! [`crate::Breakpoint`].

mod breadcrumb;
mod frame;
mod list_detail;
mod measure;
mod sidebar;
mod title_bar;
mod views;

pub use breadcrumb::{Breadcrumb, Crumb, CrumbHandler, CrumbItem, crumb_matches, nav_crumbs};
pub use frame::{AppFrame, NavLayout};
pub use list_detail::{
    DETAIL_MAX_WIDTH, DETAIL_MIN_WIDTH, LIST_MIN_WIDTH, ListDetail, ListDetailEvent,
    ListDetailState, STACK_BELOW,
};
pub use sidebar::{
    BOTTOM_BAR_MAX, BottomBar, MORE_ID, MoreSheet, NavRow, SIDEBAR_WIDTH, Sidebar,
    bottom_bar_split, collapsed_sidebar_width, nav_rows, nav_trail,
};
pub use title_bar::{Backdrop, TitleBar, WINDOW_CONTROL_WIDTH, app_title, window_options};
pub use views::{RecordView, RecordViews, ViewsPlacement, tabs_width};
