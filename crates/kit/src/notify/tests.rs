use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use chrono::{FixedOffset, TimeZone, Utc};

use super::*;
use crate::gpui::component::Root;
use crate::gpui::{
    self, AppContext as _, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, div, px,
    size,
};
use crate::overlay::toast_count;

fn app(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
        crate::l10n::set_locale(crate::l10n::Locale::EN, cx);
    });
}

/// A window with the bell in it.
struct Host {
    bell: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .justify_end()
            .child(Bell::new().track_focus(&self.bell))
    }
}

fn window(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    app(cx);
    let host = Rc::new(RefCell::new(None));
    let slot = host.clone();
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| Host {
            bell: cx.focus_handle(),
        });
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(900.), px(700.)));
    let host = host.borrow().clone().expect("host built");
    settle(vcx);
    (host, vcx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

/// A key down and up: a focused control is pressed on the key's release.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

fn titles(cx: &App) -> Vec<String> {
    entries(cx)
        .iter()
        .map(|e| e.notification.title.to_string())
        .collect()
}

#[gpui::test]
fn an_activity_ends_on_drop_and_on_early_return(cx: &mut TestAppContext) {
    app(cx);
    cx.update(|cx| {
        let activity = Activity::start(cx, "Sync");
        assert!(busy(cx));
        assert_eq!(activities(cx).len(), 1);
        drop(activity);
        assert!(!busy(cx), "dropping it ends it");

        fn work(cx: &App) -> Result<(), &'static str> {
            let activity = Activity::start(cx, "Import");
            activity.stage("Reading the file");
            Err("the file is gone")?;
            activity.stage("Never reached");
            Ok(())
        }
        assert!(work(cx).is_err());
        assert!(activities(cx).is_empty(), "an early return ends it");
    });
}

#[gpui::test]
fn an_activity_change_reaches_observers(cx: &mut TestAppContext) {
    // It may move to the thread doing the work, and end there.
    fn send_and_sync<T: Send + Sync>() {}
    send_and_sync::<Activity>();

    app(cx);
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    let _observing = cx.update(|cx| observe(move |_| seen.set(seen.get() + 1), cx));
    let activity = cx.update(|cx| Activity::start(cx, "Sync"));
    cx.run_until_parked();
    assert!(changes.get() >= 1, "starting it is a change");
    let before = changes.get();
    activity.progress(1, 2);
    cx.run_until_parked();
    assert!(changes.get() > before, "progress is a change");
    let before = changes.get();
    drop(activity);
    cx.run_until_parked();
    assert!(cx.update(|cx| activities(cx).is_empty()));
    assert!(changes.get() > before, "ending it is a change");
}

#[gpui::test]
fn stages_progress_waiting_and_cancel(cx: &mut TestAppContext) {
    app(cx);
    cx.update(|cx| {
        let activity = Activity::start(cx, "Sync").source("Accounting");
        let phase = |cx: &App| activities(cx)[0].phase.clone();
        assert_eq!(
            phase(cx),
            Phase::Running {
                stage: None,
                progress: None
            }
        );
        activity.stage("Reading invoices");
        activity.progress(3, 10);
        assert_eq!(
            phase(cx),
            Phase::Running {
                stage: Some("Reading invoices".into()),
                progress: Some((3, 10))
            },
            "progress keeps the stage"
        );
        activity.progress(12, 10);
        assert!(
            matches!(
                phase(cx),
                Phase::Running {
                    progress: Some((10, 10)),
                    ..
                }
            ),
            "done never passes the total"
        );
        activity.stage("Sending");
        assert!(
            matches!(phase(cx), Phase::Running { progress: None, .. }),
            "a new stage starts without progress"
        );
        activity.wait("Waiting for the server");
        assert_eq!(
            phase(cx),
            Phase::Waiting {
                reason: "Waiting for the server".into()
            }
        );
        assert_eq!(activities(cx)[0].source.as_deref(), Some("Accounting"));

        // Cancel only where it is offered.
        assert!(!cancel(activity.id(), cx));
        assert!(!activity.is_cancelled());
        let activity = activity.cancellable();
        let handle = activity.cancel_handle();
        assert!(activities(cx)[0].cancellable);
        assert!(cancel(activity.id(), cx));
        assert!(activity.is_cancelled() && handle.is_cancelled());
        assert!(activities(cx)[0].cancelled, "it shows as cancelling");
        drop(activity);
        assert!(!busy(cx));
    });
}

#[gpui::test]
fn quiet_notifications_log_without_a_toast(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    cx.update(|_, cx| {
        notify(Notification::success("Stock count imported").quiet(), cx);
    });
    settle(cx);
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 0);
    assert_eq!(cx.update(|_, cx| titles(cx)), ["Stock count imported"]);
    cx.update(|_, cx| {
        notify(Notification::info("Oak planks went up"), cx);
    });
    settle(cx);
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 1);
}

#[gpui::test]
fn a_warning_toast_stays_and_info_fades(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    cx.update(|_, cx| {
        notify(Notification::info("Oak planks went up"), cx);
        notify(Notification::success("Prices updated"), cx);
        notify(
            Notification::warning("Sync failed").body("The accounting system did not answer."),
            cx,
        );
    });
    settle(cx);
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 3);
    cx.executor().advance_clock(Duration::from_secs(10));
    settle(cx);
    assert_eq!(
        cx.update(|window, cx| toast_count(window, cx)),
        1,
        "only the warning stays"
    );
    assert_eq!(cx.update(|_, cx| entries(cx).len()), 3, "the log keeps all");
    cx.update(crate::overlay::dismiss_toasts);
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert_eq!(cx.update(|window, cx| toast_count(window, cx)), 0);
    assert_eq!(
        cx.update(|_, cx| entries(cx).len()),
        3,
        "closing a toast leaves the entry"
    );
}

#[gpui::test]
fn opening_the_center_marks_read_and_tints_what_was_unread(cx: &mut TestAppContext) {
    let (host, cx) = window(cx);
    cx.update(|_, cx| {
        notify(Notification::info("One").quiet(), cx);
        notify(Notification::info("Two").quiet(), cx);
        notify(Notification::warning("Three").quiet(), cx);
    });
    settle(cx);
    assert_eq!(cx.update(|_, cx| unread(cx)), 3);
    let bell = host.read_with(cx, |h, _| h.bell.clone());
    cx.update(|window, cx| bell.focus(window, cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(cx.update(|_, cx| unread(cx)), 0, "opening marks all read");
    assert_eq!(
        cx.update(|_, cx| cx.global::<NotifyState>().fresh.len()),
        3,
        "marked while open"
    );
    assert!(
        cx.debug_bounds("notify-unread-dot").is_some(),
        "a dot before an unread title"
    );
    assert!(
        !cx.update(|window, _| bell.is_focused(window)),
        "focus is in the center"
    );
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(
        cx.update(|window, _| bell.is_focused(window)),
        "Esc returns to the bell"
    );
    assert!(cx.update(|_, cx| cx.global::<NotifyState>().fresh.is_empty()));
    cx.update(|_, cx| {
        notify(Notification::info("Four").quiet(), cx);
    });
    assert_eq!(cx.update(|_, cx| unread(cx)), 1);
}

#[test]
fn the_badge_caps_at_99() {
    assert_eq!(center::badge_text(0), None);
    assert_eq!(center::badge_text(7).as_deref(), Some("7"));
    assert_eq!(center::badge_text(99).as_deref(), Some("99"));
    assert_eq!(center::badge_text(100).as_deref(), Some("99+"));
}

#[test]
fn the_log_is_bounded_newest_first() {
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).unwrap();
    let mut log = log::Log::default();
    for i in 0..(LOG_LIMIT + 5) {
        log.push(
            Notification::info(format!("N{i}")),
            now + chrono::TimeDelta::seconds(i as i64),
        );
    }
    assert_eq!(log.len(), LOG_LIMIT);
    let titles: Vec<String> = log
        .entries()
        .map(|e| e.notification.title.to_string())
        .collect();
    assert_eq!(
        titles.first().map(String::as_str),
        Some("N104"),
        "newest first"
    );
    assert_eq!(
        titles.last().map(String::as_str),
        Some("N5"),
        "the oldest went"
    );

    // An event dated earlier takes its place by time.
    log.push(
        Notification::info("Late news").at(now + chrono::TimeDelta::seconds(50)),
        now + chrono::TimeDelta::hours(1),
    );
    let titles: Vec<String> = log
        .entries()
        .map(|e| e.notification.title.to_string())
        .collect();
    let late = titles.iter().position(|t| t == "Late news").unwrap();
    assert_eq!(titles[late - 1], "N51");
    assert_eq!(titles[late + 1], "N50");
    assert_eq!(log.len(), LOG_LIMIT);
}

#[test]
fn earlier_groups_by_day_in_the_local_zone() {
    let zone = FixedOffset::east_opt(3600).unwrap();
    let mut log = log::Log::default();
    let at = |d: u32, h: u32| Utc.with_ymd_and_hms(2026, 12, d, h, 30, 0).unwrap();
    log.push(Notification::info("Monday morning"), at(14, 8));
    log.push(Notification::info("Monday night"), at(14, 23)); // Tuesday 00:30 at +1
    log.push(Notification::info("Wednesday"), at(16, 9));
    log.push(Notification::info("Wednesday later"), at(16, 11));
    let days = log::by_day(log.entries(), &zone);
    let shape: Vec<(String, Vec<String>)> = days
        .iter()
        .map(|(day, list)| {
            (
                day.to_string(),
                list.iter()
                    .map(|e| e.notification.title.to_string())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (
                "2026-12-16".to_string(),
                vec!["Wednesday later".to_string(), "Wednesday".to_string()]
            ),
            ("2026-12-15".to_string(), vec!["Monday night".to_string()]),
            ("2026-12-14".to_string(), vec!["Monday morning".to_string()]),
        ]
    );
    let one_day = log::Log::default();
    assert!(log::by_day(one_day.entries(), &zone).is_empty());
}

#[gpui::test]
fn dismiss_and_clear_all(cx: &mut TestAppContext) {
    app(cx);
    cx.update(|cx| {
        notify(Notification::info("One").quiet(), cx);
        let two = notify(Notification::info("Two").quiet(), cx);
        notify(Notification::info("Three").quiet(), cx);
        dismiss(two, cx);
        assert_eq!(titles(cx), ["Three", "One"]);
        mark_all_read(cx);
        assert_eq!(unread(cx), 0);
        clear_all(cx);
        assert!(entries(cx).is_empty());
    });
}

#[gpui::test]
fn the_shell_hears_of_notifications_raised_while_unseen(cx: &mut TestAppContext) {
    app(cx);
    let heard = Rc::new(RefCell::new(Vec::<String>::new()));
    let slot = heard.clone();
    let subscription = cx.update(|cx| {
        on_unseen(
            move |entry, _| slot.borrow_mut().push(entry.notification.title.to_string()),
            cx,
        )
    });
    cx.update(|cx| {
        assert!(is_unseen(cx), "no window is open");
        notify(Notification::error("Sync failed"), cx);
        notify(Notification::success("Imported").quiet(), cx);
    });
    assert_eq!(*heard.borrow(), ["Sync failed"], "quiet ones never come");

    // With a window open (the test window counts as seen), nothing comes.
    let (_window, vcx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| gpui::EmptyView);
        Root::new(view, window, cx)
    });
    vcx.update(|_, cx| {
        assert!(!is_unseen(cx));
        notify(Notification::warning("Price changed"), cx);
    });
    assert_eq!(heard.borrow().len(), 1);

    drop(subscription);
    vcx.update(|window, _| window.remove_window());
    vcx.run_until_parked();
    cx.update(|cx| {
        notify(Notification::error("Sync failed again"), cx);
    });
    assert_eq!(
        heard.borrow().len(),
        1,
        "a dropped subscription hears nothing"
    );
}

#[gpui::test]
fn the_tray_summary_names_what_runs(cx: &mut TestAppContext) {
    app(cx);
    cx.update(|cx| {
        assert_eq!(running_summary(cx), None);
        let sync = Activity::start(cx, "Sync");
        assert_eq!(running_summary(cx).as_deref(), Some("Sync is running"));
        let _import = Activity::start(cx, "Import");
        let _count = Activity::start(cx, "Count");
        assert_eq!(
            running_summary(cx).as_deref(),
            Some("Sync and 2 more are running")
        );
        drop(sync);
        assert_eq!(
            running_summary(cx).as_deref(),
            Some("Import and 1 more are running")
        );
    });
}

#[gpui::test]
fn the_keyboard_reaches_cancel_and_dismiss_in_the_center(cx: &mut TestAppContext) {
    let (host, cx) = window(cx);
    let activity = cx.update(|_, cx| Activity::start(cx, "Sync").cancellable());
    cx.update(|_, cx| {
        notify(Notification::info("Price changed").quiet(), cx);
    });
    settle(cx);
    let bell = host.read_with(cx, |h, _| h.bell.clone());
    cx.update(|window, cx| bell.focus(window, cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    // Clear all, then the activity's Cancel.
    press(cx, "tab");
    press(cx, "tab");
    press(cx, "enter");
    settle(cx);
    assert!(
        activity.is_cancelled(),
        "Tab reaches Cancel and Enter presses it"
    );
    // Then the entry's Dismiss; focus stays in the center, so Esc still closes it.
    press(cx, "tab");
    press(cx, "enter");
    settle(cx);
    assert!(
        cx.update(|_, cx| entries(cx).is_empty()),
        "Dismiss removed it"
    );
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(
        cx.update(|window, _| bell.is_focused(window)),
        "Esc closed the center"
    );
}
