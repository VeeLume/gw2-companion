//! The pages, one file each, and what they share: loading a part's data into its
//! [`LoadState`] through the backend, a backend error as the kit's [`Problem`], and the
//! search scopes of the lists.

pub mod customers;
pub mod materials;
pub mod new_order;
pub mod orders;
pub mod overview;
pub mod settings;
pub mod suppliers;

use std::future::Future;

use veelume_kit::format::{Format, Formatted};
use veelume_kit::gpui::{App, AsyncApp, ClickEvent, Context, Task, WeakEntity, Window};
use veelume_kit::l10n::Texts;
use veelume_kit::parts::{LoadState, Problem, SaveError};

use crate::app::navigate;
use crate::backend::{self, BackendError};
use crate::model::{CURRENCY, Cents};
use crate::route::{Route, SettingsPage};

/// A backend error as the states part says it: offline, a missing permission (an
/// instruction, with Open settings), or a failure with its cause.
pub fn problem(error: &BackendError, t: Texts) -> Problem {
    match error {
        BackendError::Offline => Problem::Offline,
        BackendError::Denied(area) => {
            Problem::permission(tr!(t, "problem-denied", area = area.id()))
        }
        BackendError::Unavailable(area) => {
            Problem::failed(tr!(t, "problem-unavailable", area = area.id()))
        }
        other => Problem::failed(other.message(t)),
    }
}

/// A backend refusal as a form shows it: at the field it names, or in the bar.
pub fn save_error(error: BackendError, t: Texts) -> SaveError {
    match error {
        BackendError::Refused { field, reason } => {
            let reason = reason.text(t);
            SaveError::new(tr!(t, "not-saved", reason = reason.as_str())).field(field, reason)
        }
        other => SaveError::new(tr!(t, "not-saved", reason = other.message(t))),
    }
}

/// An order's name: "Order 1042". Numbers are never grouped.
pub fn order_name(number: crate::model::OrderNumber, t: Texts) -> String {
    tr!(t, "order-name", number = number.to_string())
}

/// `n` things in `t`'s words, with "No …" for none: 3 orders / 3 Aufträge.
pub fn count_of(f: &Format, n: usize, one: String, many: String) -> Formatted {
    f.plural(n, &one, &many)
}

/// Ask for a part's data: its load state starts (the skeleton or the refreshing
/// spinner, timed by the kit), and the answer finishes it, then `then` runs. Keep the
/// task to cancel the request when a newer one replaces it.
pub fn load<V: 'static, T: 'static>(
    view: &mut V,
    part: fn(&mut V) -> &mut LoadState<T>,
    request: impl Future<Output = backend::Result<T>> + 'static,
    then: impl FnOnce(&mut V, &mut Context<'_, V>) + 'static,
    cx: &mut Context<'_, V>,
) -> Task<()> {
    part(view).start(cx);
    cx.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
        let result = request.await;
        this.update(cx, |view, cx| {
            let result = result.map_err(|e| problem(&e, Texts::of(cx)));
            part(view).finish(result, cx);
            then(view, cx);
            cx.notify();
        })
        .ok();
    })
}

/// "Open settings", where a missing permission is given: the Simulate page in a debug
/// build (where Workbench's permissions are switched), else the workshop profile.
pub fn open_settings(_: &ClickEvent, _: &mut Window, cx: &mut App) {
    let page = SettingsPage::parse("simulate").unwrap_or_default();
    navigate(Route::Settings(page), cx);
}

/// Money in the workshop's currency.
pub fn money(f: &Format, cents: Cents) -> Formatted {
    f.money(cents, &CURRENCY)
}

/// A date in the user's time zone.
pub fn local(at: &chrono::DateTime<chrono::Utc>) -> chrono::DateTime<chrono::Local> {
    at.with_timezone(&chrono::Local)
}
