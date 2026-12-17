//! The keyboard in a window: buttons pressed by Enter and Space, the ring only after
//! keyboard focus, F6 through the regions, a list as one Tab stop.

use std::cell::RefCell;
use std::rc::Rc;

use super::{PaletteItem, add_palette_source};
use super::{Region, RegionExt as _, focus_visible, focused_region};
use crate::gpui::component::{Root, WindowExt as _};
use crate::gpui::prelude::*;
use crate::gpui::{
    self, Context, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Render,
    TestAppContext, VisualTestContext, Window, div, point, px,
};
use crate::parts::{Button, ListRow, RowList, Switch};

fn press(cx: &mut VisualTestContext, key: &str) {
    let keystroke = Keystroke::parse_with_os(key, gpui::OperatingSystem::Windows).unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// Tab as an app's root binds it (gpui-component's `Root`, absent in these tests): a
/// key, then focus to the next Tab stop.
fn tab(cx: &mut VisualTestContext) {
    press(cx, "tab");
    cx.update(|window, cx| {
        window.focus_next(cx);
        window.draw(cx).clear(cx);
    });
}

#[derive(Default)]
struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    fn push(&self) -> impl Fn(String) + 'static {
        let log = self.0.clone();
        move |s| log.borrow_mut().push(s)
    }
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.borrow_mut())
    }
}

struct Buttons {
    log: Rc<dyn Fn(String)>,
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let a = self.log.clone();
        let b = self.log.clone();
        let s = self.log.clone();
        div()
            .size(px(400.))
            .flex()
            .gap(px(8.))
            .child(Button::new("save", "Save").on_click(move |_, _, _| a("save".into())))
            .child(
                Button::new("off", "Disabled")
                    .disabled(true)
                    .on_click(move |_, _, _| b("disabled".into())),
            )
            .child(Switch::new("tray", false).on_change(move |on, _, _| s(format!("switch {on}"))))
    }
}

fn setup(cx: &mut TestAppContext) {
    cx.update(crate::init);
}

#[gpui::test]
fn a_button_takes_focus_by_tab_and_acts_on_enter_and_space(cx: &mut TestAppContext) {
    setup(cx);
    let log = Log::default();
    let push: Rc<dyn Fn(String)> = Rc::new(log.push());
    let (_, cx) = cx.add_window_view(move |_, _| Buttons { log: push });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    tab(cx);
    cx.update(|window, cx| assert!(window.focused(cx).is_some(), "Tab focused the button"));
    press(cx, "enter");
    press(cx, "space");
    assert_eq!(log.take(), vec!["save", "save"]);
    // The disabled button is no Tab stop: the next is the switch.
    tab(cx);
    press(cx, "space");
    assert_eq!(log.take(), vec!["switch true"]);
}

#[gpui::test]
fn a_click_presses_a_button_without_focusing_it(cx: &mut TestAppContext) {
    setup(cx);
    let log = Log::default();
    let push: Rc<dyn Fn(String)> = Rc::new(log.push());
    let (_, cx) = cx.add_window_view(move |_, _| Buttons { log: push });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_click(point(px(10.), px(10.)), Modifiers::default());
    assert_eq!(log.take(), vec!["save"]);
    cx.update(|window, cx| assert!(window.focused(cx).is_none()));
}

/// A focusable box that records whether it would draw its ring.
struct Ringed {
    focus: FocusHandle,
    other: FocusHandle,
    ring: Rc<RefCell<bool>>,
}

impl Render for Ringed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        *self.ring.borrow_mut() = focus_visible(&self.focus, window, cx);
        div()
            .size(px(400.))
            .child(
                div()
                    .id("first")
                    .track_focus(&self.other)
                    .tab_index(0)
                    .size(px(40.)),
            )
            .child(
                div()
                    .id("ringed")
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .absolute()
                    .top(px(100.))
                    .left(px(100.))
                    .size(px(40.)),
            )
    }
}

#[gpui::test]
fn the_ring_shows_after_keyboard_focus_only(cx: &mut TestAppContext) {
    setup(cx);
    let ring = Rc::new(RefCell::new(false));
    let shown = ring.clone();
    let (_, cx) = cx.add_window_view(move |_, cx| Ringed {
        focus: cx.focus_handle().tab_stop(true),
        other: cx.focus_handle().tab_stop(true),
        ring: shown,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // A click focuses it: no ring.
    cx.simulate_click(point(px(110.), px(110.)), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!*ring.borrow(), "no ring after a click");
    // Tab away and back: the ring shows.
    tab(cx);
    tab(cx);
    assert!(*ring.borrow(), "a ring after Tab");
    // Moving the mouse does not take it away; a click on it does.
    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(*ring.borrow(), "the ring stays while the mouse moves");
    cx.update(|window, cx| super::note_pointer(window, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!*ring.borrow(), "no ring once the mouse acted on it");
}

/// Three regions with a button each, marked in an order other than F6's.
struct Regions;

impl Render for Regions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let region = |id: &'static str, region: Region, window: &mut Window, cx: &mut gpui::App| {
            div()
                .id(id)
                .region(region, window, cx)
                .child(Button::new(id, id).on_click(|_, _, _| {}))
        };
        div()
            .size(px(400.))
            .child(region("main", Region::Main, window, cx))
            .child(region("detail", Region::Detail, window, cx))
            .child(region("sidebar", Region::Sidebar, window, cx))
    }
}

#[gpui::test]
fn f6_cycles_the_regions_in_order(cx: &mut TestAppContext) {
    setup(cx);
    let (_, cx) = cx.add_window_view(|_, _| Regions);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let mut visited = Vec::new();
    for _ in 0..4 {
        cx.simulate_keystrokes("f6");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        visited.push(cx.update(|window, cx| focused_region(window, cx)));
    }
    use Region::*;
    assert_eq!(
        visited,
        vec![Some(Sidebar), Some(Main), Some(Detail), Some(Sidebar)]
    );
    cx.simulate_keystrokes("shift-f6");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        cx.update(|window, cx| focused_region(window, cx)),
        Some(Detail)
    );
    // Focus landed on the region's button, from the keyboard: it is ringed.
    cx.update(|window, cx| {
        let focused = window.focused(cx).expect("focus in the region");
        assert!(focus_visible(&focused, window, cx));
    });
}

struct Fruit {
    log: Rc<dyn Fn(String)>,
}

impl Render for Fruit {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let select = self.log.clone();
        let open = self.log.clone();
        let rows = ["Apple", "Banana", "Cherry", "Mango"]
            .into_iter()
            .map(|name| ListRow::new(name, name))
            .collect();
        div().size(px(400.)).child(
            RowList::new("fruit", rows)
                .on_select(move |row, _, _| select(format!("select {row}")))
                .on_open(move |row, _, _| open(format!("open {row}"))),
        )
    }
}

#[gpui::test]
fn a_list_is_one_tab_stop_with_arrows_letters_enter_and_space(cx: &mut TestAppContext) {
    setup(cx);
    let log = Log::default();
    let push: Rc<dyn Fn(String)> = Rc::new(log.push());
    let (_, cx) = cx.add_window_view(move |_, _| Fruit { log: push });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    tab(cx);
    cx.simulate_keystrokes("down down enter");
    cx.simulate_keystrokes("m space");
    cx.simulate_keystrokes("home space");
    assert_eq!(log.take(), vec!["open 1", "select 3", "select 0"]);
    // One Tab stop: Tab leaves the list (wrapping back to it, the only stop).
    cx.update(|window, cx| {
        let focused = window.focused(cx);
        window.focus_next(cx);
        assert_eq!(window.focused(cx), focused);
    });
}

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

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn ctrl_k_finds_and_runs_an_item(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let log = Log::default();
    let push: Rc<dyn Fn(String)> = Rc::new(log.push());
    cx.update(|cx| {
        add_palette_source(
            move |_, _| {
                ["Oak table", "Walnut shelf"]
                    .into_iter()
                    .map(|name| {
                        let push = push.clone();
                        PaletteItem::new("Order", name, name, move |_, _| push(name.to_string()))
                    })
                    .collect()
            },
            cx,
        );
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Host {
            trigger: cx.focus_handle(),
        });
        Root::new(view, window, cx)
    });
    cx.simulate_resize(gpui::size(px(900.), px(700.)));
    settle(cx);
    cx.simulate_keystrokes("ctrl-k");
    settle(cx);
    // The first item is highlighted: Enter runs it.
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(log.take(), vec!["Oak table"]);
    assert_eq!(
        cx.update(|_, cx| super::recent_items(cx)),
        vec![gpui::SharedString::from("Oak table")]
    );
    cx.simulate_keystrokes("ctrl-k");
    settle(cx);
    cx.simulate_input("wal");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(log.take(), vec!["Walnut shelf"]);
}

/// Ctrl+/ opens the shortcuts page in a side sheet that names it once: the sheet's
/// title, not the page's too. On its own (a settings page) the page has its title.
#[gpui::test]
fn the_shortcuts_sheet_shows_its_title_once(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Host {
            trigger: cx.focus_handle(),
        });
        Root::new(view, window, cx)
    });
    cx.simulate_resize(gpui::size(px(900.), px(700.)));
    settle(cx);
    cx.simulate_keystrokes("ctrl-/");
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    assert!(cx.debug_bounds("shortcuts-page-untitled").is_some());
    assert!(cx.debug_bounds("shortcuts-page-titled").is_none());

    struct PageHost(gpui::AnyView);
    impl Render for PageHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }
    let (_, cx) = cx.add_window_view(|window, cx| PageHost(super::shortcuts_view(window, cx)));
    settle(cx);
    assert!(cx.debug_bounds("shortcuts-page-titled").is_some());
}
