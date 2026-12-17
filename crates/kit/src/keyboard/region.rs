//! Regions: the large parts of a window (title bar, sidebar, main content, detail
//! pane, toasts). F6 moves focus to the next region, Shift+F6 to the one before,
//! in that order, wrapping; a region not showing is skipped. Focus lands where it
//! last was in that region, else on the region's first tab stop.
//!
//! A part marks itself with [`RegionExt::region`]; the toast area is a region
//! whenever a toast shows.

use std::collections::{BTreeMap, HashMap};

use super::focus::{keyed_focus, note_keyboard};
use crate::gpui::prelude::*;
use crate::gpui::{App, FocusHandle, Global, WeakFocusHandle, Window, WindowId};

/// A window's regions, in the order F6 visits them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Region {
    TitleBar,
    Sidebar,
    Main,
    Detail,
    /// The toasts' corner, while one shows.
    Toasts,
}

impl Region {
    pub const ALL: [Region; 5] = [
        Region::TitleBar,
        Region::Sidebar,
        Region::Main,
        Region::Detail,
        Region::Toasts,
    ];
}

#[derive(Default)]
struct WindowRegions {
    /// Each region's own focus handle (its container's).
    containers: BTreeMap<Region, WeakFocusHandle>,
    /// Where focus was in each region when F6 left it.
    last: HashMap<Region, WeakFocusHandle>,
}

#[derive(Default)]
struct Regions(HashMap<WindowId, WindowRegions>);

impl Global for Regions {}

/// Marks an element as one of the window's regions.
pub trait RegionExt: InteractiveElement + Sized {
    /// This element is `region`: F6 and Shift+F6 move focus to and from it. It
    /// becomes focusable (not a tab stop) so focus can land in it.
    fn region(self, region: Region, window: &mut Window, cx: &mut App) -> Self {
        let handle = region_focus(region, window, cx);
        self.track_focus(&handle).tab_index(0).tab_stop(false)
    }
}

impl<E: InteractiveElement + Sized> RegionExt for E {}

/// The focus handle of `region` drawn in this window, kept in element state, and
/// recorded as the region's.
fn region_focus(region: Region, window: &mut Window, cx: &mut App) -> FocusHandle {
    // Not a Tab stop itself: focus passes through it to its first stop.
    let handle = keyed_focus(("kit-region", region as usize), false, window, cx);
    let id = window.window_handle().window_id();
    cx.default_global::<Regions>()
        .0
        .entry(id)
        .or_default()
        .containers
        .insert(region, handle.downgrade());
    handle
}

/// The region after `current` among those `showing` (in F6 order), wrapping; before
/// it when `back`. From no region, F6 starts at the first and Shift+F6 at the last.
pub fn next_region(showing: &[Region], current: Option<Region>, back: bool) -> Option<Region> {
    let mut showing: Vec<Region> = showing.to_vec();
    showing.sort();
    showing.dedup();
    if showing.is_empty() {
        return None;
    }
    let n = showing.len();
    let at = current.and_then(|c| showing.iter().position(|r| *r == c));
    let next = match (at, back) {
        (None, false) => 0,
        (None, true) => n - 1,
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
    };
    Some(showing[next])
}

/// The regions showing in `window` (drawn in its last frame), in F6 order.
pub fn showing_regions(window: &Window, cx: &App) -> Vec<Region> {
    let id = window.window_handle().window_id();
    let mut showing: Vec<Region> = cx
        .try_global::<Regions>()
        .and_then(|r| r.0.get(&id))
        .map(|w| {
            w.containers
                .iter()
                .filter(|(_, h)| h.upgrade().is_some_and(|h| h.is_rendered(window)))
                .map(|(r, _)| *r)
                .collect()
        })
        .unwrap_or_default();
    if crate::overlay::toast_count(window, cx) > 0 {
        showing.push(Region::Toasts);
    }
    showing
}

/// The region focus is in, if any.
pub fn focused_region(window: &Window, cx: &App) -> Option<Region> {
    if crate::overlay::toast_has_focus(window, cx) {
        return Some(Region::Toasts);
    }
    let id = window.window_handle().window_id();
    let regions = cx.try_global::<Regions>()?.0.get(&id)?;
    regions
        .containers
        .iter()
        .find(|(_, h)| h.upgrade().is_some_and(|h| h.contains_focused(window, cx)))
        .map(|(r, _)| *r)
}

/// Move focus to the next region (F6), or the one before (`back`, Shift+F6). Whether
/// focus moved.
pub fn cycle_region(back: bool, window: &mut Window, cx: &mut App) -> bool {
    let showing = showing_regions(window, cx);
    let current = focused_region(window, cx);
    let Some(target) = next_region(&showing, current, back) else {
        return false;
    };
    let id = window.window_handle().window_id();
    if let (Some(current), Some(focused)) = (current, window.focused(cx)) {
        cx.default_global::<Regions>()
            .0
            .entry(id)
            .or_default()
            .last
            .insert(current, focused.downgrade());
    }
    focus_region(target, window, cx)
}

/// Move focus into `region`: where it last was there, else its first tab stop, else
/// the region itself. Whether the region is showing.
pub fn focus_region(region: Region, window: &mut Window, cx: &mut App) -> bool {
    if region == Region::Toasts {
        return crate::overlay::focus_latest_toast(window, cx);
    }
    let id = window.window_handle().window_id();
    let (container, last) = {
        let Some(regions) = cx.try_global::<Regions>().and_then(|r| r.0.get(&id)) else {
            return false;
        };
        (
            regions.containers.get(&region).and_then(|h| h.upgrade()),
            regions.last.get(&region).and_then(|h| h.upgrade()),
        )
    };
    let Some(container) = container.filter(|h| h.is_rendered(window)) else {
        return false;
    };
    let target = match last.filter(|h| h.is_rendered(window) && container.contains(h, window)) {
        Some(last) => last,
        None => {
            // The container is not a tab stop: the next tab stop after it is the
            // first inside it, if it has one.
            window.focus(&container, cx);
            window.focus_next(cx);
            match window.focused(cx) {
                Some(first) if container.contains(&first, window) => first,
                _ => container,
            }
        }
    };
    note_keyboard(&target, window, cx);
    window.focus(&target, cx);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f6_visits_regions_in_order_and_wraps() {
        use Region::*;
        let showing = [Main, TitleBar, Sidebar, Detail];
        assert_eq!(next_region(&showing, None, false), Some(TitleBar));
        assert_eq!(next_region(&showing, Some(TitleBar), false), Some(Sidebar));
        assert_eq!(next_region(&showing, Some(Sidebar), false), Some(Main));
        assert_eq!(next_region(&showing, Some(Main), false), Some(Detail));
        assert_eq!(next_region(&showing, Some(Detail), false), Some(TitleBar));
        assert_eq!(next_region(&showing, Some(Main), true), Some(Sidebar));
        assert_eq!(next_region(&showing, Some(TitleBar), true), Some(Detail));
        assert_eq!(next_region(&showing, None, true), Some(Detail));
        // A region not showing is skipped; focus in one not showing starts over.
        assert_eq!(
            next_region(&[Sidebar, Main], Some(Toasts), false),
            Some(Sidebar)
        );
        assert_eq!(next_region(&[], None, false), None);
    }
}
