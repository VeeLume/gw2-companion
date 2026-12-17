//! Where a popup anchored to a control opens: one rule for every menu, popover, picker,
//! the notification center and the search's facet panel.
//!
//! 1. Below the control, [`POPOVER_GAP`] away; above it only when it does not fit
//!    below and does fit above. When it fits neither way it takes the side with more
//!    room and scrolls ([`Placement::room`]). It never covers its control.
//! 2. Its outer edge lines up with the control's start edge (left, or right in a
//!    right-to-left layout): border on border. When that runs past the window's
//!    margin ([`WINDOW_MARGIN`]), it lines up with the control's end edge instead.
//!    It is never clamped to some x in between: a popup wider than the room on both
//!    edges is held to the larger room ([`Placement::width`]). There is no exception
//!    for controls in the window's end corner (the bell, a page header's last
//!    action): the rule already turns them to their end edge, since the start edge
//!    has no room there, and one rule reads the same everywhere.
//! 3. A menu is at least as wide as its control; a menu from a labelled button starts
//!    its items' text where the button's label starts ([`super::MenuButton`]).
//! 4. Start and end follow the layout direction (gpui's `LayoutDirection`, the same
//!    one gpui-component mirrors a popover's anchor with).
//!
//! [`place`] is the rule itself; [`Anchoring`] measures a control and its popup on
//! the frames they draw and gives a gpui-component popover the anchor that puts the
//! popup there. Until the popup has been measured once it is drawn unseen, so it
//! never shows in the wrong place for a frame.

use std::cell::Cell;
use std::rc::Rc;

use crate::gpui::base::LayoutDirection;
use crate::gpui::prelude::*;
use crate::gpui::{
    Anchor, App, Bounds, ElementId, Pixels, Point, Size, Window, canvas, point, px, size,
};
use crate::space;

/// The space between a popup and its control.
pub const POPOVER_GAP: Pixels = space::S4;

/// The space a popup keeps from the window's edges (gpui-component's, which clamps to
/// it: inside it, nothing is ever clamped).
pub const WINDOW_MARGIN: Pixels = px(8.);

/// gpui-component draws a popup's edge as a 1 px ring just outside its surface (its
/// `popover_style`), where a control draws its border inside its own bounds. The kit
/// places the ring, the popup's visible edge, by the rule: what gpui-component anchors
/// is a bare box this much wider on each side than the surface in it ([`bare`]).
pub const RING: Pixels = px(1.);

/// A gpui-component popover stripped of its own surface: a bare box, one ring wide
/// around the kit's [`surface`] inside it. The box is what gets anchored, so the
/// surface's ring lands on the control's edge.
pub(crate) fn bare(
    popover: crate::gpui::component::popover::Popover,
) -> crate::gpui::component::popover::Popover {
    popover
        .p(RING)
        .bg(crate::gpui::transparent_black())
        .shadow(Vec::new())
}

/// The kit's popup surface: the overlay role on gpui-component's ring and shadow, the
/// surface radius.
pub(crate) fn surface(cx: &App) -> crate::gpui::Div {
    use crate::gpui::component::ThemeStyled as _;
    let role = crate::tokens(cx).color.role;
    crate::gpui::div()
        .popover_style(cx)
        .bg(role.overlay)
        .text_color(role.text)
        .rounded(crate::radius::SURFACE)
}

/// Which of its control's edges a popup lines up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The control's start edge (left, or right in a right-to-left layout).
    Start,
    /// The control's end edge.
    End,
}

/// Where a popup goes ([`place`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Above the control instead of below.
    pub above: bool,
    /// The control's edge its outer edge lines up with.
    pub edge: Edge,
    /// The height it has on its side; taller, it scrolls.
    pub room: Pixels,
    /// The width it has from that edge to the window's margin; wider, it is held to it.
    pub width: Pixels,
}

impl Placement {
    /// The popup's corner that sits at the control, as gpui-component's popover names
    /// it (logically: it mirrors `Left` and `Right` in a right-to-left layout).
    pub fn anchor(self) -> Anchor {
        match (self.above, self.edge) {
            (false, Edge::Start) => Anchor::TopLeft,
            (false, Edge::End) => Anchor::TopRight,
            (true, Edge::Start) => Anchor::BottomLeft,
            (true, Edge::End) => Anchor::BottomRight,
        }
    }

    /// The popup's bounds in the window for a `popup` sized one at `trigger`: what
    /// the placement draws, for checking it.
    pub fn bounds(self, trigger: Bounds<Pixels>, popup: Size<Pixels>, rtl: bool) -> Bounds<Pixels> {
        let popup = size(popup.width.min(self.width), popup.height.min(self.room));
        let left_edge = (self.edge == Edge::Start) != rtl;
        let x = if left_edge {
            trigger.left()
        } else {
            trigger.right() - popup.width
        };
        let y = if self.above {
            trigger.top() - POPOVER_GAP - popup.height
        } else {
            trigger.bottom() + POPOVER_GAP
        };
        Bounds::new(point(x, y), popup)
    }
}

/// The room on each edge of `trigger` in a window `viewport` wide: from the start edge
/// to the window's end margin, and from the end edge back to its start margin.
/// A popup on an edge reaches no further out than the control itself, so a control
/// inside the window's margin (an icon pulled to the bar's end) still has room on
/// that edge; only an edge outside the window has none.
fn rooms(trigger: Bounds<Pixels>, viewport: Pixels, rtl: bool) -> (Pixels, Pixels) {
    let rightward = if trigger.left() >= px(0.) {
        (viewport - WINDOW_MARGIN - trigger.left()).max(px(0.))
    } else {
        px(0.)
    };
    let leftward = if trigger.right() <= viewport {
        (trigger.right() - WINDOW_MARGIN).max(px(0.))
    } else {
        px(0.)
    };
    if rtl {
        (leftward, rightward)
    } else {
        (rightward, leftward)
    }
}

/// The widest a popup from `trigger` can be and still line up with one of its edges.
pub fn widest(trigger: Bounds<Pixels>, viewport: Pixels) -> Pixels {
    let (start, end) = rooms(trigger, viewport, false);
    start.max(end)
}

/// Place a `popup` sized one for a control at `trigger` in a window `viewport` big
/// (the rule in the module's doc).
pub fn place(
    trigger: Bounds<Pixels>,
    popup: Size<Pixels>,
    viewport: Size<Pixels>,
    rtl: bool,
) -> Placement {
    let below = (viewport.height - WINDOW_MARGIN - trigger.bottom() - POPOVER_GAP).max(px(0.));
    let above = (trigger.top() - POPOVER_GAP - WINDOW_MARGIN).max(px(0.));
    let goes_above = popup.height > below && (popup.height <= above || above > below);
    let (start, end) = rooms(trigger, viewport.width, rtl);
    let edge = if popup.width <= start || (popup.width > end && start >= end) {
        Edge::Start
    } else {
        Edge::End
    };
    Placement {
        above: goes_above,
        edge,
        room: if goes_above { above } else { below },
        width: match edge {
            Edge::Start => start,
            Edge::End => end,
        },
    }
}

/// Whether the layout reads right to left.
pub fn right_to_left(cx: &App) -> bool {
    LayoutDirection::global(cx).is_rtl()
}

/// What a control and its popup measured on the frames before: the control's bounds
/// and the popup's outer size.
#[derive(Clone, Copy, Debug, Default)]
struct Sizes {
    trigger: Option<Bounds<Pixels>>,
    popup: Option<Size<Pixels>>,
    /// Where the popup was drawn, in the window.
    popup_at: Option<Bounds<Pixels>>,
}

/// The measurements of one anchored popup, kept across frames (one per popup, by key).
#[derive(Clone, Default)]
pub(crate) struct Anchoring(Rc<Cell<Sizes>>);

impl Anchoring {
    /// The anchoring of the popup named `key`.
    pub(crate) fn of(key: &ElementId, window: &mut Window, cx: &mut App) -> Self {
        window
            .use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(key.clone()), "anchoring".into()),
                cx,
                |_, _| Anchoring::default(),
            )
            .read(cx)
            .clone()
    }

    /// The control's bounds as last drawn.
    pub(crate) fn trigger(&self) -> Option<Bounds<Pixels>> {
        self.0.get().trigger
    }

    /// An empty layer over the control (absolute, its full size) that measures it.
    pub(crate) fn trigger_probe(&self) -> impl IntoElement + use<> {
        let cell = self.0.clone();
        canvas(
            move |bounds, _, _| {
                let mut m = cell.get();
                m.trigger = Some(bounds);
                cell.set(m);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// An empty layer over the popup's surface that measures it, and draws again when
    /// its size changed (the placement may change with it).
    pub(crate) fn popup_probe(&self) -> impl IntoElement + use<> {
        let cell = self.0.clone();
        canvas(
            move |bounds, window, _| {
                let mut m = cell.get();
                m.popup_at = Some(bounds);
                if m.popup != Some(bounds.size) {
                    m.popup = Some(bounds.size);
                    window.refresh();
                }
                cell.set(m);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Where the popup goes, once the control and the popup have both been drawn.
    pub(crate) fn placement(&self, window: &Window, cx: &App) -> Option<Placement> {
        let Sizes {
            trigger: Some(trigger),
            popup: Some(popup),
            ..
        } = self.0.get()
        else {
            return None;
        };
        // Placed by its ring, its visible edge.
        let outer = size(popup.width + RING * 2., popup.height + RING * 2.);
        Some(place(
            trigger,
            outer,
            window.viewport_size(),
            right_to_left(cx),
        ))
    }

    /// The popup's bounds as last drawn.
    pub(crate) fn popup(&self) -> Option<Bounds<Pixels>> {
        self.0.get().popup_at
    }

    /// The widest the popup's surface may be (both edges' larger room, its ring
    /// aside), once the control has been drawn.
    pub(crate) fn widest(&self, window: &Window) -> Option<Pixels> {
        self.trigger()
            .map(|trigger| widest(trigger, window.viewport_size().width) - RING * 2.)
    }
}

/// A popup's control as gpui-component's popover takes it, measured where it is drawn.
#[derive(IntoElement)]
pub(crate) struct Measured<T: crate::gpui::component::Selectable + IntoElement + 'static> {
    pub(crate) control: T,
    pub(crate) anchoring: Anchoring,
}

impl<T: crate::gpui::component::Selectable + IntoElement + 'static>
    crate::gpui::component::Selectable for Measured<T>
{
    fn selected(mut self, selected: bool) -> Self {
        self.control = self.control.selected(selected);
        self
    }

    fn is_selected(&self) -> bool {
        self.control.is_selected()
    }
}

impl<T: crate::gpui::component::Selectable + IntoElement + 'static> RenderOnce for Measured<T> {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        crate::gpui::div()
            .relative()
            .flex_none()
            .child(self.control)
            .child(self.anchoring.trigger_probe())
    }
}

/// A point `gap` below or above `trigger` on the edge `placement` names: where the
/// popup's anchored corner goes, in window coordinates. For popups the kit positions
/// itself (the facet panel).
pub(crate) fn corner(trigger: Bounds<Pixels>, placement: Placement, rtl: bool) -> Point<Pixels> {
    let left_edge = (placement.edge == Edge::Start) != rtl;
    let x = if left_edge {
        trigger.left()
    } else {
        trigger.right()
    };
    let y = if placement.above {
        trigger.top() - POPOVER_GAP
    } else {
        trigger.bottom() + POPOVER_GAP
    };
    point(x, y)
}

/// The physical corner of the popup at [`corner`]: `anchor()` mirrored for a
/// right-to-left layout.
pub(crate) fn physical_anchor(placement: Placement, rtl: bool) -> Anchor {
    crate::gpui::base::logical_anchor(
        placement.anchor(),
        if rtl {
            LayoutDirection::Rtl
        } else {
            LayoutDirection::Ltr
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT: Size<Pixels> = Size {
        width: px(900.),
        height: px(600.),
    };

    fn trigger(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(120.), px(30.)))
    }

    fn popup(w: f32, h: f32) -> Size<Pixels> {
        size(px(w), px(h))
    }

    fn inside(b: Bounds<Pixels>) -> bool {
        b.left() >= WINDOW_MARGIN
            && b.right() <= VIEWPORT.width - WINDOW_MARGIN
            && b.top() >= WINDOW_MARGIN
            && b.bottom() <= VIEWPORT.height - WINDOW_MARGIN
    }

    #[test]
    fn below_from_the_start_edge_when_it_fits() {
        let t = trigger(100., 40.);
        let p = place(t, popup(200., 160.), VIEWPORT, false);
        assert_eq!((p.above, p.edge), (false, Edge::Start));
        let b = p.bounds(t, popup(200., 160.), false);
        assert_eq!(b.left(), t.left(), "border on border");
        assert_eq!(b.top() - t.bottom(), POPOVER_GAP);
    }

    #[test]
    fn the_end_edge_when_the_start_edge_runs_past_the_window() {
        let t = trigger(760., 40.);
        let p = place(t, popup(200., 160.), VIEWPORT, false);
        assert_eq!(p.edge, Edge::End);
        let b = p.bounds(t, popup(200., 160.), false);
        assert_eq!(b.right(), t.right());
        assert!(inside(b));
    }

    #[test]
    fn a_control_inside_the_windows_margin_still_lines_up_with_its_edge() {
        // More at a bar's end, pulled 5 px from the window's edge: its menu ends on
        // the button's end edge, not clamped into the window from the start edge.
        let viewport = size(px(1000.), px(800.));
        let more = Bounds::new(point(px(965.), px(40.)), size(px(30.), px(30.)));
        let placed = place(more, popup(260., 160.), viewport, false);
        assert_eq!(placed.edge, Edge::End);
        assert_eq!(
            placed.bounds(more, popup(260., 160.), false).right(),
            more.right()
        );
    }

    #[test]
    fn above_only_when_below_is_short_and_above_is_not() {
        let t = trigger(100., 520.);
        let p = place(t, popup(200., 160.), VIEWPORT, false);
        assert!(p.above);
        let b = p.bounds(t, popup(200., 160.), false);
        assert_eq!(t.top() - b.bottom(), POPOVER_GAP);
        // Neither side has the room: the larger, scrolled to fit.
        let t = trigger(100., 200.);
        let tall = place(t, popup(200., 500.), VIEWPORT, false);
        assert!(!tall.above);
        assert_eq!(tall.room, px(600. - 8. - 230. - 4.));
    }

    #[test]
    fn a_popup_wider_than_both_rooms_keeps_an_edge_and_is_held_to_its_room() {
        let t = trigger(380., 40.);
        let p = place(t, popup(600., 100.), VIEWPORT, false);
        // Start room 900 - 8 - 380 = 512, end room 500 - 8 = 492: the start edge.
        assert_eq!((p.edge, p.width), (Edge::Start, px(512.)));
        let b = p.bounds(t, popup(600., 100.), false);
        assert_eq!(b.left(), t.left());
        assert!(inside(b));
        assert_eq!(widest(t, VIEWPORT.width), px(512.));
    }

    #[test]
    fn right_to_left_starts_from_the_right_edge() {
        let t = trigger(600., 40.);
        let p = place(t, popup(200., 100.), VIEWPORT, true);
        assert_eq!(p.edge, Edge::Start);
        let b = p.bounds(t, popup(200., 100.), true);
        assert_eq!(b.right(), t.right());
        // Near the window's left edge the start edge has no room: the end edge, left.
        let t = trigger(20., 40.);
        let p = place(t, popup(200., 100.), VIEWPORT, true);
        assert_eq!(p.edge, Edge::End);
        assert_eq!(p.bounds(t, popup(200., 100.), true).left(), t.left());
        assert_eq!(physical_anchor(p, true), Anchor::TopLeft);
    }

    #[test]
    fn it_lines_up_and_stays_inside_wherever_the_control_is() {
        for x in (8..=772).step_by(12) {
            for y in (8..=562).step_by(14) {
                for (w, h) in [(120., 40.), (200., 160.), (320., 260.), (440., 120.)] {
                    for rtl in [false, true] {
                        let t = trigger(x as f32, y as f32);
                        let p = place(t, popup(w, h), VIEWPORT, rtl);
                        let b = p.bounds(t, popup(w, h), rtl);
                        assert!(
                            b.left() == t.left() || b.right() == t.right(),
                            "lined up: {t:?} {b:?}"
                        );
                        assert!(
                            b.left() >= WINDOW_MARGIN
                                && b.right() <= VIEWPORT.width - WINDOW_MARGIN,
                            "inside: {t:?} {b:?}"
                        );
                        assert!(
                            b.bottom() <= t.top() || b.top() >= t.bottom(),
                            "never over its control: {t:?} {b:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn anchors_name_the_popups_corner() {
        let p = |above, edge| Placement {
            above,
            edge,
            room: px(0.),
            width: px(0.),
        };
        assert_eq!(p(false, Edge::Start).anchor(), Anchor::TopLeft);
        assert_eq!(p(false, Edge::End).anchor(), Anchor::TopRight);
        assert_eq!(p(true, Edge::Start).anchor(), Anchor::BottomLeft);
        assert_eq!(p(true, Edge::End).anchor(), Anchor::BottomRight);
        assert_eq!(
            physical_anchor(p(true, Edge::Start), true),
            Anchor::BottomRight
        );
    }
}
