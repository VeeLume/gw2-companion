//! What stands in the place of data that is not there: a part's problem, a whole page
//! that failed, and the offline banner.

use std::rc::Rc;
use std::sync::Arc;

use super::Problem;
use super::words;
use crate::gpui::prelude::*;
use crate::gpui::{App, ClickEvent, ElementId, SharedString, Window, div, px};
use crate::icons::{Icon, IconSize};
use crate::l10n::Texts;
use crate::parts::{
    Button, ButtonVariant, Handler, PageWidth, TypeScale as _, icon, page_heading, page_of,
};
use crate::{space, tokens};

/// A part's problem in the place its data would be, a list row high: the Failed icon,
/// "Could not load, the server did not answer" and "Try again"; or for a missing
/// permission the instruction and "Open settings" (a key, not an error's colour).
#[derive(IntoElement)]
pub struct ProblemNote {
    id: ElementId,
    problem: Problem,
    on_retry: Option<Handler<ClickEvent>>,
    on_settings: Option<Handler<ClickEvent>>,
}

impl ProblemNote {
    pub fn new(id: impl Into<ElementId>, problem: Problem) -> Self {
        Self {
            id: id.into(),
            problem,
            on_retry: None,
            on_settings: None,
        }
    }

    /// "Try again": load the part again.
    pub fn on_retry(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    /// "Open settings", where a missing permission is given.
    pub fn on_settings(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_settings = Some(Rc::new(f));
        self
    }

    pub(crate) fn handlers(
        mut self,
        retry: Option<Handler<ClickEvent>>,
        settings: Option<Handler<ClickEvent>>,
    ) -> Self {
        self.on_retry = retry;
        self.on_settings = settings;
        self
    }
}

impl RenderOnce for ProblemNote {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let texts = Texts::of(cx);
        let permission = matches!(self.problem, Problem::Permission { .. });
        let (glyph, color) = if permission {
            (icon(Icon::Key), c.role.muted)
        } else {
            (icon(Icon::Failed).fill(), c.role.bad.text)
        };
        let action = if permission {
            self.on_settings.map(|f| (words::open_settings(texts), f))
        } else {
            self.on_retry.map(|f| (words::try_again(texts), f))
        };
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(space::S12)
            .w_full()
            .min_h(t.metrics.list_row)
            .px(space::S12)
            .py(space::S6)
            // In a list row's leading slot, so the sentence lines up with row titles.
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .child(glyph.size(IconSize::Text).color(color)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .type_body()
                    .child(words::failure_line(&self.problem, texts)),
            )
            .children(action.map(|(label, f)| {
                Button::new("action", label)
                    .variant(ButtonVariant::Outline)
                    .on_click(move |event, window, cx| f(event, window, cx))
            }))
    }
}

/// A page whose data failed as a whole. It keeps its title, which names the thing
/// (never "Could not load"); under it the cause in a sentence worded for the user,
/// "Try again", and the technical text folded under "Details". A missing permission
/// shows its instruction and "Open settings" instead.
#[derive(IntoElement)]
pub struct FailedPage {
    id: ElementId,
    title: SharedString,
    problem: Problem,
    on_retry: Option<Handler<ClickEvent>>,
    on_settings: Option<Handler<ClickEvent>>,
    details_open: bool,
}

impl FailedPage {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, problem: Problem) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            problem,
            on_retry: None,
            on_settings: None,
            details_open: false,
        }
    }

    pub fn on_retry(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    pub fn on_settings(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_settings = Some(Rc::new(f));
        self
    }

    /// Whether "Details" starts unfolded (closed by default; the user's toggle is kept
    /// while the page shows).
    pub fn details_open(mut self, open: bool) -> Self {
        self.details_open = open;
        self
    }
}

impl RenderOnce for FailedPage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let texts = Texts::of(cx);
        let permission = matches!(self.problem, Problem::Permission { .. });
        let details = match &self.problem {
            Problem::Failed { details, .. } => details.clone(),
            _ => None,
        };
        let initial = self.details_open;
        let open = window.use_keyed_state(
            ElementId::NamedChild(Arc::new(self.id.clone()), "details".into()),
            cx,
            move |_, _| initial,
        );
        let is_open = *open.read(cx);
        let (glyph, color) = if permission {
            (icon(Icon::Key), c.role.muted)
        } else {
            (icon(Icon::Failed).fill(), c.role.bad.text)
        };
        let action = if permission {
            self.on_settings.map(|f| (words::open_settings(texts), f))
        } else {
            self.on_retry.map(|f| (words::try_again(texts), f))
        };
        let toggle = details.is_some().then(|| {
            let open = open.clone();
            div()
                .id("details-toggle")
                .flex()
                .items_center()
                .gap(space::S4)
                .h(t.metrics.control)
                .px(space::S8)
                .rounded(t.radius_control)
                .type_label()
                .text_color(c.role.muted)
                .cursor_pointer()
                .tab_index(0)
                .hover(move |s| s.bg(c.role.hover))
                .focus_visible(move |s| s.border_1().border_color(c.role.focus))
                .role(crate::gpui::Role::Button)
                .aria_label(SharedString::from(words::details(texts)))
                .child(words::details(texts))
                .child(
                    icon(if is_open {
                        Icon::Collapse
                    } else {
                        Icon::Expand
                    })
                    .size(IconSize::Text),
                )
                .on_click(move |_, _, cx| {
                    open.update(cx, |open, cx| {
                        *open = !*open;
                        cx.notify();
                    });
                })
        });
        // A single small thing: centred.
        page_of(PageWidth::Centred, cx)
            .id(self.id)
            .child(page_heading(self.title))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(space::S8)
                    .child(
                        // Level with the sentence's first line.
                        div()
                            .flex()
                            .items_center()
                            .type_body()
                            .child("\u{200b}")
                            .child(glyph.size(IconSize::Text).color(color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_body()
                            .child(words::page_failure(&self.problem, texts)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S8)
                    .children(action.map(|(label, f)| {
                        Button::new("action", label)
                            .on_click(move |event, window, cx| f(event, window, cx))
                    }))
                    .children(toggle),
            )
            .when_some(details.filter(|_| is_open), |el, details| {
                el.child(
                    div()
                        .id("details")
                        .p(space::S12)
                        .rounded(t.radius_surface)
                        .bg(c.role.sunk)
                        .border_1()
                        .border_color(c.role.divider)
                        .type_caption()
                        .text_color(c.role.muted)
                        .child(details),
                )
            })
    }
}

/// The banner under the title bar while there is no connection: "You are offline.
/// Loaded data stays usable; changes wait until you are back." The data under it stays
/// as it was; each part that could not refresh says so in its own subline.
#[derive(IntoElement, Default)]
pub struct OfflineBanner {
    text: Option<SharedString>,
}

impl OfflineBanner {
    pub fn new() -> Self {
        Self::default()
    }

    /// The app's own words, where it says more (when changes are sent, say).
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }
}

impl RenderOnce for OfflineBanner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = tokens(cx).color;
        let text = self
            .text
            .unwrap_or_else(|| words::offline_banner(Texts::of(cx)).into());
        div()
            .id("offline-banner")
            .flex()
            .flex_none()
            .items_center()
            .gap(space::S8)
            .w_full()
            .px(space::S12)
            .py(space::S6)
            .bg(c.role.warn.tint)
            .border_b_1()
            .border_color(c.role.divider)
            .role(crate::gpui::Role::Status)
            .child(
                icon(Icon::Offline)
                    .size(IconSize::Text)
                    .color(c.role.warn.text),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .type_body()
                    .text_color(c.role.text)
                    .child(text),
            )
    }
}
