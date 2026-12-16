//! Destructive actions, guarded the way the app declares per action: only the app
//! knows how much is lost.

use std::cell::Cell;
use std::rc::Rc;

use super::{Dialog, Emphasis, OverlayAction, Toast, ToastEnd};
use crate::gpui::{App, SharedString, Window};

/// How a destructive action is guarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// It happens at once, and a toast offers Undo: the thing is marked gone
    /// (`on_remove`), and only really removed (`on_commit`) when the toast ends without
    /// Undo; Undo brings it back (`on_restore`). For what is cheap to keep a moment.
    Undo,
    /// A dialog names exactly what goes and asks first; the action button is in the
    /// bad colour, the other keeps it. For what cannot wait for a toast to end
    /// (something sent elsewhere) or is too much to lose by a stray click.
    Confirm,
}

type Step = Rc<dyn Fn(&mut Window, &mut App)>;

/// One destructive action: its words, and the app's three steps.
///
/// ```ignore
/// Removal::new("Delete 3 orders", "3 orders deleted")
///     .consequence("Their price history goes with them.")
///     .keep("Keep them")
///     .on_remove(hide)        // marked gone: hidden from the list
///     .on_restore(show)       // Undo: back in the list
///     .on_commit(delete)      // really removed
///     .run(Guard::Undo, window, cx);
/// ```
#[derive(Clone)]
pub struct Removal {
    action: SharedString,
    done: SharedString,
    consequence: Option<SharedString>,
    keep: SharedString,
    undo: SharedString,
    remove: Option<Step>,
    restore: Option<Step>,
    commit: Option<Step>,
}

impl Removal {
    /// `action` is the verb and exactly what goes ("Delete 3 orders"): the dialog's
    /// title (with a question mark) and its button. `done` says it happened ("3 orders
    /// deleted"): the toast's line.
    pub fn new(action: impl Into<SharedString>, done: impl Into<SharedString>) -> Self {
        Self {
            action: action.into(),
            done: done.into(),
            consequence: None,
            keep: "Keep".into(),
            undo: "Undo".into(),
            remove: None,
            restore: None,
            commit: None,
        }
    }

    /// The dialog's body: what is lost with it.
    pub fn consequence(mut self, text: impl Into<SharedString>) -> Self {
        self.consequence = Some(text.into());
        self
    }

    /// The dialog's other button ("Keep them", "Keep the order"); "Keep" unless set.
    pub fn keep(mut self, label: impl Into<SharedString>) -> Self {
        self.keep = label.into();
        self
    }

    /// The toast's action; "Undo" unless set.
    pub fn undo_label(mut self, label: impl Into<SharedString>) -> Self {
        self.undo = label.into();
        self
    }

    /// Mark it gone (hide it); with [`Guard::Confirm`], right before `on_commit`.
    pub fn on_remove(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(f));
        self
    }

    /// Bring it back: the user chose Undo.
    pub fn on_restore(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.restore = Some(Rc::new(f));
        self
    }

    /// Remove it for good.
    pub fn on_commit(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.commit = Some(Rc::new(f));
        self
    }

    /// The dialog [`Guard::Confirm`] opens.
    pub fn dialog(&self) -> Dialog {
        let (remove, commit) = (self.remove.clone(), self.commit.clone());
        let mut dialog = Dialog::new(format!("{}?", self.action));
        if let Some(consequence) = &self.consequence {
            dialog = dialog.body(consequence.clone());
        }
        dialog
            .action(OverlayAction::new(self.keep.clone(), Emphasis::Secondary))
            .action(
                OverlayAction::new(self.action.clone(), Emphasis::Destructive).on_press(
                    move |window, cx| {
                        run(&remove, window, cx);
                        run(&commit, window, cx);
                    },
                ),
            )
    }

    /// The toast [`Guard::Undo`] shows; it does not remove anything itself.
    pub fn toast(&self) -> Toast {
        let restore = self.restore.clone();
        let commit = self.commit.clone();
        // Exactly one of restore and commit, once.
        let settled = Rc::new(Cell::new(false));
        let undo_settled = settled.clone();
        Toast::new(self.done.clone())
            .action(self.undo.clone(), move |window, cx| {
                if !undo_settled.replace(true) {
                    run(&restore, window, cx);
                }
            })
            .on_end(move |end, window, cx| {
                if end == ToastEnd::Closed && !settled.replace(true) {
                    run(&commit, window, cx);
                }
            })
    }

    /// Run the flow `guard` names, once the current update is over: a view may call it
    /// from its own listener, and its steps update that view.
    pub fn run(self, guard: Guard, window: &mut Window, cx: &mut App) {
        window.defer(cx, move |window, cx| match guard {
            Guard::Undo => {
                run(&self.remove, window, cx);
                self.toast().show(window, cx);
            }
            Guard::Confirm => self.dialog().open(window, cx),
        });
    }
}

fn run(step: &Option<Step>, window: &mut Window, cx: &mut App) {
    if let Some(step) = step {
        step(window, cx);
    }
}
