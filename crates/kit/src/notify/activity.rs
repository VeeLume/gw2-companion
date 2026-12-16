//! Activities: work running now, the mutable sibling of the log.
//!
//! The registry lives behind a mutex shared with every [`Activity`] guard, so a guard
//! can move to a background thread and end there when it drops. Each change raises a
//! [`Signal`]; a task on the main thread (started by [`super::init`]) wakes on it and
//! redraws the windows.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use crate::gpui::{App, SharedString};

/// An activity's place in the registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActivityId(pub(crate) u64);

/// Where an activity is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Working: at a stage ("Reading invoices"), with progress where the total is known.
    Running {
        stage: Option<SharedString>,
        /// Done and total, for a bar; `None` draws the spinner alone.
        progress: Option<(usize, usize)>,
    },
    /// Blocked on something outside the app ("Waiting for the server"), not on progress.
    Waiting { reason: SharedString },
}

/// An activity as the center shows it.
#[derive(Clone, Debug)]
pub struct ActivityInfo {
    pub id: ActivityId,
    pub title: SharedString,
    pub source: Option<SharedString>,
    pub phase: Phase,
    /// When it started: running activities show the time since.
    pub started: Instant,
    /// Whether it offers Cancel.
    pub cancellable: bool,
    /// Whether the user cancelled it (it shows as cancelling until its guard drops).
    pub cancelled: bool,
}

impl ActivityInfo {
    /// How long it has run.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

/// Whether an activity was cancelled: a handle to pass to the code doing the work.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    fn set(&self) {
        self.0.store(true, Ordering::Release);
    }
}

struct Record {
    info: ActivityInfo,
    cancel: Cancel,
}

#[derive(Default)]
struct Registry {
    items: Vec<Record>,
    next: u64,
}

/// The registry and the signal that wakes the main thread when it changes.
#[derive(Default)]
pub(crate) struct Shared {
    registry: Mutex<Registry>,
    pub(crate) signal: Signal,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Registry> {
        // A producer that panicked mid-change leaves the registry usable.
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The activities, oldest first.
    pub(crate) fn snapshot(&self) -> Vec<ActivityInfo> {
        self.lock()
            .items
            .iter()
            .map(|r| ActivityInfo {
                cancelled: r.cancel.is_cancelled(),
                ..r.info.clone()
            })
            .collect()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lock().items.is_empty()
    }

    fn update(&self, id: ActivityId, f: impl FnOnce(&mut ActivityInfo)) {
        {
            let mut registry = self.lock();
            let Some(record) = registry.items.iter_mut().find(|r| r.info.id == id) else {
                return;
            };
            f(&mut record.info);
        }
        self.signal.raise();
    }

    /// Cancel `id` if it offers Cancel; whether it did.
    pub(crate) fn cancel(&self, id: ActivityId) -> bool {
        let cancelled = {
            let registry = self.lock();
            registry
                .items
                .iter()
                .find(|r| r.info.id == id && r.info.cancellable)
                .map(|r| r.cancel.set())
                .is_some()
        };
        if cancelled {
            self.signal.raise();
        }
        cancelled
    }
}

/// Work running now, shown in the center's "Now" and as the bell's busy ring. A guard:
/// the activity ends when it drops, so an early return, a `?` or a panic cannot leave it
/// running.
///
/// The registry knows running and waiting only. How the work ended is told by a
/// notification ([`super::notify`]): a failure as a warning or an error (they toast and
/// stay), a meaningful success as a quiet one (logged, no toast), a routine success not
/// at all. A cancelled activity reports nothing.
///
/// Start one only once real work begins (a request is on its way, a file is being
/// read), so nothing flickers in and out for work that finishes at once.
///
/// It is `Send`: move it into the task doing the work, wherever that runs.
pub struct Activity {
    id: ActivityId,
    shared: Arc<Shared>,
}

impl Activity {
    /// Start an activity titled with the work, in sentence case ("Sync with the
    /// accounting system"). Needs [`crate::init`].
    pub fn start(cx: &App, title: impl Into<SharedString>) -> Activity {
        let shared = cx.global::<super::NotifyState>().shared.clone();
        let id = {
            let mut registry = shared.lock();
            let id = ActivityId(registry.next);
            registry.next += 1;
            registry.items.push(Record {
                info: ActivityInfo {
                    id,
                    title: title.into(),
                    source: None,
                    phase: Phase::Running {
                        stage: None,
                        progress: None,
                    },
                    started: Instant::now(),
                    cancellable: false,
                    cancelled: false,
                },
                cancel: Cancel::default(),
            });
            id
        };
        shared.signal.raise();
        Activity { id, shared }
    }

    /// What runs it, a short name shown as a tag ("Accounting").
    pub fn source(self, source: impl Into<SharedString>) -> Self {
        let source = source.into();
        self.shared.update(self.id, |a| a.source = Some(source));
        self
    }

    /// Offer Cancel in the center. The work checks [`Self::is_cancelled`] (or a
    /// [`Self::cancel_handle`]) between steps and, when cancelled, stops without
    /// reporting a failure.
    pub fn cancellable(self) -> Self {
        self.shared.update(self.id, |a| a.cancellable = true);
        self
    }

    pub fn id(&self) -> ActivityId {
        self.id
    }

    /// Move to a stage ("Reading invoices"); the progress of the stage before goes.
    pub fn stage(&self, stage: impl Into<SharedString>) {
        let stage = stage.into();
        self.shared.update(self.id, |a| {
            a.phase = Phase::Running {
                stage: Some(stage),
                progress: None,
            }
        });
    }

    /// How far it is, where the total is known: a bar under the stage. Running again
    /// if it was waiting.
    pub fn progress(&self, done: usize, total: usize) {
        self.shared.update(self.id, |a| {
            let stage = match &a.phase {
                Phase::Running { stage, .. } => stage.clone(),
                Phase::Waiting { .. } => None,
            };
            a.phase = Phase::Running {
                stage,
                progress: Some((done.min(total), total)),
            };
        });
    }

    /// Blocked on something outside the app ("Waiting for the accounting system to
    /// answer"); [`Self::stage`] or [`Self::progress`] runs it again.
    pub fn wait(&self, reason: impl Into<SharedString>) {
        let reason = reason.into();
        self.shared
            .update(self.id, |a| a.phase = Phase::Waiting { reason });
    }

    /// Whether the user cancelled it.
    pub fn is_cancelled(&self) -> bool {
        self.cancel_handle().is_cancelled()
    }

    /// Whether it was cancelled, for code deeper down.
    pub fn cancel_handle(&self) -> Cancel {
        self.shared
            .lock()
            .items
            .iter()
            .find(|r| r.info.id == self.id)
            .map(|r| r.cancel.clone())
            .unwrap_or_default()
    }
}

impl Drop for Activity {
    fn drop(&mut self) {
        self.shared.lock().items.retain(|r| r.info.id != self.id);
        self.shared.signal.raise();
    }
}

impl std::fmt::Debug for Activity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Activity").field("id", &self.id).finish()
    }
}

/// A change flag a task on the main thread can await, raised from any thread.
#[derive(Default)]
pub(crate) struct Signal(Mutex<SignalState>);

#[derive(Default)]
struct SignalState {
    raised: bool,
    waker: Option<Waker>,
}

impl Signal {
    pub(crate) fn raise(&self) {
        let waker = {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.raised = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Resolves once the signal has been raised since it last resolved.
    pub(crate) fn changed(&self) -> impl Future<Output = ()> + '_ {
        std::future::poll_fn(move |cx| {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if std::mem::take(&mut state.raised) {
                Poll::Ready(())
            } else {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }
}
