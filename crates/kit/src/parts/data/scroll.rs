//! Bringing a record into view in a collection: [`ListScroll`], [`Reveal`].
//!
//! Every virtualized collection of the kit (a [`super::Table`], a
//! [`super::RowList::keyed`], a [`super::TileGrid`]) scrolls through one
//! [`ListScroll`]: ask it to bring a record into view by its key ([`ListScroll::scroll_to`]),
//! before or after the collection is laid out, sorted or filtered. It keeps the
//! viewport on the first visible record while the records are replaced (a refresh), and
//! its position while the collection is not drawn (the page is shown again later).

use std::cell::RefCell;
use std::rc::Rc;

use crate::gpui::prelude::*;
use crate::gpui::{
    Pixels, ScrollStrategy, SharedString, UniformListScrollHandle, Window, canvas, point, px,
};

/// Where a record comes into view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reveal {
    /// The least scroll that shows it, at the edge it came from: keyboard moves.
    #[default]
    Nearest,
    /// In the middle of the view, if it is not in view already: a jump from a link or
    /// a search hit, so what is around it shows too.
    Center,
    /// At the top of the view, if it is not in view already.
    Top,
}

impl Reveal {
    fn strategy(self) -> ScrollStrategy {
        match self {
            Reveal::Nearest => ScrollStrategy::Nearest,
            Reveal::Center => ScrollStrategy::Center,
            Reveal::Top => ScrollStrategy::Top,
        }
    }
}

struct Inner {
    handle: UniformListScrollHandle,
    /// The items' keys, in the order drawn, as last drawn.
    keys: Rc<[SharedString]>,
    /// How many items stand on one line (tiles; one in a list).
    per_line: usize,
    /// Asked for and not yet found among the keys.
    request: Option<(SharedString, Reveal)>,
    /// Revealed, and revealed again while the collection settles (its size or its
    /// records change) until the user scrolls.
    held: Option<(SharedString, Reveal)>,
    /// The viewport's height as last measured.
    height: Pixels,
    /// The size changed with a record held in view: reveal it again at the next draw,
    /// which lays out at the new size.
    reissue: bool,
}

/// The scroll of one collection, shared by the collection and whoever asks it to
/// scroll (cheap to clone: a handle). See the module.
///
/// - [`Self::scroll_to`] by the record's key, so it holds across a sort or a filter;
///   a request before the collection has its keys or its size waits for them, and the
///   record is revealed again while the collection settles (its size changes as a pane
///   opens, its records load) until the user scrolls.
/// - When the records change under it (a refresh), the first visible record stays at
///   the top of the view, as far scrolled past as it was; at the very top the view
///   stays at the top. Gone, the view keeps its offset.
/// - The position lives here, not in the drawing: a collection drawn again (its page
///   shown again) shows where it was.
#[derive(Clone)]
pub struct ListScroll(Rc<RefCell<Inner>>);

impl Default for ListScroll {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ListScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListScroll")
            .field("offset", &self.offset())
            .finish()
    }
}

impl ListScroll {
    pub fn new() -> Self {
        Self(Rc::new(RefCell::new(Inner {
            handle: UniformListScrollHandle::new(),
            keys: Rc::from(Vec::new()),
            per_line: 1,
            request: None,
            held: None,
            height: px(0.),
            reissue: false,
        })))
    }

    /// Bring the record `key` into view as `reveal` says, at the next draw that has
    /// it (now, or once it is loaded, sorted in or no longer filtered out).
    pub fn scroll_to(&self, key: impl Into<SharedString>, reveal: Reveal) {
        let mut s = self.0.borrow_mut();
        s.request = Some((key.into(), reveal));
        s.held = None;
    }

    /// How far the view is scrolled down from the top.
    pub fn offset(&self) -> Pixels {
        -self.0.borrow().handle.0.borrow().base_handle.offset().y
    }

    /// The key of the first record (at least partly) in view, as last drawn.
    pub fn first_visible(&self) -> Option<SharedString> {
        let s = self.0.borrow();
        let line = self.line_height(&s)?;
        let first = (self.offset() / line).floor().max(0.) as usize * s.per_line;
        s.keys.get(first).cloned()
    }

    /// The uniform list's handle.
    pub(crate) fn handle(&self) -> UniformListScrollHandle {
        self.0.borrow().handle.clone()
    }

    /// One line's height, from the last layout; none before it.
    fn line_height(&self, s: &Inner) -> Option<Pixels> {
        let lines = s.keys.len().div_ceil(s.per_line.max(1));
        let size = s.handle.0.borrow().last_item_size?;
        (lines > 0 && size.contents.height > px(0.)).then(|| size.contents.height / lines as f32)
    }

    /// Before drawing: the items' keys in the order drawn and how many stand on a
    /// line (keeping the same `Rc` while they have not changed saves comparing
    /// them). Keeps the first visible record in place when the keys changed, and asks
    /// for what was requested.
    pub(crate) fn sync(&self, keys: Rc<[SharedString]>, per_line: usize) {
        let per_line = per_line.max(1);
        let changed = {
            let s = self.0.borrow();
            !(Rc::ptr_eq(&s.keys, &keys) || s.keys[..] == keys[..]) || s.per_line != per_line
        };
        if changed {
            let anchor = {
                let s = self.0.borrow();
                let offset = self.offset();
                match (
                    s.request.is_none() && s.held.is_none(),
                    self.line_height(&s),
                ) {
                    (true, Some(line)) if offset > px(0.) => {
                        let at = (offset / line).floor().max(0.);
                        let within = offset - line * at;
                        s.keys
                            .get(at as usize * s.per_line)
                            .cloned()
                            .map(|key| (key, within, line))
                    }
                    _ => None,
                }
            };
            {
                let mut s = self.0.borrow_mut();
                s.keys = keys;
                s.per_line = per_line;
            }
            if let Some((key, within, line)) = anchor {
                let s = self.0.borrow();
                if let Some(ix) = s.keys.iter().position(|k| *k == key) {
                    let top = line * (ix / per_line) as f32 + within;
                    let handle = s.handle.0.borrow();
                    let x = handle.base_handle.offset().x;
                    handle.base_handle.set_offset(point(x, -top));
                }
            }
            self.0.borrow_mut().reissue = true;
        }
        let reissue = std::mem::take(&mut self.0.borrow_mut().reissue);
        let held = self.0.borrow().held.clone();
        if let (true, Some((key, reveal))) = (reissue, held) {
            self.issue(&key, reveal);
        }
        let request = self.0.borrow().request.clone();
        if let Some((key, reveal)) = request
            && self.issue(&key, reveal)
        {
            let mut s = self.0.borrow_mut();
            s.request = None;
            s.held = Some((key, reveal));
        }
    }

    /// Ask the list to scroll to `key`'s line; whether it has the key.
    fn issue(&self, key: &SharedString, reveal: Reveal) -> bool {
        let s = self.0.borrow();
        match s.keys.iter().position(|k| k == key) {
            Some(ix) => {
                s.handle.scroll_to_item(ix / s.per_line, reveal.strategy());
                true
            }
            None => false,
        }
    }

    /// The user scrolled: what was revealed is no longer held in view.
    pub(crate) fn user_scrolled(&self) {
        self.0.borrow_mut().held = None;
    }

    /// The viewport measured `height`: a changed size reveals what is held again at
    /// the next draw; whether it will (draw again).
    pub(crate) fn resized(&self, height: Pixels) -> bool {
        let mut s = self.0.borrow_mut();
        if (s.height - height).abs() < px(0.5) {
            return false;
        }
        s.height = height;
        s.reissue = s.held.is_some();
        s.reissue
    }

    /// A canvas over the collection that measures its viewport ([`Self::resized`]) and
    /// draws again when that reveals a record again.
    pub(crate) fn measure(&self) -> impl IntoElement {
        let scroll = self.clone();
        canvas(
            move |bounds, window: &mut Window, _| {
                if scroll.resized(bounds.size.height) {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, Context, Render, TestAppContext, VisualTestContext, div, size};
    use crate::parts::{ListRow, RowList, Tile, TileGrid};
    use crate::tokens;

    const HEIGHT: f32 = 300.;

    struct Host {
        keys: Vec<SharedString>,
        scroll: ListScroll,
        shown: bool,
        tiles: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            let keys = self.keys.clone();
            let titles = keys.clone();
            let names = keys.clone();
            div().size_full().when(self.shown, |el| {
                if self.tiles {
                    el.child(
                        TileGrid::new("tiles", keys, move |ix, _, _| {
                            Tile::new(("tile", ix), names[ix].clone())
                        })
                        .scroll(&self.scroll),
                    )
                } else {
                    el.child(
                        RowList::keyed("rows", keys, titles, move |ix, _, _| {
                            ListRow::new(("row", ix), names[ix].clone())
                        })
                        .scroll(&self.scroll),
                    )
                }
            })
        }
    }

    fn keys(n: usize) -> Vec<SharedString> {
        (0..n)
            .map(|i| SharedString::from(format!("r{i}")))
            .collect()
    }

    fn open(
        tiles: bool,
        before: impl FnOnce(&ListScroll),
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<Host>, ListScroll, &mut VisualTestContext) {
        cx.update(crate::init);
        let scroll = ListScroll::new();
        before(&scroll);
        let held = scroll.clone();
        let (host, cx) = cx.add_window_view(move |_, _| Host {
            keys: keys(200),
            scroll: held,
            shown: true,
            tiles,
        });
        cx.simulate_resize(size(px(600.), px(HEIGHT)));
        draw(cx);
        (host, scroll, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        for _ in 0..4 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
        }
    }

    fn row_height(cx: &mut VisualTestContext) -> Pixels {
        cx.update(|_, cx| tokens(cx).metrics.table_row)
    }

    /// Where the record at `ix` (in the order drawn) sits in the view: its top.
    fn top_of(ix: usize, scroll: &ListScroll, cx: &mut VisualTestContext) -> Pixels {
        row_height(cx) * ix as f32 - scroll.offset()
    }

    fn in_view(ix: usize, scroll: &ListScroll, cx: &mut VisualTestContext) -> bool {
        let top = top_of(ix, scroll, cx);
        top >= px(-0.5) && top + row_height(cx) <= px(HEIGHT + 0.5)
    }

    #[gpui::test]
    fn a_request_before_layout_lands_once_drawn(cx: &mut TestAppContext) {
        let (_, scroll, cx) = open(false, |s| s.scroll_to("r120", Reveal::Center), cx);
        assert!(in_view(120, &scroll, cx), "offset {:?}", scroll.offset());
        let middle = top_of(120, &scroll, cx) + row_height(cx) / 2.;
        assert!(
            (middle - px(HEIGHT / 2.)).abs() <= row_height(cx),
            "centred: {middle:?}"
        );
    }

    #[gpui::test]
    fn center_and_nearest_land_in_their_places(cx: &mut TestAppContext) {
        let (_, scroll, cx) = open(false, |_| {}, cx);
        assert_eq!(scroll.offset(), px(0.));
        scroll.scroll_to("r50", Reveal::Nearest);
        draw(cx);
        // From above: the least scroll leaves it on the bottom edge.
        let bottom = top_of(50, &scroll, cx) + row_height(cx);
        assert!(
            (bottom - px(HEIGHT)).abs() <= px(1.),
            "bottom edge: {bottom:?}"
        );
        scroll.scroll_to("r150", Reveal::Center);
        draw(cx);
        let middle = top_of(150, &scroll, cx) + row_height(cx) / 2.;
        assert!(
            (middle - px(HEIGHT / 2.)).abs() <= row_height(cx),
            "centred: {middle:?}"
        );
        // Already in view: Center leaves it where it is.
        let before = scroll.offset();
        scroll.scroll_to("r152", Reveal::Center);
        draw(cx);
        assert_eq!(scroll.offset(), before);
    }

    #[gpui::test]
    fn a_key_is_found_after_a_sort_and_a_filter(cx: &mut TestAppContext) {
        let (host, scroll, cx) = open(false, |_| {}, cx);
        // Sorted the other way: "r30" is now drawn at 169.
        host.update(cx, |h, cx| {
            h.keys.reverse();
            cx.notify();
        });
        scroll.scroll_to("r30", Reveal::Center);
        draw(cx);
        assert!(in_view(169, &scroll, cx), "offset {:?}", scroll.offset());
        // Filtered to every third: "r90" is drawn at 30.
        host.update(cx, |h, cx| {
            h.keys = keys(200).into_iter().step_by(3).collect();
            cx.notify();
        });
        scroll.scroll_to("r90", Reveal::Nearest);
        draw(cx);
        assert!(in_view(30, &scroll, cx), "offset {:?}", scroll.offset());
        // Filtered out, then back: the request waits for it.
        scroll.scroll_to("r100", Reveal::Center);
        draw(cx);
        host.update(cx, |h, cx| {
            h.keys = keys(200);
            cx.notify();
        });
        draw(cx);
        assert!(in_view(100, &scroll, cx), "offset {:?}", scroll.offset());
    }

    #[gpui::test]
    fn a_refresh_keeps_the_first_visible_record(cx: &mut TestAppContext) {
        let (host, scroll, cx) = open(false, |s| s.scroll_to("r80", Reveal::Top), cx);
        scroll.user_scrolled();
        let first = scroll.first_visible().expect("drawn");
        // Five new records arrive at the top.
        host.update(cx, |h, cx| {
            let mut keys: Vec<SharedString> = (0..5)
                .map(|i| SharedString::from(format!("new{i}")))
                .collect();
            keys.append(&mut h.keys);
            h.keys = keys;
            cx.notify();
        });
        draw(cx);
        assert_eq!(scroll.first_visible(), Some(first));
    }

    #[gpui::test]
    fn the_place_is_kept_while_not_drawn(cx: &mut TestAppContext) {
        let (host, scroll, cx) = open(false, |s| s.scroll_to("r100", Reveal::Center), cx);
        let at = scroll.offset();
        assert!(at > px(0.));
        host.update(cx, |h, cx| {
            h.shown = false;
            cx.notify();
        });
        draw(cx);
        host.update(cx, |h, cx| {
            h.shown = true;
            cx.notify();
        });
        draw(cx);
        assert_eq!(scroll.offset(), at);
    }

    #[gpui::test]
    fn tiles_come_into_view_by_line(cx: &mut TestAppContext) {
        let (_, scroll, _) = open(true, |s| s.scroll_to("r150", Reveal::Center), cx);
        assert!(scroll.offset() > px(0.), "scrolled down the lines");
        let first = scroll.first_visible().expect("drawn");
        let first: usize = first.trim_start_matches('r').parse().unwrap();
        assert!(first <= 150, "{first}");
    }
}
