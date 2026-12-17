//! The load-state model and its timing.

use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use crate::gpui::{App, Context, SharedString, Task};

/// How long a wait shows nothing: an answer within it never shows a skeleton.
pub const SKELETON_DELAY: Duration = Duration::from_millis(300);
/// How long a skeleton (or the refreshing spinner) stays once it shows, so it never
/// flashes.
pub const SKELETON_MIN: Duration = Duration::from_millis(400);

/// Why a part has no data to show, or could not renew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Loading failed. `cause` ends a sentence in the user's words, lower case and
    /// without a full stop ("the server did not answer"); `details` is the technical
    /// text, folded away under "Details" on a failed page.
    Failed {
        cause: SharedString,
        details: Option<SharedString>,
    },
    /// There is no connection.
    Offline,
    /// The data needs a permission the user has not given: an instruction, not an
    /// error ("Your key needs the inventories permission to show this").
    Permission { instruction: SharedString },
}

impl Problem {
    /// Loading failed because of `cause` ("the server did not answer").
    pub fn failed(cause: impl Into<SharedString>) -> Problem {
        Problem::Failed {
            cause: cause.into(),
            details: None,
        }
    }

    /// The technical text, for the "Details" of a failed page.
    pub fn details(self, text: impl Into<SharedString>) -> Problem {
        match self {
            Problem::Failed { cause, .. } => Problem::Failed {
                cause,
                details: Some(text.into()),
            },
            other => other,
        }
    }

    pub fn permission(instruction: impl Into<SharedString>) -> Problem {
        Problem::Permission {
            instruction: instruction.into(),
        }
    }

    /// From an error worded for the user: its message is the cause (a leading
    /// capital and a closing full stop dropped), and its chain of sources the details.
    pub fn from_error(error: &(dyn std::error::Error + 'static)) -> Problem {
        let message = error.to_string();
        let message = message.trim().trim_end_matches('.');
        let mut chars = message.chars();
        let cause = match (chars.next(), chars.next()) {
            // "The server" reads on as "the server"; "API key" keeps its capitals.
            (Some(first), Some(second)) if first.is_uppercase() && !second.is_uppercase() => first
                .to_lowercase()
                .chain(message.chars().skip(1))
                .collect(),
            _ => message.to_owned(),
        };
        let mut details = Vec::new();
        let mut source = error.source();
        while let Some(error) = source {
            details.push(error.to_string());
            source = error.source();
        }
        let problem = Problem::failed(cause);
        if details.is_empty() {
            problem
        } else {
            problem.details(details.join("\n"))
        }
    }
}

/// A part's data and where loading it stands. Empty data is `Ready` with nothing in
/// it: saying so is the view's (see [`EmptyState`](super::super::EmptyState)).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Load<T> {
    /// Loading, with nothing to show yet.
    #[default]
    Loading,
    Ready(T),
    /// Loading again; the data shown stays.
    Refreshing(T),
    /// Loading failed, with nothing to show.
    Failed(Problem),
    /// Loading again failed: the last data stays, from the time it was loaded.
    RefreshFailed(T, Problem, DateTime<Utc>),
}

impl<T> Load<T> {
    /// The data to show, if there is any.
    pub fn data(&self) -> Option<&T> {
        match self {
            Load::Ready(data) | Load::Refreshing(data) | Load::RefreshFailed(data, ..) => {
                Some(data)
            }
            Load::Loading | Load::Failed(_) => None,
        }
    }

    pub fn data_mut(&mut self) -> Option<&mut T> {
        match self {
            Load::Ready(data) | Load::Refreshing(data) | Load::RefreshFailed(data, ..) => {
                Some(data)
            }
            Load::Loading | Load::Failed(_) => None,
        }
    }

    /// What went wrong, if the last load did.
    pub fn problem(&self) -> Option<&Problem> {
        match self {
            Load::Failed(problem) | Load::RefreshFailed(_, problem, _) => Some(problem),
            _ => None,
        }
    }

    /// Whether a load is under way.
    pub fn is_waiting(&self) -> bool {
        matches!(self, Load::Loading | Load::Refreshing(_))
    }

    /// A load starts: `Loading` without data, `Refreshing` with it (the data stays).
    pub fn start(self) -> Load<T> {
        match self {
            Load::Loading | Load::Failed(_) => Load::Loading,
            Load::Ready(data) | Load::Refreshing(data) | Load::RefreshFailed(data, ..) => {
                Load::Refreshing(data)
            }
        }
    }

    /// A load ends. A failure keeps the data there was, noted as from `data_from`
    /// (or from when it was first kept, when the refresh failed before).
    pub fn finish(self, result: Result<T, Problem>, data_from: DateTime<Utc>) -> Load<T> {
        match (self, result) {
            (_, Ok(data)) => Load::Ready(data),
            (Load::Loading | Load::Failed(_), Err(problem)) => Load::Failed(problem),
            (Load::Ready(data) | Load::Refreshing(data), Err(problem)) => {
                Load::RefreshFailed(data, problem, data_from)
            }
            (Load::RefreshFailed(data, _, since), Err(problem)) => {
                Load::RefreshFailed(data, problem, since)
            }
        }
    }
}

/// Log a problem a view shows: a failure as a warning with its details, no connection
/// and a missing permission as information (they are the user's situation, not a
/// fault).
pub(crate) fn log_problem(view: &str, problem: &Problem) {
    // `app::views::Dashboard` reads as `Dashboard`; a generic view by its own name.
    let view = view.split('<').next().unwrap_or(view);
    let view = view.rsplit("::").next().unwrap_or(view);
    match problem {
        Problem::Failed { cause, details } => tracing::warn!(
            view,
            %cause,
            details = details.as_deref().unwrap_or(""),
            "a view shows a failure"
        ),
        Problem::Offline => tracing::info!(view, "a view shows no connection"),
        Problem::Permission { instruction } => {
            tracing::info!(view, %instruction, "a view asks for a permission")
        }
    }
}

/// One wait for data, timed so it never flashes: it shows from [`SKELETON_DELAY`]
/// after it started until it ended, and at least [`SKELETON_MIN`]; an answer before
/// the delay means it never shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wait {
    pub started: Instant,
    pub ended: Option<Instant>,
    /// A first load (a skeleton holds the place), not a refresh (a spinner beside the
    /// header).
    pub first: bool,
}

impl Wait {
    fn on(&self) -> Instant {
        self.started + SKELETON_DELAY
    }

    /// Whether the wait shows at `now`.
    pub fn shows(&self, now: Instant) -> bool {
        let on = self.on();
        match self.ended {
            Some(ended) if ended < on => false,
            Some(ended) => now >= on && now < ended.max(on + SKELETON_MIN),
            None => now >= on,
        }
    }

    /// The next instant after `now` at which [`Wait::shows`] changes.
    pub fn next_change(&self, now: Instant) -> Option<Instant> {
        let on = self.on();
        let at = match self.ended {
            None => on,
            Some(ended) if ended < on => return None,
            Some(ended) => ended.max(on + SKELETON_MIN),
        };
        (now < at).then_some(at)
    }
}

/// What a part shows at a moment, from its [`LoadState`].
#[derive(Debug, PartialEq)]
pub enum Shown<'a, T> {
    /// A load just started: nothing yet (the skeleton's place is kept, unseen).
    Nothing,
    /// The part's skeleton.
    Skeleton,
    /// The data, with what the header says about it.
    Data {
        data: &'a T,
        /// The refreshing spinner shows.
        refreshing: bool,
        /// The last refresh failed, and the data is from then.
        refresh_failed: Option<(&'a Problem, DateTime<Utc>)>,
    },
    /// No data, and why.
    Failed(&'a Problem),
}

/// The load state a view keeps for one part of its data: its [`Load`], when the data
/// is from, and the timing of the current wait. Call [`LoadState::start`] when asking
/// for the data and [`LoadState::finish`] with the answer; both re-render the view when
/// what it shows changes (300 ms in, 400 ms after the skeleton showed), with GPUI
/// timers, so the test executor's clock drives them in tests.
///
/// ```ignore
/// fn reload(&mut self, cx: &mut Context<Self>) {
///     self.orders.start(cx);
///     let answer = self.backend.orders();
///     cx.spawn(async move |this, cx| {
///         let result = answer.await.map_err(|e| Problem::from_error(&e));
///         this.update(cx, |this, cx| this.orders.finish(result, cx)).ok();
///     })
///     .detach();
/// }
/// ```
pub struct LoadState<T> {
    load: Load<T>,
    as_of: Option<DateTime<Utc>>,
    wait: Option<Wait>,
    timer: Option<Task<()>>,
}

impl<T> Default for LoadState<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> LoadState<T> {
    /// Loading, untimed: it shows the skeleton until [`LoadState::start`] times it.
    pub fn new() -> Self {
        Self {
            load: Load::Loading,
            as_of: None,
            wait: None,
            timer: None,
        }
    }

    /// Data already at hand (from a cache, or a sample), from `as_of`.
    pub fn ready(data: T, as_of: DateTime<Utc>) -> Self {
        Self::from_load(Load::Ready(data), Some(as_of))
    }

    /// A [`Load`] as it is, untimed: for data at hand and for galleries.
    pub fn from_load(load: Load<T>, as_of: Option<DateTime<Utc>>) -> Self {
        Self {
            load,
            as_of,
            wait: None,
            timer: None,
        }
    }

    pub fn load(&self) -> &Load<T> {
        &self.load
    }

    pub fn data(&self) -> Option<&T> {
        self.load.data()
    }

    /// The data, to change in place (an edit the view made).
    pub fn data_mut(&mut self) -> Option<&mut T> {
        self.load.data_mut()
    }

    /// When the data shown was loaded.
    pub fn as_of(&self) -> Option<DateTime<Utc>> {
        self.as_of
    }

    /// Set when the data is from, where it carries its own time.
    pub fn set_as_of(&mut self, at: DateTime<Utc>) {
        self.as_of = Some(at);
    }

    /// The view asks for the data. A wait that shows goes on showing (no flash);
    /// otherwise a new one starts, showing nothing for [`SKELETON_DELAY`].
    pub fn start<V: 'static>(&mut self, cx: &mut Context<'_, V>) {
        let now = cx.background_executor().now();
        self.load = std::mem::take(&mut self.load).start();
        let first = matches!(self.load, Load::Loading);
        self.wait = Some(match self.wait {
            Some(wait) if wait.shows(now) => Wait {
                ended: None,
                first,
                ..wait
            },
            _ => Wait {
                started: now,
                ended: None,
                first,
            },
        });
        self.schedule(now, cx);
        cx.notify();
    }

    /// The answer came. Data is from now; a failure keeps the data there was. A
    /// failure is logged, named by the view, so what a user saw is in the log too.
    pub fn finish<V: 'static>(&mut self, result: Result<T, Problem>, cx: &mut Context<'_, V>) {
        if let Err(problem) = &result {
            log_problem(std::any::type_name::<V>(), problem);
        }
        let now = cx.background_executor().now();
        let wall = chrono::Utc::now();
        let data_from = self.as_of.unwrap_or(wall);
        if result.is_ok() {
            self.as_of = Some(wall);
        }
        self.load = std::mem::take(&mut self.load).finish(result, data_from);
        if let Some(wait) = &mut self.wait {
            wait.ended.get_or_insert(now);
        }
        self.schedule(now, cx);
        cx.notify();
    }

    /// Re-render the view when what it shows next changes.
    fn schedule<V: 'static>(&mut self, now: Instant, cx: &mut Context<'_, V>) {
        let next = self.wait.and_then(|wait| wait.next_change(now));
        self.timer = next.map(|at| {
            let delay = at - now;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
        });
    }

    /// What the part shows now, by the executor's clock.
    pub fn shown(&self, cx: &App) -> Shown<'_, T> {
        self.shown_at(cx.background_executor().now())
    }

    /// What the part shows at `now`.
    pub fn shown_at(&self, now: Instant) -> Shown<'_, T> {
        let waiting = self.wait.is_some_and(|wait| wait.shows(now));
        let first = self.wait.is_some_and(|wait| wait.first);
        if waiting && first {
            // Held until the skeleton has shown long enough, whatever the answer.
            return Shown::Skeleton;
        }
        match &self.load {
            Load::Loading if self.wait.is_some() => Shown::Nothing,
            Load::Loading => Shown::Skeleton,
            Load::Failed(problem) => Shown::Failed(problem),
            Load::Ready(data) | Load::Refreshing(data) => Shown::Data {
                data,
                refreshing: waiting,
                refresh_failed: None,
            },
            Load::RefreshFailed(data, problem, since) => Shown::Data {
                data,
                refreshing: waiting,
                // The spinner first, until it has shown long enough.
                refresh_failed: (!waiting).then_some((problem, *since)),
            },
        }
    }
}
