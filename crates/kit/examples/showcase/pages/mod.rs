//! The pages, one file each, and what they share: the load state, fetching through
//! the backend, the interim list row, failures, and the development placeholders that
//! mark where a part still being built goes.

pub mod customers;
pub mod materials;
pub mod orders;
pub mod overview;
pub mod settings;
pub mod suppliers;

use std::future::Future;

use veelume_kit::format::{self, Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, AsyncApp, Context, Div, Hsla, SharedString, Stateful, Task, WeakEntity,
    Window, div,
};
use veelume_kit::parts::{Button, ButtonVariant, Icon, IconSize, TypeScale as _, card, icon};
use veelume_kit::{space, tokens};

use crate::backend::{self, BackendError};
use crate::model::{CURRENCY, Cents};

/// What a page knows about data it asked for.
#[derive(Clone, Debug, Default)]
pub enum Load<T> {
    #[default]
    Loading,
    Failed(BackendError),
    Ready(T),
}

impl<T> Load<T> {
    /// Before asking again: shown data stays until the answer replaces it.
    pub fn reload(&mut self) {
        if !matches!(self, Load::Ready(_)) {
            *self = Load::Loading;
        }
    }

    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }
}

impl<T> From<backend::Result<T>> for Load<T> {
    fn from(result: backend::Result<T>) -> Self {
        match result {
            Ok(value) => Load::Ready(value),
            Err(error) => Load::Failed(error),
        }
    }
}

/// Run a backend request for the view and hand its answer to `apply`, through the
/// view's weak handle (a view closed meanwhile is skipped). Keep the task to cancel
/// the request when a newer one replaces it; detach it otherwise.
pub fn fetch<V: 'static, T: 'static>(
    cx: &mut Context<'_, V>,
    request: impl Future<Output = backend::Result<T>> + 'static,
    apply: impl FnOnce(&mut V, backend::Result<T>, &mut Context<'_, V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
        let result = request.await;
        this.update(cx, |view, cx| {
            apply(view, result, cx);
            cx.notify();
        })
        .ok();
    })
}

/// A failed request: what went wrong, said for the user, and a retry where retrying
/// can help.
///
/// Interim: the states part (error, offline and permission states) replaces this.
pub fn failure(
    id: impl Into<SharedString>,
    error: &BackendError,
    retry: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let r = tokens(cx).color.role;
    let (glyph, color) = match error {
        BackendError::Offline => (Icon::Offline, r.muted),
        BackendError::Denied(_) => (Icon::Key, r.warn.text),
        _ => (Icon::Failed, r.bad.text),
    };
    let id: SharedString = id.into();
    card(cx)
        .flex()
        .items_center()
        .gap(space::S12)
        .child(icon(glyph).size(IconSize::Control).fill().color(color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_body()
                .text_color(r.text)
                .child(error.to_string()),
        )
        .children(error.can_retry().then(|| {
            Button::new(SharedString::from(format!("{id}-retry")), "Try again")
                .icon(icon(Icon::Refresh))
                .variant(ButtonVariant::Outline)
                .on_click(move |_, window, cx| retry(window, cx))
        }))
        .into_any_element()
}

/// One row of an interim list: title over a caption, a value at the end, clickable.
///
/// Interim: the data ladder's list and table parts replace these rows.
pub fn list_row(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    caption: Option<SharedString>,
    value: Option<Formatted>,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let t = tokens(cx);
    let r = t.color.role;
    let id: SharedString = id.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::S12)
        .min_h(t.metrics.list_row)
        .px(space::S12)
        .py(space::S4)
        .border_b_1()
        .border_color(r.divider)
        .cursor_pointer()
        .when(selected, |el| el.bg(r.accent_tint))
        .when(!selected, |el| el.hover(move |s| s.bg(r.hover)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().type_label().child(title.into()))
                .children(
                    caption.map(|c| div().truncate().type_caption().text_color(r.muted).child(c)),
                ),
        )
        .children(value.map(|v| {
            div()
                .flex_none()
                .type_figure()
                .text_color(tone(v.tone, cx))
                .child(v.text)
        }))
}

/// The colour of formatted text by its tone.
pub fn tone(tone: format::Tone, cx: &App) -> Hsla {
    let r = tokens(cx).color.role;
    match tone {
        format::Tone::Normal => r.text,
        format::Tone::Muted => r.muted,
        format::Tone::Good => r.good.text,
        format::Tone::Bad => r.bad.text,
    }
}

/// Money in the workshop's currency.
pub fn money(f: &Format, cents: Cents) -> Formatted {
    f.money(cents, &CURRENCY)
}

/// A date in the user's time zone.
pub fn local(at: &chrono::DateTime<chrono::Utc>) -> chrono::DateTime<chrono::Local> {
    at.with_timezone(&chrono::Local)
}

/// Development only: where a part being built elsewhere goes, and which part. Absent
/// from release builds (the kit's `placeholder` does not exist there), so a release
/// build shows nothing in its place.
#[cfg(debug_assertions)]
pub fn pending(what: &'static str, cx: &App) -> Option<Div> {
    Some(veelume_kit::parts::placeholder(what, cx))
}

#[cfg(not(debug_assertions))]
pub fn pending(_what: &'static str, _cx: &App) -> Option<Div> {
    None
}
