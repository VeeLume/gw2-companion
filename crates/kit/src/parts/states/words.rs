//! The kit's words for the states, by locale, and a list row's problem.

use chrono::{DateTime, Local, Utc};

use super::Problem;
use crate::format::{Format, Locale};
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ClickEvent, SharedString, div};
use crate::icons::{Icon, IconSize};
use crate::parts::{Button, ButtonVariant, Handler, icon};
use crate::{space, tokens};

pub(crate) fn try_again(locale: Locale) -> &'static str {
    locale.pick("Try again", "Erneut versuchen")
}

pub(crate) fn details(locale: Locale) -> &'static str {
    locale.pick("Details", "Details")
}

pub(crate) fn refreshing(locale: Locale) -> &'static str {
    locale.pick("Refreshing", "Wird aktualisiert")
}

pub(crate) fn open_settings(locale: Locale) -> &'static str {
    locale.pick("Open settings", "Einstellungen öffnen")
}

pub(crate) fn offline_banner(locale: Locale) -> &'static str {
    locale.pick(
        "You are offline. Loaded data stays usable; changes wait until you are back.",
        "Du bist offline. Geladene Daten bleiben nutzbar; Änderungen warten, bis du wieder \
         online bist.",
    )
}

fn offline_cause(locale: Locale) -> &'static str {
    locale.pick("you are offline", "du bist offline")
}

fn cause(problem: &Problem, locale: Locale) -> Option<SharedString> {
    match problem {
        Problem::Failed { cause, .. } => Some(cause.clone()),
        Problem::Offline => Some(offline_cause(locale).into()),
        Problem::Permission { .. } => None,
    }
}

/// A part's or a row's problem in place of its data: "Could not load, the server did
/// not answer", or the permission's instruction.
pub(crate) fn failure_line(problem: &Problem, locale: Locale) -> SharedString {
    match (problem, cause(problem, locale)) {
        (Problem::Permission { instruction }, _) => instruction.clone(),
        (_, cause) => {
            let lead = locale.pick("Could not load", "Nicht geladen");
            format!("{lead}, {}", cause.unwrap_or_default()).into()
        }
    }
}

/// A whole page's problem, as a sentence: "Could not load this page, the server did
/// not answer."
pub(crate) fn page_failure(problem: &Problem, locale: Locale) -> SharedString {
    match (problem, cause(problem, locale)) {
        (Problem::Permission { instruction }, _) => instruction.clone(),
        (_, cause) => {
            let lead = locale.pick(
                "Could not load this page",
                "Diese Seite wurde nicht geladen",
            );
            format!("{lead}, {}.", cause.unwrap_or_default()).into()
        }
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
    let lead = match problem {
        Problem::Offline => format.locale.pick("Offline, from", "Offline, Stand"),
        _ => format
            .locale
            .pick("Could not refresh, from", "Nicht aktualisiert, Stand"),
    };
    format!("{lead} {}", since(at, format)).into()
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
    let lead = format.locale.pick("from", "Stand");
    format!("{lead} {age}").into()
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
            let line = failure_line(&problem, format.locale);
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
                        Button::new("retry", try_again(format.locale))
                            .variant(ButtonVariant::Outline)
                            .on_click(move |event, window, cx| retry(event, window, cx)),
                    )
                })
                .into_any_element();
            (line, Some(trailing))
        }
    }
}
