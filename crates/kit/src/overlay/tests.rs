use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use super::*;
use crate::gpui::component::{Root, WindowExt as _};
use crate::gpui::{
    self, Context, Entity, FocusHandle, IntoElement, Render, TestAppContext, VisualTestContext,
    div, px, size,
};

/// A view with one focusable element: what opens the overlays.
struct Host {
    trigger: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(div().id("trigger").size(px(40.)).track_focus(&self.trigger))
    }
}

fn window(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let host = Rc::new(RefCell::new(None));
    let slot = host.clone();
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| Host {
            trigger: cx.focus_handle(),
        });
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(900.), px(700.)));
    let host = host.borrow().clone().expect("host built");
    let trigger = host.read_with(vcx, |h, _| h.trigger.clone());
    vcx.update(|window, cx| trigger.focus(window, cx));
    settle(vcx);
    (host, vcx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

fn trigger_focused(host: &Entity<Host>, cx: &mut VisualTestContext) -> bool {
    let trigger = host.read_with(cx, |h, _| h.trigger.clone());
    cx.update(|window, _| trigger.is_focused(window))
}

#[derive(Default)]
struct Counts {
    removed: Cell<u32>,
    restored: Cell<u32>,
    committed: Cell<u32>,
}

impl Counts {
    fn get(&self) -> (u32, u32, u32) {
        (
            self.removed.get(),
            self.restored.get(),
            self.committed.get(),
        )
    }
}

fn removal(counts: &Rc<Counts>) -> Removal {
    let (a, b, c) = (counts.clone(), counts.clone(), counts.clone());
    Removal::new("Delete 3 orders", "3 orders deleted")
        .consequence("Their price history goes with them.")
        .keep("Keep them")
        .on_remove(move |_, _| a.removed.set(a.removed.get() + 1))
        .on_restore(move |_, _| b.restored.set(b.restored.get() + 1))
        .on_commit(move |_, _| c.committed.set(c.committed.get() + 1))
}

fn labels(menu: &Menu) -> Vec<String> {
    menu.arranged()
        .iter()
        .map(|e| match e {
            MenuEntry::Item(item) => item.label().to_string(),
            MenuEntry::Separator => "-".to_string(),
        })
        .collect()
}

#[test]
fn the_destructive_item_comes_last_after_a_separator() {
    let menu = Menu::new()
        .separator()
        .item(MenuItem::new("Delete").destructive())
        .item(MenuItem::new("Rename").shortcut("F2"))
        .separator()
        .separator()
        .item(MenuItem::new("Pinned").toggle(true))
        .separator();
    assert_eq!(labels(&menu), ["Rename", "-", "Pinned", "-", "Delete"]);
    let only = Menu::new().item(MenuItem::new("Delete").destructive());
    assert_eq!(labels(&only), ["Delete"]);
}

#[gpui::test]
fn esc_closes_a_dialog_and_focus_returns(cx: &mut TestAppContext) {
    let (host, cx) = window(cx);
    cx.update(|window, cx| {
        Dialog::new("Rename list")
            .action(OverlayAction::new("Keep the name", Emphasis::Secondary))
            .open(window, cx)
    });
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(!trigger_focused(&host, cx), "the dialog holds focus");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(trigger_focused(&host, cx), "focus is back on the trigger");
}

#[gpui::test]
fn esc_closes_a_sheet_and_focus_returns(cx: &mut TestAppContext) {
    let (host, cx) = window(cx);
    cx.update(|window, cx| {
        Sheet::new("Order 42")
            .content(|_, _| "Details")
            .open(window, cx)
    });
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
    assert!(trigger_focused(&host, cx));
}

#[gpui::test]
fn one_overlay_at_a_time_and_toasts_stand_beside(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    cx.update(|window, cx| Dialog::new("Rename list").open(window, cx));
    settle(cx);
    cx.update(|window, cx| Sheet::new("Order 42").open(window, cx));
    settle(cx);
    cx.update(|window, cx| {
        assert!(!window.has_active_dialog(cx), "the sheet closed the dialog");
        assert!(window.has_active_sheet(cx));
        assert_eq!(open_overlay(window, cx), Some(OverlayKind::Sheet));
    });
    cx.update(|window, cx| Dialog::new("Rename list").open(window, cx));
    settle(cx);
    cx.update(|window, cx| {
        assert!(!window.has_active_sheet(cx), "the dialog closed the sheet");
        assert!(window.has_active_dialog(cx));
    });
    cx.update(|window, cx| Toast::new("Settings saved").show(window, cx));
    settle(cx);
    cx.update(|window, cx| {
        assert!(window.has_active_dialog(cx), "a toast closes nothing");
        assert_eq!(toast_count(window, cx), 1);
        close_overlay(window, cx);
    });
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui::test]
fn undo_restores_and_never_commits(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let counts = Rc::new(Counts::default());
    let flow = removal(&counts);
    cx.update(|window, cx| flow.run(Guard::Undo, window, cx));
    settle(cx);
    assert_eq!(counts.get(), (1, 0, 0), "marked gone at once");
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 1);
    assert!(cx.update(act_on_latest_toast));
    cx.executor().advance_clock(Duration::from_secs(10));
    settle(cx);
    assert_eq!(counts.get(), (1, 1, 0));
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 0);
}

#[gpui::test]
fn the_toast_running_out_commits(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let counts = Rc::new(Counts::default());
    let flow = removal(&counts);
    cx.update(|window, cx| flow.run(Guard::Undo, window, cx));
    settle(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    settle(cx);
    assert_eq!(counts.get(), (1, 0, 0), "not before the toast ends");
    cx.executor().advance_clock(Duration::from_secs(10));
    settle(cx);
    assert_eq!(counts.get(), (1, 0, 1));
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 0);
}

#[gpui::test]
fn confirm_commits_and_keep_does_nothing(cx: &mut TestAppContext) {
    let (host, cx) = window(cx);
    let counts = Rc::new(Counts::default());

    // Keep: focus starts on the first button, the other choice.
    let flow = removal(&counts);
    cx.update(|window, cx| flow.run(Guard::Confirm, window, cx));
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    cx.simulate_keystrokes("enter");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(counts.get(), (0, 0, 0));
    assert!(trigger_focused(&host, cx));

    // Esc is the other choice too.
    let flow = removal(&counts);
    cx.update(|window, cx| flow.run(Guard::Confirm, window, cx));
    settle(cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(counts.get(), (0, 0, 0));

    // The action button: Tab to it, Enter.
    let flow = removal(&counts);
    cx.update(|window, cx| flow.run(Guard::Confirm, window, cx));
    settle(cx);
    cx.simulate_keystrokes("tab enter");
    settle(cx);
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(counts.get(), (1, 0, 1));
}

/// The dialog's buttons are the kit's: Tab moves between them with the focus ring
/// shown, and Enter presses the one focused.
#[gpui::test]
fn enter_presses_the_focused_dialog_button_and_tab_shows_the_ring(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let (a, b) = (pressed.clone(), pressed.clone());
    cx.update(|window, cx| {
        Dialog::new("Rename list")
            .action(
                OverlayAction::new("Keep the name", Emphasis::Secondary)
                    .on_press(move |_, _| a.borrow_mut().push("keep")),
            )
            .action(
                OverlayAction::new("Rename", Emphasis::Primary)
                    .on_press(move |_, _| b.borrow_mut().push("rename")),
            )
            .open(window, cx)
    });
    settle(cx);
    cx.simulate_keystrokes("tab");
    settle(cx);
    cx.update(|window, cx| {
        let focused = window.focused(cx).expect("a button has focus");
        assert!(
            crate::keyboard::focus_visible(&focused, window, cx),
            "focus came by Tab"
        );
    });
    assert!(
        cx.debug_bounds("focus-ring").is_some(),
        "the focused button draws the ring"
    );
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(
        *pressed.borrow(),
        ["rename"],
        "Enter pressed the focused button"
    );
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui::test]
fn the_keyboard_reaches_a_toast_and_returns(cx: &mut TestAppContext) {
    let (host, cx) = window(cx);
    let undone = Rc::new(Cell::new(false));
    let flag = undone.clone();
    cx.update(|window, cx| {
        Toast::new("Order archived")
            .action("Undo", move |_, _| flag.set(true))
            .show(window, cx)
    });
    settle(cx);
    assert!(cx.update(focus_latest_toast));
    settle(cx);
    assert!(!trigger_focused(&host, cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(undone.get(), "Enter runs the action");
    assert!(trigger_focused(&host, cx), "focus is back where it was");

    // Esc dismisses; the toast ends as closed.
    let ended = Rc::new(RefCell::new(None));
    let slot = ended.clone();
    cx.update(|window, cx| {
        Toast::new("Settings saved")
            .on_end(move |end, _, _| *slot.borrow_mut() = Some(end))
            .show(window, cx)
    });
    settle(cx);
    cx.update(focus_latest_toast);
    settle(cx);
    cx.simulate_keystrokes("escape");
    cx.executor().advance_clock(Duration::from_secs(2));
    settle(cx);
    assert_eq!(*ended.borrow(), Some(ToastEnd::Closed));
    assert!(trigger_focused(&host, cx));
}

#[gpui::test]
fn a_compact_window_opens_menus_as_bottom_sheets(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    cx.simulate_resize(size(px(400.), px(700.)));
    settle(cx);
    let chosen = Rc::new(Cell::new(false));
    let flag = chosen.clone();
    cx.update(|window, cx| {
        assert!(as_bottom_sheet(window));
        let menu = Menu::new().item(MenuItem::new("Rename").on_select(move |_, _| flag.set(true)));
        menu::open_menu_sheet(menu, window, cx);
    });
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(chosen.get());
    assert!(!cx.update(|window, cx| window.has_active_sheet(cx)));
}

/// A view with a popover button in its top left corner, nothing else.
struct PopoverHost {
    dismiss: bool,
}

impl Render for PopoverHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().p(px(10.)).child(
            PopoverButton::new("quantity", "Change quantity")
                .title("Quantity")
                .content(|_, _| {
                    div()
                        .debug_selector(|| "popover-content".into())
                        .size(px(40.))
                })
                .dismiss_on_outside_click(self.dismiss),
        )
    }
}

fn popover_window(dismiss: bool, cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| PopoverHost { dismiss });
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(900.), px(700.)));
    settle(vcx);
    vcx
}

fn popover_open(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("popover-content").is_some()
}

fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_click(gpui::point(px(x), px(y)), gpui::Modifiers::default());
    settle(cx);
}

#[gpui::test]
fn a_click_outside_closes_a_popover(cx: &mut TestAppContext) {
    let cx = popover_window(true, cx);
    click(cx, 30., 25.);
    assert!(popover_open(cx), "the button opens it");
    let content = cx.debug_bounds("popover-content").expect("open");
    click(cx, content.center().x.into(), content.center().y.into());
    assert!(popover_open(cx), "a click inside keeps it");
    click(cx, 600., 500.);
    assert!(!popover_open(cx), "a click outside closes it");
}

#[gpui::test]
fn a_popover_can_stay_open_on_a_click_outside(cx: &mut TestAppContext) {
    let cx = popover_window(false, cx);
    click(cx, 30., 25.);
    assert!(popover_open(cx));
    click(cx, 600., 500.);
    assert!(popover_open(cx), "the app asked it to stay");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!popover_open(cx), "Esc always closes it");
}

#[gpui::test]
fn a_popover_button_closes_it_and_then_acts(cx: &mut TestAppContext) {
    let pressed = Rc::new(Cell::new(0));
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let flag = pressed.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        struct WithAction(Rc<Cell<u32>>);
        impl Render for WithAction {
            fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
                let pressed = self.0.clone();
                div().size_full().p(px(10.)).child(
                    PopoverButton::new("quantity", "Change quantity")
                        .content(|_, _| {
                            div()
                                .debug_selector(|| "popover-content".into())
                                .size(px(40.))
                        })
                        .action(
                            OverlayAction::new("Apply", Emphasis::Primary)
                                .on_press(move |_, _| pressed.set(pressed.get() + 1)),
                        ),
                )
            }
        }
        let view = cx.new(|_| WithAction(flag));
        Root::new(view, window, cx)
    });
    cx.simulate_resize(size(px(900.), px(700.)));
    settle(cx);
    click(cx, 30., 25.);
    assert!(popover_open(cx));
    // The button: 16 px under the content, at the right edge inside the inset of a
    // 320 px popover that starts under the trigger.
    let content = cx.debug_bounds("popover-content").expect("open");
    let padding = cx.update(|_, cx| tokens(cx).metrics.overlay);
    let right = content.left() + px(320.) - padding * 2.;
    click(
        cx,
        f32::from(right) - 10.,
        f32::from(content.bottom() + space::S16) + 10.,
    );
    assert_eq!(pressed.get(), 1);
    assert!(!popover_open(cx), "the button closed it");
}

fn sheet_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_sheet(cx))
}

#[gpui::test]
fn a_sheet_stays_on_a_click_beside_it_unless_told(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    cx.update(|window, cx| {
        Sheet::new("Order 42")
            .content(|_, _| "Details")
            .open(window, cx)
    });
    settle(cx);
    click(cx, 200., 400.);
    assert!(
        sheet_open(cx),
        "by default the content beside it stays usable"
    );
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!sheet_open(cx));

    cx.update(|window, cx| {
        Sheet::new("Order 42")
            .content(|_, _| "Details")
            .dismiss_on_outside_click(true)
            .open(window, cx)
    });
    settle(cx);
    // The sheet is 360 px wide at the right edge of a 900 px window.
    click(cx, 800., 400.);
    assert!(sheet_open(cx), "a press on the sheet keeps it");
    click(cx, 200., 400.);
    assert!(!sheet_open(cx), "a press beside it closes it");
}

fn dialog_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

#[gpui::test]
fn dialogs_close_on_a_click_outside_by_their_kind_or_the_apps_choice(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let outside = |cx: &mut VisualTestContext| click(cx, 40., 650.);

    // A question: the click outside is the other choice.
    let question = Dialog::new("Delete 3 orders?");
    assert!(question.dismisses_on_outside_click());
    cx.update(|window, cx| question.open(window, cx));
    settle(cx);
    outside(cx);
    assert!(!dialog_open(cx), "a question closes");

    // With input: it stays, the input would be lost.
    let form = Dialog::new("Rename list").content(|_, _| "A field");
    assert!(!form.dismisses_on_outside_click());
    cx.update(|window, cx| form.open(window, cx));
    settle(cx);
    outside(cx);
    assert!(dialog_open(cx), "a dialog with input stays");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!dialog_open(cx), "Esc closes it");

    // The app decides otherwise, both ways.
    let form = Dialog::new("Rename list")
        .content(|_, _| "A field")
        .dismiss_on_outside_click(true);
    cx.update(|window, cx| form.open(window, cx));
    settle(cx);
    outside(cx);
    assert!(!dialog_open(cx));
    let question = Dialog::new("Delete 3 orders?").dismiss_on_outside_click(false);
    cx.update(|window, cx| question.open(window, cx));
    settle(cx);
    outside(cx);
    assert!(dialog_open(cx));
}

#[gpui::test]
fn dialogs_dim_with_the_palettes_scrim(cx: &mut TestAppContext) {
    use crate::{Appearance, ColorScheme};
    use gpui_kit::component::ActiveTheme as _;

    cx.update(|cx| {
        crate::init(cx);
        for (scheme, alpha) in [(ColorScheme::Dark, 0.40), (ColorScheme::Light, 0.25)] {
            crate::theme::apply(
                Appearance {
                    scheme,
                    ..Appearance::default()
                },
                None,
                cx,
            );
            let scrim = tokens(cx).color.role.scrim;
            assert!((scrim.a - alpha).abs() < 0.01, "{scheme:?}: {scrim:?}");
            assert_eq!(scrim.l, 0., "black");
            // gpui-component paints its dialog overlay (and only that: the kit's
            // sheets and popovers have none) with the theme's overlay colour.
            let overlay = cx.theme().overlay;
            assert!(
                (overlay.a - scrim.a).abs() < 0.01 && overlay.l < 0.01,
                "{scheme:?}: the dialog overlay is {overlay:?}, not the scrim {scrim:?}"
            );
        }
    });
}

#[test]
fn widths_hold_to_their_kind() {
    assert_eq!(clamp_width(px(900.), &DIALOG_WIDTH), px(520.));
    assert_eq!(clamp_width(px(100.), &DIALOG_WIDTH), px(400.));
    assert_eq!(clamp_width(px(500.), &POPOVER_WIDTH), px(360.));
    assert_eq!(clamp_width(px(200.), &POPOVER_WIDTH), px(280.));
    assert_eq!(clamp_width(px(300.), &POPOVER_WIDTH), px(300.));
}

#[gpui::test]
fn a_popover_with_a_focused_field_closes_on_a_click_outside(cx: &mut TestAppContext) {
    use gpui_kit::component::input::InputState;
    struct FieldHost(Option<Entity<InputState>>);
    impl Render for FieldHost {
        fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let field = self
                .0
                .get_or_insert_with(|| cx.new(|cx| InputState::new(window, cx)))
                .clone();
            div()
                .size_full()
                .p(px(10.))
                .child(PopoverButton::new("day", "Pick").content(move |_, _| {
                    div()
                        .debug_selector(|| "popover-content".into())
                        .child(crate::parts::TextField::new(&field))
                }))
        }
    }
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| FieldHost(None));
        Root::new(view, window, cx)
    });
    cx.simulate_resize(size(px(900.), px(700.)));
    settle(cx);
    click(cx, 20., 25.);
    assert!(popover_open(cx));
    let content = cx.debug_bounds("popover-content").expect("open");
    click(cx, content.center().x.into(), content.center().y.into());
    assert!(popover_open(cx));
    click(cx, 600., 500.);
    assert!(!popover_open(cx), "closes with a focused field");
}

/// A save that refuses keeps its dialog open with what was typed; once it accepts,
/// the dialog closes.
#[gpui::test]
fn a_refused_save_keeps_the_dialog_open(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let accept = Rc::new(Cell::new(false));
    let tries = Rc::new(Cell::new(0));
    let (a, n) = (accept.clone(), tries.clone());
    cx.update(|window, cx| {
        Dialog::new("Rename list")
            .content(|_, _| "A field")
            .action(OverlayAction::new("Keep the name", Emphasis::Secondary))
            .action(
                OverlayAction::new("Rename", Emphasis::Primary).on_submit(move |_, _| {
                    n.set(n.get() + 1);
                    if a.get() {
                        AfterPress::Close
                    } else {
                        AfterPress::StayOpen
                    }
                }),
            )
            .open(window, cx)
    });
    settle(cx);
    // Tab to the second button (the first has focus), Enter presses it.
    cx.simulate_keystrokes("tab enter");
    settle(cx);
    assert_eq!(tries.get(), 1);
    assert!(dialog_open(cx), "refused: it stays open");
    accept.set(true);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(tries.get(), 2);
    assert!(!dialog_open(cx), "accepted: it closes");
}

/// A popover button `bottom` px from the window's bottom edge.
struct PlacedHost {
    bottom: f32,
    applied: Rc<Cell<u32>>,
    cancelled: Rc<Cell<u32>>,
}

impl Render for PlacedHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let (applied, cancelled) = (self.applied.clone(), self.cancelled.clone());
        div().size_full().relative().child(
            div()
                .absolute()
                .left(px(10.))
                .bottom(px(self.bottom))
                .debug_selector(|| "popover-trigger".into())
                .child(
                    PopoverButton::new("quantity", "Change quantity")
                        .content(|_, _| {
                            div()
                                .debug_selector(|| "popover-content".into())
                                .w(px(120.))
                                .h(px(160.))
                        })
                        .confirm(
                            OverlayAction::new("Apply", Emphasis::Primary)
                                .on_press(move |_, _| applied.set(applied.get() + 1)),
                        )
                        .on_cancel(move |_, _| cancelled.set(cancelled.get() + 1)),
                ),
        )
    }
}

fn placed_window(
    bottom: f32,
    cx: &mut TestAppContext,
) -> (Rc<Cell<u32>>, Rc<Cell<u32>>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let (applied, cancelled) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (_, vcx) = cx.add_window_view({
        let (applied, cancelled) = (applied.clone(), cancelled.clone());
        move |window, cx| {
            let view = cx.new(|_| PlacedHost {
                bottom,
                applied,
                cancelled,
            });
            Root::new(view, window, cx)
        }
    });
    vcx.simulate_resize(size(px(900.), px(700.)));
    settle(vcx);
    (applied, cancelled, vcx)
}

fn open_placed(
    cx: &mut VisualTestContext,
) -> (gpui::Bounds<gpui::Pixels>, gpui::Bounds<gpui::Pixels>) {
    let trigger = cx.debug_bounds("popover-trigger").expect("drawn");
    click(
        cx,
        f32::from(trigger.center().x),
        f32::from(trigger.center().y),
    );
    settle(cx);
    let content = cx.debug_bounds("popover-content").expect("open");
    (trigger, content)
}

/// Below its trigger where there is room, a small gap away, never over it.
#[gpui::test]
fn a_popover_opens_below_its_trigger(cx: &mut TestAppContext) {
    let (_, _, cx) = placed_window(600., cx);
    let (trigger, content) = open_placed(cx);
    assert!(
        content.top() > trigger.bottom(),
        "below: {trigger:?} {content:?}"
    );
    assert!(
        content.top() - trigger.bottom() <= px(4. + 8. + 2.),
        "close below it"
    );
}

/// Near the window's bottom edge it opens above its trigger rather than over it.
#[gpui::test]
fn a_popover_near_the_bottom_opens_above_and_never_covers_its_trigger(cx: &mut TestAppContext) {
    let (_, _, cx) = placed_window(20., cx);
    let (trigger, content) = open_placed(cx);
    assert!(
        content.bottom() < trigger.top(),
        "above: {trigger:?} {content:?}"
    );
    assert!(
        trigger.top() - content.bottom() <= px(4. + 8. + 2.),
        "close above it"
    );
}

/// An edit popover: Enter applies its one button; Esc cancels without applying.
#[gpui::test]
fn an_edit_popover_applies_on_enter_and_cancels_on_esc(cx: &mut TestAppContext) {
    let (applied, cancelled, cx) = placed_window(600., cx);
    open_placed(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!((applied.get(), cancelled.get()), (1, 0), "Enter applied");
    assert!(
        cx.debug_bounds("popover-content").is_none(),
        "and closed it"
    );

    open_placed(cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!((applied.get(), cancelled.get()), (1, 1), "Esc cancelled");
    assert!(cx.debug_bounds("popover-content").is_none());
}
