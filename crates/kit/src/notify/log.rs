//! The notification log: what happened, newest first, at most [`LOG_LIMIT`] entries.

use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};

use crate::Tone;
use crate::gpui::{App, SharedString, Window};
use crate::icons::Icon;

/// How many notifications the log keeps; the oldest goes when another comes.
pub const LOG_LIMIT: usize = 100;

/// How much a notification matters: its icon and colour, and whether its toast stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// Something the user may like to know: a price changed.
    Info,
    /// Work finished well and the result is worth keeping.
    Success,
    /// Something went wrong that the user may want to act on.
    Warning,
    /// Something failed.
    Error,
}

impl Level {
    /// Whether its toast stays until closed: warnings and errors, a problem to act on.
    /// Info and success toasts fade.
    pub fn is_sticky(self) -> bool {
        matches!(self, Level::Warning | Level::Error)
    }

    /// Its colour, as a tone: info, good, warn, bad.
    pub fn tone(self) -> Tone {
        match self {
            Level::Info => Tone::Info,
            Level::Success => Tone::Good,
            Level::Warning => Tone::Warn,
            Level::Error => Tone::Bad,
        }
    }

    /// Its icon, drawn filled in its tone's text colour.
    pub fn icon(self) -> Icon {
        match self {
            Level::Info => Icon::Info,
            Level::Success => Icon::Success,
            Level::Warning => Icon::Warning,
            Level::Error => Icon::Failed,
        }
    }
}

pub(crate) type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// A notification's action: a verb, and what it does.
#[derive(Clone)]
pub(crate) struct NotifyAction {
    pub(crate) label: SharedString,
    pub(crate) run: Run,
}

/// Something that happened which the user did not just do: an event ("Oak planks went
/// up 8 %") or the outcome of long work ("Sync failed"). Built with a level's
/// constructor and the builder methods, raised with [`super::notify`].
///
/// The result of what the user just did ("Saved", "Deleted" with Undo) is not a
/// notification: it is a feedback toast ([`crate::overlay::Toast`]), which never enters
/// the log.
#[derive(Clone)]
pub struct Notification {
    pub(crate) level: Level,
    pub(crate) title: SharedString,
    pub(crate) body: Option<SharedString>,
    pub(crate) action: Option<NotifyAction>,
    pub(crate) source: Option<SharedString>,
    pub(crate) quiet: bool,
    pub(crate) at: Option<DateTime<Utc>>,
}

impl fmt::Debug for Notification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notification")
            .field("level", &self.level)
            .field("title", &self.title)
            .field("body", &self.body)
            .field("action", &self.action.as_ref().map(|a| &a.label))
            .field("source", &self.source)
            .field("quiet", &self.quiet)
            .field("at", &self.at)
            .finish()
    }
}

impl Notification {
    /// A notification of `level`, titled with what happened, in sentence case.
    pub fn new(level: Level, title: impl Into<SharedString>) -> Self {
        Self {
            level,
            title: title.into(),
            body: None,
            action: None,
            source: None,
            quiet: false,
            at: None,
        }
    }

    pub fn info(title: impl Into<SharedString>) -> Self {
        Self::new(Level::Info, title)
    }

    pub fn success(title: impl Into<SharedString>) -> Self {
        Self::new(Level::Success, title)
    }

    pub fn warning(title: impl Into<SharedString>) -> Self {
        Self::new(Level::Warning, title)
    }

    pub fn error(title: impl Into<SharedString>) -> Self {
        Self::new(Level::Error, title)
    }

    /// A sentence under the title: what it means, or why.
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Its action, a verb ("Open supplier", "Try again"); running it closes the toast
    /// or the center it was chosen in. Navigate through the app's own router here.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(NotifyAction {
            label: label.into(),
            run: Rc::new(f),
        });
        self
    }

    /// What raised it, a short name shown as a tag ("Accounting").
    pub fn source(mut self, source: impl Into<SharedString>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// Log it without a toast: for a meaningful success of work the user could watch
    /// in the center anyway ("Stock count imported"), where a toast would be noise.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// When it happened, if not now: an event read from a server's own log.
    pub fn at(mut self, at: DateTime<Utc>) -> Self {
        self.at = Some(at);
        self
    }

    pub fn level(&self) -> Level {
        self.level
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// The sentence under the title.
    pub fn body_text(&self) -> Option<&SharedString> {
        self.body.as_ref()
    }

    /// What raised it.
    pub fn source_text(&self) -> Option<&SharedString> {
        self.source.as_ref()
    }

    /// Its action's label.
    pub fn action_label(&self) -> Option<&SharedString> {
        self.action.as_ref().map(|a| &a.label)
    }

    /// Run its action, as choosing it would (a native toast's click opens the window,
    /// then runs it); whether it had one.
    pub fn run_action(&self, window: &mut Window, cx: &mut App) -> bool {
        let run = self.action.as_ref().map(|a| a.run.clone());
        run.map(|run| run(window, cx)).is_some()
    }

    pub fn is_quiet(&self) -> bool {
        self.quiet
    }
}

/// A notification's place in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotificationId(pub(crate) u64);

/// A notification as the log keeps it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: NotificationId,
    /// When it happened.
    pub at: DateTime<Utc>,
    /// Whether the center has been open since it came.
    pub read: bool,
    pub notification: Notification,
}

/// The log itself, newest first.
#[derive(Default)]
pub(crate) struct Log {
    entries: VecDeque<Entry>,
    next: u64,
}

impl Log {
    /// Add `notification`, dated `now` unless it carries its time; the oldest entry
    /// goes past [`LOG_LIMIT`].
    pub fn push(&mut self, notification: Notification, now: DateTime<Utc>) -> Entry {
        let at = notification.at.unwrap_or(now);
        let entry = Entry {
            id: NotificationId(self.next),
            at,
            read: false,
            notification,
        };
        self.next += 1;
        let ix = self
            .entries
            .iter()
            .position(|e| e.at <= at)
            .unwrap_or(self.entries.len());
        self.entries.insert(ix, entry.clone());
        self.entries.truncate(LOG_LIMIT);
        entry
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| !e.read).count()
    }

    /// Mark every entry read; the ones that were not.
    pub fn mark_all_read(&mut self) -> Vec<NotificationId> {
        self.entries
            .iter_mut()
            .filter(|e| !e.read)
            .map(|e| {
                e.read = true;
                e.id
            })
            .collect()
    }

    pub fn mark_read(&mut self, id: NotificationId) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.read = true;
        }
    }

    /// Remove one entry; whether it was there.
    pub fn dismiss(&mut self, id: NotificationId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Entries (newest first) gathered by their calendar day in `zone`, newest day first.
pub(crate) fn by_day<'a, Tz: TimeZone>(
    entries: impl IntoIterator<Item = &'a Entry>,
    zone: &Tz,
) -> Vec<(NaiveDate, Vec<&'a Entry>)> {
    let mut days: Vec<(NaiveDate, Vec<&'a Entry>)> = Vec::new();
    for entry in entries {
        let day = entry.at.with_timezone(zone).date_naive();
        match days.iter_mut().find(|(d, _)| *d == day) {
            Some((_, list)) => list.push(entry),
            None => days.push((day, vec![entry])),
        }
    }
    days.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    days
}
