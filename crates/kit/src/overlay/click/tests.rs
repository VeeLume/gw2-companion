//! Every anchored popup opens from a real click on its trigger: a mouse down and up at
//! the trigger's bounds, as a user's press, not a focus and Enter or a call.

use std::rc::Rc;

use super::*;
use crate::gpui::component::{Root, WindowExt as _};
use crate::gpui::{
    self, AnyElement, Bounds, Context, IntoElement, Modifiers, Pixels, Render, TestAppContext,
    VisualTestContext, div, px, size,
};

type Build = Rc<dyn Fn(&mut Window, &mut Context<'_, Scene>) -> AnyElement>;

/// A window drawing whatever `build` gives.
pub(super) struct Scene {
    build: Build,
}

impl Render for Scene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        (self.build.clone())(window, cx)
    }
}

pub(super) fn scene(
    width: f32,
    height: f32,
    cx: &mut TestAppContext,
    build: impl Fn(&mut Window, &mut Context<'_, Scene>) -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        // Once per app: a test may open several windows.
        if !cx.has_global::<crate::Tokens>() {
            crate::init(cx);
        }
        crate::motion::set_enabled(false, cx);
        crate::l10n::set_locale(crate::l10n::Locale::EN, cx);
    });
    let build: Build = Rc::new(build);
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|_| Scene {
            build: build.clone(),
        });
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(width), px(height)));
    settle(vcx);
    vcx
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

/// A press and release at the middle of what `selector` marks.
pub(super) fn click_on(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
    bounds
}

pub(super) fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui::test]
fn a_click_on_the_bell_in_the_title_bar_opens_the_center(cx: &mut TestAppContext) {
    let cx = scene(900., 600., cx, |_, _| {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div().w_full().child(
                    crate::parts::TitleBar::new().bell(
                        div()
                            .debug_selector(|| "bell".into())
                            .child(crate::notify::Bell::new()),
                    ),
                ),
            )
            .into_any_element()
    });
    click_on(cx, "bell");
    assert!(shown(cx, "kit-center-surface"), "the center opened");
    click_on(cx, "bell");
    assert!(!shown(cx, "kit-center-surface"), "a second click closes it");
}

#[gpui::test]
fn a_click_on_the_date_button_in_a_sheet_opens_the_calendar(cx: &mut TestAppContext) {
    let cx = scene(1000., 700., cx, |_, _| div().size_full().into_any_element());
    cx.update(|window, cx| {
        let form = cx.new(|cx| {
            crate::parts::Form::save_together(
                vec![crate::parts::Field::date("due", "Due")],
                |_, _| gpui::Task::ready(Ok(())),
                window,
                cx,
            )
        });
        Sheet::new("New order")
            .content(move |_, cx| form.read(cx).field("due"))
            .open(window, cx);
    });
    settle(cx);
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
    click_on(cx, "kit-date-button");
    assert!(shown(cx, "kit-picker"), "the calendar opened");
    assert!(
        cx.update(|window, cx| window.has_active_sheet(cx)),
        "the sheet it came from stays"
    );
    click_on(cx, "kit-date-button");
    assert!(!shown(cx, "kit-picker"), "its button closes it");
    assert!(cx.update(|window, cx| window.has_active_sheet(cx)));
}

/// A control at a place in the window, marked "trigger".
pub(super) fn at_place(
    left: Option<f32>,
    right: Option<f32>,
    top: f32,
    control: AnyElement,
) -> AnyElement {
    div()
        .size_full()
        .relative()
        .child(
            div()
                .absolute()
                .top(px(top))
                .when_some(left, |d, x| d.left(px(x)))
                .when_some(right, |d, x| d.right(px(x)))
                .debug_selector(|| "trigger".into())
                .child(control),
        )
        .into_any_element()
}

pub(super) fn sort_menu() -> MenuButton {
    MenuButton::new("sort", "Number, newest first", |_, _| {
        Menu::new()
            .item(MenuItem::new("Number, newest first").toggle(true))
            .item(MenuItem::new("Number, oldest first").toggle(false))
            .item(MenuItem::new("Due, soonest first").toggle(false))
    })
}

#[gpui::test]
fn a_click_on_a_menu_button_opens_its_menu(cx: &mut TestAppContext) {
    let cx = scene(900., 600., cx, |_, _| {
        at_place(Some(40.), None, 40., sort_menu().into_any_element())
    });
    click_on(cx, "trigger");
    assert!(shown(cx, "kit-menu-surface"), "the menu opened");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shown(cx, "kit-menu-surface"), "Esc closes it");
}

#[gpui::test]
fn a_click_on_an_icon_menu_button_opens_its_menu(cx: &mut TestAppContext) {
    let cx = scene(900., 600., cx, |_, _| {
        at_place(
            None,
            Some(16.),
            40.,
            MenuButton::new("more", "More actions", |_, _| {
                Menu::new().item(MenuItem::new("Copy number"))
            })
            .icon(crate::icons::Icon::More)
            .into_any_element(),
        )
    });
    click_on(cx, "trigger");
    assert!(shown(cx, "kit-menu-surface"), "the menu opened");
}

#[gpui::test]
fn a_click_on_a_popover_button_opens_it(cx: &mut TestAppContext) {
    let cx = scene(900., 600., cx, |_, _| {
        at_place(
            Some(40.),
            None,
            40.,
            PopoverButton::new("summary", "Order 42")
                .title("Order 42")
                .body("Three lines, due Friday.")
                .into_any_element(),
        )
    });
    click_on(cx, "trigger");
    assert!(shown(cx, "kit-popover-surface"), "the popover opened");
}

#[gpui::test]
fn a_click_on_an_edit_popover_button_opens_it(cx: &mut TestAppContext) {
    let cx = scene(900., 600., cx, |_, _| {
        at_place(
            None,
            Some(16.),
            40.,
            PopoverButton::new("lead-time", "Change")
                .content(|_, _| div().w(px(120.)).h(px(28.)))
                .confirm(OverlayAction::new("Apply", Emphasis::Primary))
                .into_any_element(),
        )
    });
    click_on(cx, "trigger");
    assert!(shown(cx, "kit-popover-surface"), "the edit opened");
}

#[gpui::test]
fn a_click_on_the_table_column_chooser_opens_its_menu(cx: &mut TestAppContext) {
    use crate::parts::{Column, Table};
    type Row = (u32, &'static str);
    let slot: Rc<std::cell::RefCell<Option<gpui::Entity<Table<Row>>>>> = Rc::default();
    let cx = scene(900., 600., cx, move |_, cx| {
        let table = slot
            .borrow_mut()
            .get_or_insert_with(|| {
                cx.new(|cx| {
                    Table::new(
                        "orders",
                        vec![
                            Column::text("number", "Number", |r: &Row| {
                                Some(r.0.to_string().into())
                            }),
                            Column::text("customer", "Customer", |r: &Row| Some(r.1.into())),
                        ],
                        vec![(1, "Ada"), (2, "Ivy")],
                        cx,
                    )
                })
            })
            .clone();
        div().size_full().p(px(16.)).child(table).into_any_element()
    });
    click_on(cx, "kit-table-columns");
    assert!(shown(cx, "kit-menu-surface"), "the column chooser opened");
}

#[gpui::test]
fn a_click_on_a_crumb_opens_its_switcher(cx: &mut TestAppContext) {
    use crate::parts::{Breadcrumb, Crumb, CrumbItem};
    let picked = Rc::new(std::cell::RefCell::new(None::<String>));
    let sink = picked.clone();
    let cx = scene(900., 600., cx, move |_, _| {
        let sink = sink.clone();
        div()
            .size_full()
            .flex()
            .items_start()
            .p(px(16.))
            .child(
                div().debug_selector(|| "crumb".into()).flex_none().child(
                    Breadcrumb::new(
                        "crumbs",
                        vec![Crumb::new("o-1042", "Order 1042").siblings(vec![
                            CrumbItem::new("o-1041", "Order 1041"),
                            CrumbItem::new("o-1043", "Order 1043"),
                        ])],
                    )
                    .on_select(move |_, id, _, _| *sink.borrow_mut() = Some(id.to_string())),
                ),
            )
            .into_any_element()
    });
    assert!(cx.update(|window, cx| window.focused(cx).is_none()));
    click_on(cx, "crumb");
    // gpui-component's select opens its list on the click and focuses it.
    assert!(
        cx.update(|window, cx| window.focused(cx).is_some()),
        "the click opened the switcher's list"
    );
    let _ = picked;
}
