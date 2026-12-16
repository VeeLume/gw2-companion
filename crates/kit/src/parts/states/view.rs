//! Drawing a part from its load state: [`LoadView`].

use std::rc::Rc;
use std::time::Duration;

use chrono::{DateTime, Utc};

use super::load::{LoadState, Problem, Shown};
use super::notes::ProblemNote;
use super::words;
use crate::format::Format;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ClickEvent, Div, ElementId, SharedString, Window, div};
use crate::icons::{Icon, IconSize};
use crate::parts::{
    Button, ButtonVariant, Handler, TypeScale as _, badge, icon, skeleton_rows, spinner,
};
use crate::{space, tokens};

/// A part drawn from its [`LoadState`]: its section header (with the refreshing
/// spinner, a failed refresh or the data's age beside it) over its data, its skeleton
/// or its problem, whichever the state and the clock say. From [`LoadState::view`].
///
/// ```ignore
/// self.orders
///     .view("orders")
///     .header("Orders", Some(count))
///     .stale_after(Duration::from_secs(3600))
///     .data(|orders| order_list(orders))
///     .skeleton(|| skeleton_list(3, true, false))
///     .on_retry(cx.listener(|this, _, _, cx| this.reload(cx)))
///     .render(cx)
/// ```
/// A part's normal form, built from its data.
type DataForm<'a, T> = Box<dyn FnOnce(&T) -> AnyElement + 'a>;
/// A part's skeleton form.
type SkeletonForm<'a> = Box<dyn FnOnce() -> AnyElement + 'a>;

#[must_use = "a load view draws nothing until rendered"]
pub struct LoadView<'a, T> {
    state: &'a LoadState<T>,
    id: ElementId,
    header: Option<(SharedString, Option<SharedString>)>,
    stale_after: Option<Duration>,
    data: Option<DataForm<'a, T>>,
    skeleton: Option<SkeletonForm<'a>>,
    on_retry: Option<Handler<ClickEvent>>,
    on_settings: Option<Handler<ClickEvent>>,
}

impl<T> LoadState<T> {
    /// Draw this part: see [`LoadView`].
    pub fn view(&self, id: impl Into<ElementId>) -> LoadView<'_, T> {
        LoadView {
            state: self,
            id: id.into(),
            header: None,
            stale_after: None,
            data: None,
            skeleton: None,
            on_retry: None,
            on_settings: None,
        }
    }
}

impl<'a, T> LoadView<'a, T> {
    /// The part's section header (as [`crate::parts::section_header`], a control high
    /// so what appears beside it never moves the data, and inset like a list row's text
    /// so it lines up with the rows under it).
    pub fn header(mut self, title: impl Into<SharedString>, count: Option<SharedString>) -> Self {
        self.header = Some((title.into(), count));
        self
    }

    /// Show the data's age beside the header ("from 2 hours ago") once it is older than
    /// `limit`; younger data says nothing.
    pub fn stale_after(mut self, limit: Duration) -> Self {
        self.stale_after = Some(limit);
        self
    }

    /// The part's normal form, from its data. Empty data is this form's to say
    /// ([`crate::parts::EmptyState`]).
    pub fn data<E: IntoElement>(mut self, f: impl FnOnce(&T) -> E + 'a) -> Self {
        self.data = Some(Box::new(move |data| f(data).into_any_element()));
        self
    }

    /// The part's skeleton form: the same layout with bars in its line boxes
    /// (`skeleton_list`, `ListRow::skeleton`, a loading `Table`). Rows of a table row's
    /// height if not given.
    pub fn skeleton<E: IntoElement>(mut self, f: impl FnOnce() -> E + 'a) -> Self {
        self.skeleton = Some(Box::new(move || f().into_any_element()));
        self
    }

    /// "Try again": load the part again.
    pub fn on_retry(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    /// "Open settings", for a missing permission.
    pub fn on_settings(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_settings = Some(Rc::new(f));
        self
    }

    pub fn render(self, cx: &App) -> AnyElement {
        let shown = self.state.shown(cx);
        let skeleton = self.skeleton;
        let skeleton = move || match skeleton {
            Some(f) => f(),
            None => skeleton_rows(3).into_any_element(),
        };
        let (status, content) = match shown {
            // The skeleton keeps its place unseen, so nothing moves when it shows.
            Shown::Nothing => (
                Status::None,
                div().invisible().child(skeleton()).into_any_element(),
            ),
            Shown::Skeleton => (Status::None, skeleton()),
            Shown::Failed(problem) => (
                Status::None,
                ProblemNote::new(self.id.clone(), problem.clone())
                    .handlers(self.on_retry.clone(), self.on_settings.clone())
                    .into_any_element(),
            ),
            Shown::Data {
                data,
                refreshing,
                refresh_failed,
            } => {
                let format = Format::of(cx);
                let status = match Status::of_data(refreshing, refresh_failed, cx) {
                    Status::None => {
                        let stale =
                            self.stale_after
                                .zip(self.state.as_of())
                                .filter(|(limit, at)| {
                                    (format.now() - *at).to_std().is_ok_and(|age| age > *limit)
                                });
                        match stale {
                            Some((_, at)) => Status::Age(words::freshness(at, format)),
                            None => Status::None,
                        }
                    }
                    status => status,
                };
                let content = match self.data {
                    Some(f) => f(data),
                    None => div().into_any_element(),
                };
                (status, content)
            }
        };
        let Some((title, count)) = self.header else {
            return content;
        };
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .child(header(title, count, status, self.on_retry, cx))
            .child(content)
            .into_any_element()
    }
}

/// What a header says beside the title about data on show: refreshing, a failed
/// refresh, or its age. [`LoadView`]'s header and a dashboard widget's say the same.
pub(crate) enum Status {
    None,
    Refreshing,
    RefreshFailed(SharedString),
    Age(SharedString),
}

impl Status {
    /// Refreshing, or the last refresh failed (and when the data is from); else none.
    pub(crate) fn of_data(
        refreshing: bool,
        refresh_failed: Option<(&Problem, DateTime<Utc>)>,
        cx: &App,
    ) -> Self {
        if refreshing {
            Status::Refreshing
        } else if let Some((problem, since)) = refresh_failed {
            Status::RefreshFailed(words::refresh_failure(problem, since, Format::of(cx)))
        } else {
            Status::None
        }
    }

    /// What follows the title: the spinner and "Refreshing"; the Failed icon, the
    /// sentence and "Try again" (with `retry`); the age. `None` for nothing.
    pub(crate) fn note(self, retry: Option<Handler<ClickEvent>>, cx: &App) -> Option<AnyElement> {
        let c = tokens(cx).color;
        let locale = crate::format::Locale::current(cx);
        let note = |text: SharedString| {
            div()
                .min_w_0()
                .truncate()
                .type_caption()
                .text_color(c.role.muted)
                .child(text)
        };
        match self {
            Status::None => None,
            Status::Refreshing => Some(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(space::S4)
                    .text_color(c.role.muted)
                    .child(spinner().size(IconSize::Text).color(c.role.muted))
                    .child(note(words::refreshing(locale).into()))
                    .into_any_element(),
            ),
            Status::Age(text) => Some(note(text).into_any_element()),
            Status::RefreshFailed(text) => Some(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(space::S8)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(space::S4)
                            .child(
                                icon(Icon::Failed)
                                    .fill()
                                    .size(IconSize::Text)
                                    .color(c.role.bad.text),
                            )
                            .child(note(text)),
                    )
                    .children(retry.map(|f| {
                        Button::new("retry", words::try_again(locale))
                            .variant(ButtonVariant::Ghost)
                            .on_click(move |event, window, cx| f(event, window, cx))
                    }))
                    .into_any_element(),
            ),
        }
    }
}

fn header(
    title: SharedString,
    count: Option<SharedString>,
    status: Status,
    retry: Option<Handler<ClickEvent>>,
    cx: &App,
) -> Div {
    let t = tokens(cx);
    div()
        .flex()
        .items_center()
        .gap(space::S8)
        .h(t.metrics.control)
        .px(space::S12)
        .child(div().type_label().child(title))
        .children(count.map(|count| badge(count, cx)))
        .children(status.note(retry, cx))
}
