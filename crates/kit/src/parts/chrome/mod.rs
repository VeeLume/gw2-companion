//! Window chrome and navigation: the window's own title bar with its breadcrumb
//! switcher, the sidebar (a bottom bar on a phone), the list with its detail, a list
//! page with one bar over the list and the record's pane beside it ([`ListPage`]), the
//! header of a record's pane with its actions and views ([`PaneHeader`]), and
//! [`AppFrame`], which puts them together by the window's [`crate::Breakpoint`].

mod breadcrumb;
mod frame;
mod list_detail;
mod list_page;
mod measure;
mod pane;
mod sidebar;
mod title_bar;
mod views;

pub use breadcrumb::{Breadcrumb, Crumb, CrumbHandler, CrumbItem, crumb_matches, nav_crumbs};
pub use frame::{AppFrame, NavLayout};
pub use list_detail::{
    DETAIL_MAX_WIDTH, DETAIL_MIN_WIDTH, LIST_MIN_WIDTH, ListDetail, ListDetailEvent,
    ListDetailState, STACK_BELOW,
};
pub use list_page::{ListFoot, ListPage};
pub(crate) use measure::{label_width, text_width};
pub use pane::{PaneAction, PaneHeader};
pub use sidebar::{
    BOTTOM_BAR_MAX, BottomBar, MORE_ID, MoreSheet, NavRow, SIDEBAR_WIDTH, Sidebar,
    bottom_bar_split, collapsed_sidebar_width, nav_rows, nav_trail,
};
pub use title_bar::{Backdrop, TitleBar, WINDOW_CONTROL_WIDTH, app_title, window_options};
pub use views::{RecordView, RecordViews, tabs_width};
