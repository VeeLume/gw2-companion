use std::rc::Rc;

use super::{AnyIcon, Handler, TypeScale as _, bar, icon};
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, Div, SharedString, Window, div, px};
use crate::icons::{Icon, IconSize};
use crate::keyboard::{FocusRing as _, focus_visible, note_pointer, part_focus};
use crate::{space, tokens};

/// One settings category: adding a setting is one entry plus one small page.
#[derive(Clone, Debug)]
pub struct SettingsCategory {
    pub id: SharedString,
    pub label: SharedString,
    pub description: Option<SharedString>,
    pub icon: AnyIcon,
}

impl SettingsCategory {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: impl Into<AnyIcon>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            icon: icon.into(),
        }
    }
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// The category list of `Settings.Root` (320 px beside the page on desktop).
#[derive(IntoElement)]
pub struct SettingsList {
    title: SharedString,
    categories: Vec<SettingsCategory>,
    active: Option<SharedString>,
    on_select: Option<Handler<SharedString>>,
}

impl SettingsList {
    pub fn new(title: impl Into<SharedString>, categories: Vec<SettingsCategory>) -> Self {
        Self {
            title: title.into(),
            categories,
            active: None,
            on_select: None,
        }
    }
    pub fn active(mut self, id: impl Into<SharedString>) -> Self {
        self.active = Some(id.into());
        self
    }
    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for SettingsList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let mut rows = Vec::new();
        // A Tab stop each; Enter or Space opens it; keyboard focus shows the ring,
        // inside the row, which spans the list.
        for category in self.categories {
            let active = self.active.as_ref() == Some(&category.id);
            let id = category.id.clone();
            let on_select = self.on_select.clone();
            let element_id = SharedString::from(format!("settings-{}", category.id));
            let focus = part_focus(element_id.clone(), window, cx);
            let ring = focus_visible(&focus, window, cx);
            rows.push(
                div()
                    .id(element_id)
                    .relative()
                    .track_focus(&focus)
                    .tab_index(0)
                    .on_mouse_down(crate::gpui::MouseButton::Left, |_, window, cx| {
                        note_pointer(window, cx);
                    })
                    .focus_ring_inset(ring, px(0.), cx)
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .min_h(t.metrics.list_row)
                    .px(space::S12)
                    .py(space::S4)
                    .border_b_1()
                    .border_color(c.border)
                    .cursor_pointer()
                    .when(active, |el| el.bg(c.accent))
                    .when(!active, |el| el.hover(move |s| s.bg(c.accent)))
                    .when_some(on_select, move |el, f| {
                        el.on_click(move |_, window, cx| f(&id, window, cx))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(t.metrics.control)
                            .rounded(t.radius_control)
                            .bg(c.muted)
                            .child(
                                icon(category.icon)
                                    .size(IconSize::Control)
                                    .color(c.muted_foreground),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().type_label().child(category.label))
                            .children(category.description.map(|d| {
                                div()
                                    .truncate()
                                    .type_caption()
                                    .text_color(c.muted_foreground)
                                    .child(d)
                            })),
                    )
                    .child(
                        icon(Icon::Open)
                            .size(IconSize::Text)
                            .color(c.muted_foreground),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(c.background)
            .child(bar(cx).child(div().type_heading().child(self.title)))
            .child(
                div()
                    .id("settings-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
    }
}

/// `Settings.Page`: the detail header over a centred `max-w-2xl` column.
pub fn settings_page(
    title: impl Into<SharedString>,
    actions: Option<AnyElement>,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(super::detail_header(title, actions, cx))
        .child(
            div()
                .id("settings-page")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    div()
                        .w_full()
                        .max_w(px(672.))
                        .mx_auto()
                        .p(space::S24)
                        .flex()
                        .flex_col()
                        .gap(space::S12)
                        .child(content),
                ),
        )
}

/// `Settings.Section`: optional title and description, rule and rhythm around rows.
/// `first` drops the top rule, as `first:border-t-0` does.
pub fn settings_section(
    title: Option<SharedString>,
    description: Option<SharedString>,
    first: bool,
    cx: &App,
) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_col()
        .gap(space::S12)
        .pb(space::S24)
        .when(!first, |el| {
            el.border_t_1().border_color(c.border).pt(space::S24)
        })
        .children(title.map(|t| div().type_label().child(t)))
        .children(description.map(|d| div().type_caption().text_color(c.muted_foreground).child(d)))
}

/// `Settings.Row`: label and hint on the left, the control trailing; wraps the control
/// below the label when it does not fit beside it.
pub fn settings_row(
    label: impl Into<SharedString>,
    hint: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_wrap()
        .w_full()
        .items_center()
        .justify_between()
        .gap_x(space::S32)
        .gap_y(space::S8)
        .child(
            div()
                .flex_1()
                .min_w(px(192.))
                .child(div().type_label().child(label.into()))
                .children(
                    hint.map(|h| div().type_caption().text_color(c.muted_foreground).child(h)),
                ),
        )
        .child(div().flex().flex_none().items_center().child(control))
}
