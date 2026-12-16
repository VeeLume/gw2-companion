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
            .action(DialogAction::new("Keep the name", Emphasis::Secondary))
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
    assert!(cx.update(|window, cx| act_on_latest_toast(window, cx)));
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
    assert!(cx.update(|window, cx| focus_latest_toast(window, cx)));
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
    cx.update(|window, cx| focus_latest_toast(window, cx));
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
        assert!(is_compact(window));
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
