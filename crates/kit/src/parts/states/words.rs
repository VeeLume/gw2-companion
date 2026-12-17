//! The kit's words for the states, by locale, and a list row's problem.

use chrono::{DateTime, Local, Utc};

use super::Problem;
use crate::format::Format;
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ClickEvent, SharedString, div};
use crate::icons::{Icon, IconSize};
use crate::l10n::{Texts, kt};
use crate::parts::{Button, ButtonVariant, Handler, icon};
use crate::{space, tokens};

pub(crate) fn try_again(t: Texts) -> String {
    kt!(t, "kit-state-try-again")
}

pub(crate) fn details(t: Texts) -> String {
    kt!(t, "kit-state-details")
}

pub(crate) fn refreshing(t: Texts) -> String {
    kt!(t, "kit-state-refreshing")
}

pub(crate) fn open_settings(t: Texts) -> String {
    kt!(t, "kit-state-open-settings")
}

pub(crate) fn offline_banner(t: Texts) -> String {
    kt!(t, "kit-state-offline-banner")
}

fn cause(problem: &Problem, t: Texts) -> Option<SharedString> {
    match problem {
        Problem::Failed { cause, .. } => Some(cause.clone()),
        Problem::Offline => Some(kt!(t, "kit-state-offline-cause").into()),
        Problem::Permission { .. } => None,
    }
}

/// A part's or a row's problem in place of its data: "Could not load, the server did
/// not answer", or the permission's instruction.
pub(crate) fn failure_line(problem: &Problem, t: Texts) -> SharedString {
    match (problem, cause(problem, t)) {
        (Problem::Permission { instruction }, _) => instruction.clone(),
        (_, cause) => kt!(t, "kit-state-failed", cause = cause.unwrap_or_default()).into(),
    }
}

/// A whole page's problem, as a sentence: "Could not load this page, the server did
/// not answer."
pub(crate) fn page_failure(problem: &Problem, t: Texts) -> SharedString {
    match (problem, cause(problem, t)) {
        (Problem::Permission { instruction }, _) => instruction.clone(),
        (_, cause) => kt!(
            t,
            "kit-state-page-failed",
            cause = cause.unwrap_or_default()
        )
        .into(),
    }
}

/// When kept data is from: its time today, else its date.
fn since(at: DateTime<Utc>, format: Format) -> String {
    let local = at.with_timezone(&Local);
    let today = format.now().with_timezone(&Local).date_naive();
    if local.date_naive() == today {
        format.time(&local).text
    } else {
        format.date(&local).text
    }
}

/// A failed refresh: "Could not refresh, from 14:20", or "Offline, from 14:20".
pub(crate) fn refresh_failure(
    problem: &Problem,
    at: DateTime<Utc>,
    format: Format,
) -> SharedString {
    let since = since(at, format);
    match problem {
        Problem::Offline => kt!(format, "kit-state-offline-since", since = since),
        _ => kt!(format, "kit-state-refresh-failed-since", since = since),
    }
    .into()
}

/// The data's age: "from 2 hours ago", "from yesterday" / "Stand vor 2 Stunden".
pub(crate) fn freshness(at: DateTime<Utc>, format: Format) -> SharedString {
    let age = format.age(&at.with_timezone(&Local)).text.text;
    let mut chars = age.chars();
    // "Yesterday" goes on lower case after "from"; a date keeps its own spelling.
    let age: String = match chars.next() {
        Some(first) if first.is_alphabetic() => first.to_lowercase().chain(chars).collect(),
        _ => age,
    };
    kt!(format, "kit-state-from", age = age).into()
}

/// What went wrong with one row of a list, for [`crate::parts::ListRow`].
pub(crate) enum RowProblem {
    /// The row's own load failed; the handler tries again.
    Failed(Problem, Option<Handler<ClickEvent>>),
    /// Its refresh failed; the value stays, from then.
    RefreshFailed(Problem, DateTime<Utc>),
}

/// A row's problem as its subline, and what takes the value's place (the Failed icon
/// and "Try again"), if anything.
pub(crate) fn row_problem(problem: RowProblem, cx: &App) -> (SharedString, Option<AnyElement>) {
    let format = Format::of(cx);
    match problem {
        RowProblem::RefreshFailed(problem, at) => (refresh_failure(&problem, at, format), None),
        RowProblem::Failed(problem, retry) => {
            let line = failure_line(&problem, Texts::of(cx));
            if matches!(problem, Problem::Permission { .. }) {
                return (line, None);
            }
            let bad = tokens(cx).color.role.bad.text;
            let trailing = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(space::S8)
                .child(icon(Icon::Failed).fill().size(IconSize::Text).color(bad))
                .when_some(retry, |el, retry| {
                    el.child(
                        // Inside the row's own id, so "retry" is unique to it.
                        Button::new("retry", try_again(Texts::of(cx)))
                            .variant(ButtonVariant::Outline)
                            .on_click(move |event, window, cx| retry(event, window, cx)),
                    )
                })
                .into_any_element();
            (line, Some(trailing))
        }
    }
}
