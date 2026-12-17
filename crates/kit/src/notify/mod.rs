//! Notifications: what the app did on its own, and what it is doing now.
//!
//! Two lists, one surface:
//!
//! - **Activities** ([`Activity`]): work running now. A guard: started when real work
//!   begins, given a stage, progress or a reason it waits, and ended when it drops.
//!   An activity may offer Cancel.
//! - **Notifications** ([`Notification`], raised with [`notify`]): a write-once log of
//!   events the user did not trigger and of how long work ended, newest first, at most
//!   [`LOG_LIMIT`]. Levels are info, success, warning and error.
//!
//! Every notification that is not [quiet](Notification::quiet) also shows a toast on
//! the kit's toast surface: warnings and errors stay until closed, info and success
//! fade. Closing a toast leaves the entry in the log.
//!
//! The [`Bell`] is the way in: in the title bar before the window controls
//! ([`crate::parts::TitleBar::bell`]), with the unread count (99+ past 99) and a busy
//! ring while any activity runs. It opens the center: "Now" (the activities) above
//! "Earlier" (the log, grouped by day once it spans days), unread rows marked with a dot, Clear
//! all. Opening it marks everything read.
//!
//! Feedback stays apart: the result of what the user just did ("Saved", "Deleted"
//! with Undo) is a [`crate::overlay::Toast`] only, never in the log (an Undo expires).
//!
//! The state is the session's, kept in a global: it survives the views being dropped
//! (an app that releases its window to the tray) and is gone at the next start.
//!
//! The shell's part: while no window is seen (closed to the tray, minimised),
//! [`on_unseen`] hands it each notification that would toast, to show natively, and
//! [`observe`] with [`running_summary`] keeps the tray's tooltip on what runs.
//!
//! ```ignore
//! let activity = Activity::start(cx, "Sync with the accounting system").cancellable();
//! cx.spawn(async move |cx| {
//!     activity.stage("Reading invoices");
//!     for (done, invoice) in invoices.iter().enumerate() {
//!         if activity.is_cancelled() {
//!             return; // Cancelled: no report.
//!         }
//!         activity.progress(done, invoices.len());
//!         if let Err(error) = send(invoice).await {
//!             cx.update(|cx| notify(Notification::error("Sync failed")
//!                 .body(error.to_string())
//!                 .action("Try again", |window, cx| sync(window, cx)), cx));
//!             return; // The activity ends here as it drops.
//!         }
//!     }
//!     cx.update(|cx| notify(Notification::success("Invoices synced").quiet(), cx));
//! })
//! .detach();
//! ```

mod activity;
mod center;
mod log;

#[cfg(test)]
mod tests;

pub use activity::{Activity, ActivityId, ActivityInfo, Cancel, Phase};
pub use center::Bell;
pub use log::{Entry, LOG_LIMIT, Level, Notification, NotificationId};

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;

use crate::gpui::{
    AnyWindowHandle, App, BorrowAppContext as _, Global, Subscription, Task, Window,
};
use crate::l10n::kt;

type Listener = Rc<dyn Fn(&Entry, &mut App)>;

/// The session's notifications and activities.
pub(crate) struct NotifyState {
    pub(crate) shared: Arc<activity::Shared>,
    log: log::Log,
    unseen: Rc<RefCell<Vec<(u64, Listener)>>>,
    next_listener: u64,
    /// The entries that were unread when the center opened: marked with a dot while it is
    /// open.
    fresh: HashSet<NotificationId>,
    /// Redraws the open center every second (elapsed times, ages).
    ticker: Option<Task<()>>,
}

impl Global for NotifyState {}

/// Install the state and the task that redraws when an activity changes. Run by
/// [`crate::init`].
pub fn init(cx: &mut App) {
    let shared = Arc::new(activity::Shared::default());
    cx.set_global(NotifyState {
        shared: shared.clone(),
        log: log::Log::default(),
        unseen: Rc::default(),
        next_listener: 0,
        fresh: HashSet::new(),
        ticker: None,
    });
    cx.spawn(async move |cx| {
        loop {
            shared.signal.changed().await;
            cx.update(changed);
        }
    })
    .detach();
}

/// Tell observers and redraw: the state changed.
fn changed(cx: &mut App) {
    cx.update_global::<NotifyState, _>(|_, _| {});
    cx.refresh_windows();
}

/// Raise a notification: log it and, unless it is quiet, show its toast in the active
/// window (or the first). While no window is seen, [`on_unseen`] listeners get it too.
pub fn notify(notification: Notification, cx: &mut App) -> NotificationId {
    let entry =
        cx.update_global::<NotifyState, _>(|state, _| state.log.push(notification, Utc::now()));
    cx.refresh_windows();
    if entry.notification.quiet {
        return entry.id;
    }
    if is_unseen(cx) {
        let listeners: Vec<Listener> = cx
            .global::<NotifyState>()
            .unseen
            .borrow()
            .iter()
            .map(|(_, f)| f.clone())
            .collect();
        for listener in listeners {
            listener(&entry, cx);
        }
    }
    let id = entry.id;
    // Deferred: a notification raised in a window's own update reaches that window
    // once the update is over.
    cx.defer(move |cx| {
        let target = cx.active_window().or_else(|| cx.windows().first().copied());
        if let Some(handle) = target {
            handle
                .update(cx, |_, window, cx| show_toast(&entry, window, cx))
                .ok();
        }
    });
    id
}

/// The toast of `entry`, on the kit's toast surface.
fn show_toast(entry: &Entry, window: &mut Window, cx: &mut App) {
    let n = &entry.notification;
    let palette = crate::tokens(cx).color;
    let mut toast = crate::overlay::Toast::new(n.title.clone()).detail(crate::overlay::Detail {
        icon: n.level.icon(),
        color: n.level.tone().text(&palette),
        body: n.body.clone(),
        sticky: n.level.is_sticky(),
        close: kt!(cx, "kit-notify-close").into(),
    });
    if let Some(action) = &n.action {
        let run = action.run.clone();
        let id = entry.id;
        toast = toast.action(action.label.clone(), move |window, cx| {
            mark_read(id, cx);
            run(window, cx);
        });
    }
    toast.show(window, cx);
}

/// Whether no window can be seen: none is open, or each is hidden or minimised.
pub fn is_unseen(cx: &mut App) -> bool {
    cx.windows().into_iter().all(|handle| !shown(handle, cx))
}

fn shown(handle: AnyWindowHandle, cx: &mut App) -> bool {
    // A window that cannot be reached is in its own update: it is drawing, so shown.
    match handle.update(cx, |_, window, _| crate::native::native_handle(window)) {
        Ok(Ok(hwnd)) => crate::native::is_shown(hwnd),
        _ => true,
    }
}

/// Call `f` with each notification that would toast while no window is seen
/// ([`is_unseen`]): the shell shows it as a native toast, whose click opens the window
/// and runs the action ([`Notification::run_action`]). Quiet notifications never come.
pub fn on_unseen(f: impl Fn(&Entry, &mut App) + 'static, cx: &mut App) -> Subscription {
    let state = cx.global_mut::<NotifyState>();
    let id = state.next_listener;
    state.next_listener += 1;
    state.unseen.borrow_mut().push((id, Rc::new(f)));
    let list = Rc::downgrade(&state.unseen);
    Subscription::new(move || {
        if let Some(list) = list.upgrade() {
            list.borrow_mut().retain(|(i, _)| *i != id);
        }
    })
}

/// Call `f` after every change: an activity started, moved or ended, a notification
/// came or went (the tray's tooltip follows [`running_summary`]).
pub fn observe(f: impl Fn(&mut App) + 'static, cx: &mut App) -> Subscription {
    cx.observe_global::<NotifyState>(f)
}

/// The log, newest first.
pub fn entries(cx: &App) -> Vec<Entry> {
    cx.global::<NotifyState>().log.entries().cloned().collect()
}

/// How many entries the center has not shown yet.
pub fn unread(cx: &App) -> usize {
    cx.global::<NotifyState>().log.unread()
}

/// The activities running now, oldest first.
pub fn activities(cx: &App) -> Vec<ActivityInfo> {
    cx.global::<NotifyState>().shared.snapshot()
}

/// Whether any activity runs.
pub fn busy(cx: &App) -> bool {
    !cx.global::<NotifyState>().shared.is_empty()
}

/// Cancel an activity that offers Cancel, as its button in the center does.
pub fn cancel(id: ActivityId, cx: &mut App) -> bool {
    cx.global::<NotifyState>().shared.cancel(id)
}

/// Remove one entry from the log.
pub fn dismiss(id: NotificationId, cx: &mut App) {
    cx.update_global::<NotifyState, _>(|state, _| {
        state.log.dismiss(id);
        state.fresh.remove(&id);
    });
    cx.refresh_windows();
}

/// Empty the log.
pub fn clear_all(cx: &mut App) {
    cx.update_global::<NotifyState, _>(|state, _| {
        state.log.clear();
        state.fresh.clear();
    });
    cx.refresh_windows();
}

/// Mark every entry read, as opening the center does.
pub fn mark_all_read(cx: &mut App) {
    cx.update_global::<NotifyState, _>(|state, _| {
        state.log.mark_all_read();
    });
    cx.refresh_windows();
}

fn mark_read(id: NotificationId, cx: &mut App) {
    cx.update_global::<NotifyState, _>(|state, _| state.log.mark_read(id));
    cx.refresh_windows();
}

/// What runs, in a sentence for the tray's tooltip: "Sync with the accounting system
/// is running", "Sync with the accounting system and 2 more are running". `None` when
/// nothing runs.
pub fn running_summary(cx: &App) -> Option<String> {
    let activities = activities(cx);
    let first = activities.first()?;
    let more = activities.len() - 1;
    Some(if more == 0 {
        kt!(cx, "kit-notify-running-one", title = first.title.clone())
    } else {
        kt!(
            cx,
            "kit-notify-running-more",
            title = first.title.clone(),
            count = more
        )
    })
}

/// The center opened: what was unread is marked while it stays open, and read now; a
/// ticker keeps its times current.
pub(crate) fn center_opened(window: &mut Window, cx: &mut App) {
    let ticker = window.spawn(cx, async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if cx.update(|window, _| window.refresh()).is_err() {
                break;
            }
        }
    });
    cx.update_global::<NotifyState, _>(|state, _| {
        state.fresh = state.log.mark_all_read().into_iter().collect();
        state.ticker = Some(ticker);
    });
    cx.refresh_windows();
}

/// The center closed.
pub(crate) fn center_closed(cx: &mut App) {
    cx.update_global::<NotifyState, _>(|state, _| {
        state.fresh.clear();
        state.ticker = None;
    });
}
