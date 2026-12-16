//! Work the app does on its own, and what happens without the user: the accounting
//! sync (an activity with stages, progress and Cancel, failing with Try again), a
//! supplier's price change (a notification with Open supplier) and a stock count
//! arriving from the scanner (a quiet one, logged without a toast). They are reported
//! behind the bell ([`veelume_kit::notify`]); feedback on what the user just did stays
//! a toast.

use veelume_kit::gpui::App;
use veelume_kit::l10n::Texts;
use veelume_kit::notify::{self, Activity, Notification};

use crate::app::navigate;
use crate::backend::{backend, changed};
use crate::route::Route;

/// How much a supplier raises a price by.
const RAISE_PERCENT: u32 = 8;

/// Send the delivered orders' invoices to the accounting system, one at a time: an
/// activity with its stage and progress, which Cancel stops without a report. A
/// failure (offline, the orders failing, Fail the next request) is an error
/// notification with Try again; a finished sync a quiet one.
pub fn run_sync(cx: &mut App) {
    let t = Texts::of(cx);
    let source = tr!(t, "sync-source");
    let activity = Activity::start(cx, tr!(t, "sync-title"))
        .source(source.clone())
        .cancellable();
    activity.stage(tr!(t, "sync-stage-reading"));
    let backend = backend(cx);
    cx.spawn(async move |cx| {
        let total = backend.invoices_to_send();
        activity.stage(tr!(t, "sync-stage-sending"));
        for done in 0..total {
            if activity.is_cancelled() {
                return; // Stopped by the user: nothing to report.
            }
            activity.progress(done, total);
            if let Err(error) = backend.send_invoice().await {
                let reason = error.message(t);
                cx.update(|cx| {
                    notify::notify(
                        Notification::error(tr!(t, "sync-failed"))
                            .body(tr!(t, "sync-failed-body", sent = done, reason = reason))
                            .source(source)
                            .action(tr!(t, "sync-try-again"), |_, cx| run_sync(cx)),
                        cx,
                    );
                });
                return; // The activity ends as it drops.
            }
        }
        activity.progress(total, total);
        cx.update(|cx| {
            notify::notify(
                Notification::success(tr!(t, "sync-done"))
                    .body(tr!(t, "sync-done-body", count = total))
                    .source(source)
                    .quiet(),
                cx,
            );
        });
    })
    .detach();
}

/// A supplier raises a price: an info notification, with Open supplier.
pub fn supplier_price_change(cx: &mut App) {
    let Some(raise) = backend(cx).raise_a_price(RAISE_PERCENT) else {
        return;
    };
    changed(cx);
    let t = Texts::of(cx);
    let supplier = raise.supplier;
    notify::notify(
        Notification::info(tr!(
            t,
            "price-raised-title",
            material = raise.material.as_str(),
            percent = raise.percent
        ))
        .body(tr!(
            t,
            "price-raised-body",
            supplier = raise.supplier_name.as_str()
        ))
        .source(tr!(t, "area-suppliers"))
        .action(tr!(t, "open-supplier"), move |_, cx| {
            navigate(Route::Suppliers(Some(supplier)), cx)
        }),
        cx,
    );
}

/// The scanner's stock count arrives: a quiet notification, in the log only.
pub fn stock_count_imported(cx: &mut App) {
    let count = backend(cx).import_stock_count();
    changed(cx);
    let t = Texts::of(cx);
    notify::notify(
        Notification::success(tr!(t, "stock-imported-title"))
            .body(tr!(t, "stock-imported-body", count = count))
            .source(tr!(t, "area-materials"))
            .quiet(),
        cx,
    );
}
