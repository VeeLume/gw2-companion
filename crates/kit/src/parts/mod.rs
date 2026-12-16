//! The kit's parts: controls and composites drawn with the Svelte kit's geometry.
//!
//! Sizes are the Svelte kit's Tailwind values in px (1rem = 16 px). A control that
//! follows density takes its height from [`crate::Tokens::metrics`]`.target`; chrome
//! (bars, icon buttons) has fixed sizes, as in the Svelte kit.
//!
//! Every part is a `RenderOnce` value or a plain function returning an element: no
//! part holds app state, and no part knows an app. Callbacks receive `&mut Window` and
//! `&mut App`, so a view wires them with `cx.listener(...)`.

mod button;
mod data;
mod feedback;
mod field;
mod icon;
mod layout;
mod nav_rail;
mod progress;
mod segmented;
mod settings;
mod switch;
mod text;

pub use crate::icons::{Icon, IconSize, IconWeight};
pub use button::{Button, ButtonSize, ButtonVariant};
pub use data::{DataRow, Fact, badge, facts, section_header};
#[cfg(debug_assertions)]
pub use feedback::placeholder;
pub use feedback::{Tone, empty_state, status_text};
pub use field::{TextField, text_field_state};
pub use icon::{AnyIcon, IconElement, icon};
pub use layout::{bar, card, detail_header, page, page_heading, scroll_area};
pub use nav_rail::{NavItem, NavRail};
pub use progress::{Spinner, loading, skeleton, skeleton_facts, skeleton_rows, spinner};
pub use segmented::{Segmented, SegmentedOption};
pub use settings::{SettingsCategory, SettingsList, settings_page, settings_row, settings_section};
pub use switch::Switch;
pub use text::TypeScale;

use std::rc::Rc;

use crate::gpui::{App, Window};

/// A callback a part calls on the user's behalf.
pub type Handler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
