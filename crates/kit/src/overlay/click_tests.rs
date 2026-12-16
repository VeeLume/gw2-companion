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
        crate::init(cx);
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
