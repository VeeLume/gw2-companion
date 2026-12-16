//! The placement rule, measured on drawn popups: a menu and a popover opened by a click
//! next to the window's start edge, in the middle and against its end edge.

use super::click_tests::{at_place, click_on, scene, settle, sort_menu};
use super::*;
use crate::gpui::base::LayoutDirection;
use crate::gpui::{self, Bounds, Pixels, TestAppContext, VisualTestContext, div, px};

/// Where a control sits: `left` or `right` px from that edge, `top` px down.
#[derive(Clone, Copy, Debug)]
enum Spot {
    Start,
    Middle,
    End,
}

impl Spot {
    fn place(self) -> (Option<f32>, Option<f32>) {
        match self {
            // At the window's margin: as far toward the edge as a popup can line up.
            Spot::Start => (Some(8.), None),
            Spot::Middle => (Some(400.), None),
            Spot::End => (None, Some(8.)),
        }
    }
}

const SPOTS: [Spot; 3] = [Spot::Start, Spot::Middle, Spot::End];

fn open<'a>(
    cx: &'a mut TestAppContext,
    spot: Spot,
    top: f32,
    control: impl Fn() -> AnyElement + 'static,
    surface: &'static str,
) -> (Bounds<Pixels>, Bounds<Pixels>, &'a mut VisualTestContext) {
    let (left, right) = spot.place();
    let cx = scene(900., 600., cx, move |_, _| {
        at_place(left, right, top, control())
    });
    let trigger = click_on(cx, "trigger");
    let popup = cx
        .debug_bounds(surface)
        .unwrap_or_else(|| panic!("{surface} opened at {spot:?}"));
    (trigger, popup, cx)
}

/// Its visible edge (the ring just outside its surface) on one of the control's edges,
/// one gap below it.
fn lined_up_below(trigger: Bounds<Pixels>, popup: Bounds<Pixels>, spot: Spot) {
    let popup = popup.dilate(RING);
    match spot {
        Spot::End => assert_eq!(popup.right(), trigger.right(), "{spot:?}: end edge"),
        _ => assert_eq!(popup.left(), trigger.left(), "{spot:?}: start edge"),
    }
    assert_eq!(
        popup.top() - trigger.bottom(),
        POPOVER_GAP,
        "{spot:?}: the gap"
    );
}

#[gpui::test]
fn a_menu_lines_up_with_its_button_wherever_it_is(cx: &mut TestAppContext) {
    for spot in SPOTS {
        let mut app = cx.clone();
        let (trigger, menu, cx) = open(
            &mut app,
            spot,
            40.,
            || sort_menu().into_any_element(),
            "kit-menu-surface",
        );
        lined_up_below(trigger, menu, spot);
        assert!(
            menu.dilate(RING).size.width >= trigger.size.width,
            "as wide as its button"
        );
        // The items' text starts where the button's label does: its border and padding.
        let label = cx.debug_bounds("kit-menu-label").expect("an item");
        assert_eq!(
            label.left() - trigger.left(),
            px(13.),
            "{spot:?}: text on text"
        );
    }
}

#[gpui::test]
fn an_icon_menu_lines_up_with_its_button(cx: &mut TestAppContext) {
    for spot in SPOTS {
        let mut app = cx.clone();
        let (trigger, menu, _) = open(
            &mut app,
            spot,
            40.,
            || {
                MenuButton::new("more", "More actions", |_, _| {
                    Menu::new()
                        .item(MenuItem::new("Copy number"))
                        .item(MenuItem::new("Delete").destructive())
                })
                .icon(crate::icons::Icon::More)
                .into_any_element()
            },
            "kit-menu-surface",
        );
        lined_up_below(trigger, menu, spot);
    }
}

fn summary() -> AnyElement {
    PopoverButton::new("summary", "Order 42")
        .title("Order 42")
        .body("Three lines, due Friday.")
        .into_any_element()
}

#[gpui::test]
fn a_popover_lines_up_with_its_button_wherever_it_is(cx: &mut TestAppContext) {
    for spot in SPOTS {
        let mut app = cx.clone();
        let (trigger, popover, _) = open(&mut app, spot, 40., summary, "kit-popover-surface");
        lined_up_below(trigger, popover, spot);
    }
}

#[gpui::test]
fn near_the_bottom_a_menu_opens_above_one_gap_away(cx: &mut TestAppContext) {
    let (trigger, menu, _) = open(
        cx,
        Spot::Middle,
        560.,
        || sort_menu().into_any_element(),
        "kit-menu-surface",
    );
    let menu = menu.dilate(RING);
    assert_eq!(trigger.top() - menu.bottom(), POPOVER_GAP);
    assert_eq!(menu.left(), trigger.left());
}

#[gpui::test]
fn an_edit_popover_hugs_its_row(cx: &mut TestAppContext) {
    let (trigger, popover, cx) = open(
        cx,
        Spot::End,
        40.,
        || {
            PopoverButton::new("lead-time", "Change")
                .content(|_, cx| {
                    div()
                        .debug_selector(|| "edit-control".into())
                        .w(px(120.))
                        .h(tokens(cx).metrics.control)
                })
                .confirm(OverlayAction::new("Apply", Emphasis::Primary))
                .into_any_element()
        },
        "kit-popover-surface",
    );
    lined_up_below(trigger, popover, Spot::End);
    let control = cx.debug_bounds("edit-control").expect("drawn");
    let inset = cx.update(|_, cx| tokens(cx).metrics.overlay);
    assert_eq!(
        control.left() - popover.left(),
        inset,
        "the inset at its start"
    );
    assert_eq!(control.top() - popover.top(), inset, "and above");
    assert_eq!(
        popover.size.height,
        control.size.height + inset * 2.,
        "one row of controls and the inset around it, nothing more"
    );
}

#[gpui::test]
fn right_to_left_a_menu_starts_from_its_buttons_right_edge(cx: &mut TestAppContext) {
    cx.update(|cx| LayoutDirection::Rtl.set_global(cx));
    let (trigger, menu, _) = open(
        cx,
        Spot::Middle,
        40.,
        || sort_menu().into_any_element(),
        "kit-menu-surface",
    );
    let menu = menu.dilate(RING);
    assert_eq!(menu.right(), trigger.right(), "the start edge is the right");
    assert_eq!(menu.top() - trigger.bottom(), POPOVER_GAP);
}

#[gpui::test]
fn the_center_lines_up_with_the_bell_in_the_title_bar(cx: &mut TestAppContext) {
    let cx = scene(900., 600., cx, |_, _| {
        div()
            .size_full()
            .child(
                crate::parts::TitleBar::new().bell(
                    div()
                        .debug_selector(|| "bell".into())
                        .child(crate::notify::Bell::new()),
                ),
            )
            .into_any_element()
    });
    let bell = click_on(cx, "bell");
    settle(cx);
    let center = cx
        .debug_bounds("kit-center-surface")
        .expect("open")
        .dilate(RING);
    assert_eq!(
        center.right(),
        bell.right(),
        "in the end corner: the end edge"
    );
    assert_eq!(center.top() - bell.bottom(), POPOVER_GAP);
}
