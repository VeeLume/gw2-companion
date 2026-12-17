//! The notifications page: the bell in a title bar and its states, activities (stages,
//! progress with Cancel, waiting), notifications of each level, quiet ones, actions.
//!
//! `--open center|progress|toasts` once the page has drawn, so a snapshot shows it:
//! the center over two days of entries, the center with only the sync running (its
//! Cancel focused from the keyboard), or a stack of toasts.

use std::time::Duration;

use chrono::{TimeDelta, Utc};
use veelume_kit::dev::DevFlags;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    App, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput,
    WeakEntity, Window, div,
};
use veelume_kit::notify::{self, Activity, Bell, Notification};
use veelume_kit::overlay::{Emphasis, Toast, dismiss_toasts, focus_latest_toast};
use veelume_kit::parts::{
    Button, Icon, IconSize, TitleBar, TypeScale as _, app_title, card, icon, page, page_heading,
    section_header,
};
use veelume_kit::{space, tokens};

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<NotifyPage> {
    window.use_keyed_state("notify-page", cx, NotifyPage::new)
}

pub struct NotifyPage {
    /// Activities that stay while the page shows: what the snapshots catch.
    held: Vec<Activity>,
    bell: FocusHandle,
}

impl NotifyPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let open = DevFlags::from_args(std::env::args().skip(1))
            .value_of("--open")
            .map(str::to_owned);
        if notify::entries(cx).is_empty() {
            seed_log(cx.entity().downgrade(), cx);
        }
        let sync = Activity::start(cx, "Sync with the accounting system")
            .source("Accounting")
            .cancellable();
        sync.stage("Sending invoices");
        sync.progress(12, 40);
        let import = Activity::start(cx, "Import the stock count");
        import.stage("Reading stock-count.csv");
        let publish = Activity::start(cx, "Publish the price list");
        publish.wait("Waiting for the shop to answer");
        if let Some(open) = open {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                this.update_in(cx, |this, window, cx| this.open(&open, window, cx))
                    .ok();
            })
            .detach();
        }
        Self {
            held: vec![sync, import, publish],
            bell: cx.focus_handle(),
        }
    }

    /// Open what `--open` names, the way a user would reach it.
    fn open(&mut self, which: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        match which {
            "center" => {
                dismiss_toasts(window, cx);
                self.open_center(0, window, cx);
            }
            "progress" => {
                dismiss_toasts(window, cx);
                notify::clear_all(cx);
                self.held.truncate(1);
                // Tab to its Cancel: the focus ring shows.
                self.open_center(1, window, cx);
            }
            "toasts" => {
                for n in [
                    Notification::info("Oak planks went up 8 %")
                        .body("Holz Krämer raised the price from today.")
                        .action("Open supplier", |_, _| {}),
                    Notification::success("Price list published"),
                    Notification::warning("Brass hinges are running low")
                        .body("12 left, 40 on open orders."),
                    Notification::error("Sync failed")
                        .body("The accounting system did not answer.")
                        .action("Try again", |_, _| {}),
                ] {
                    notify::notify(n, cx);
                }
                // Focused, the stack opens out: every toast shows.
                later(window, cx, |window, cx| {
                    focus_latest_toast(window, cx);
                });
            }
            other => eprintln!("--open {other}: nothing by that name"),
        }
    }

    fn open_center(&self, tabs: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.bell.focus(window, cx);
        window.defer(cx, |window, cx| press(window, cx, "enter"));
        later(window, cx, move |window, cx| {
            for _ in 0..tabs {
                press(window, cx, "tab");
            }
        });
    }

    fn start_sync(&mut self, fail: bool, cx: &mut Context<'_, Self>) {
        start_sync(cx.entity().downgrade(), fail, cx);
    }
}

/// A sync that sends 40 invoices, a quarter second each; fails at 25 when asked.
fn start_sync(page: WeakEntity<NotifyPage>, fail: bool, cx: &mut App) {
    let activity = Activity::start(cx, "Sync with the accounting system")
        .source("Accounting")
        .cancellable();
    activity.stage("Sending invoices");
    cx.spawn(async move |cx| {
        let total = 40;
        for done in 0..=total {
            if activity.is_cancelled() {
                return; // Cancelled: nothing to report.
            }
            activity.progress(done, total);
            if fail && done == 25 {
                let page = page.clone();
                cx.update(|cx| {
                    notify::notify(
                        Notification::error("Sync failed")
                            .body("The accounting system stopped answering.")
                            .source("Accounting")
                            .action("Try again", move |_, cx| {
                                start_sync(page.clone(), false, cx);
                            }),
                        cx,
                    )
                });
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
        }
        cx.update(|cx| {
            notify::notify(
                Notification::success("Invoices synced")
                    .body("40 invoices sent.")
                    .source("Accounting")
                    .quiet(),
                cx,
            )
        });
    })
    .detach();
}

/// Two days of entries: yesterday's and older are backlog (quiet: no toast), today's
/// toast as they come.
fn seed_log(page: WeakEntity<NotifyPage>, cx: &mut App) {
    let now = Utc::now();
    let ago =
        |hours: i64, minutes: i64| now - TimeDelta::hours(hours) - TimeDelta::minutes(minutes);
    let entries = [
        Notification::success("Invoices sent")
            .body("18 invoices went to the accounting system.")
            .source("Accounting")
            .quiet()
            .at(ago(27, 10)),
        Notification::warning("Brass hinges are running low")
            .body("12 left, 40 on open orders.")
            .source("Stock")
            .action("Order more", |_, _| {})
            .quiet()
            .at(ago(25, 40)),
        Notification::success("Stock count imported")
            .source("Stock")
            .quiet()
            .at(ago(2, 5)),
        Notification::info("Oak planks went up 8 %")
            .body("Holz Krämer raised the price from today.")
            .source("Suppliers")
            .action("Open supplier", |_, _| {})
            .quiet()
            .at(ago(0, 20)),
    ];
    for n in entries {
        notify::notify(n, cx);
    }
    notify::notify(
        Notification::error("Sync failed")
            .body("The accounting system did not answer.")
            .source("Accounting")
            .action("Try again", move |_, cx| {
                start_sync(page.clone(), false, cx)
            }),
        cx,
    );
}

/// Run `f` in `window` once what was just opened has drawn.
fn later(window: &mut Window, cx: &mut App, f: impl FnOnce(&mut Window, &mut App) + 'static) {
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            cx.update(f).ok();
        })
        .detach();
}

fn press(window: &mut Window, cx: &mut App, key: &'static str) {
    let Ok(keystroke) = Keystroke::parse(key) else {
        return;
    };
    window.dispatch_event(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
}

impl Render for NotifyPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let role = tokens(cx).color.role;
        let bar = card(cx)
            .p(veelume_kit::gpui::px(0.))
            .overflow_hidden()
            .child(
                TitleBar::new()
                    .live(false)
                    .leading(app_title(
                        icon(Icon::Stock).size(IconSize::Control),
                        "Workbench",
                    ))
                    .bell(Bell::new().track_focus(&self.bell)),
            );
        let state = |label: &'static str, bell: Bell| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(space::S4)
                .child(bell)
                .child(div().type_caption().text_color(role.muted).child(label))
        };
        let states = div()
            .flex()
            .gap(space::S24)
            .child(state("Idle", Bell::new().id("bell-idle").showing(0, false)))
            .child(state("Busy", Bell::new().id("bell-busy").showing(0, true)))
            .child(state(
                "Unread",
                Bell::new().id("bell-unread").showing(3, false),
            ))
            .child(state(
                "Busy, 128 unread",
                Bell::new().id("bell-many").showing(128, true),
            ));
        let secondary = Emphasis::Secondary.variant();
        let activities = div()
            .flex()
            .flex_wrap()
            .gap(space::S8)
            .child(
                Button::new("run-sync", "Run a sync")
                    .variant(secondary)
                    .on_click(cx.listener(|p, _, _, cx| p.start_sync(false, cx))),
            )
            .child(
                Button::new("run-failing", "Run a sync that fails")
                    .variant(secondary)
                    .on_click(cx.listener(|p, _, _, cx| p.start_sync(true, cx))),
            )
            .child(
                Button::new("end-held", "End the held activities")
                    .variant(secondary)
                    .disabled(self.held.is_empty())
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.held.clear();
                        cx.notify();
                    })),
            );
        let notifications = div()
            .flex()
            .flex_wrap()
            .gap(space::S8)
            .child(
                Button::new("raise-info", "Price change")
                    .variant(secondary)
                    .on_click(|_, _, cx| {
                        notify::notify(
                            Notification::info("Walnut went up 5 %")
                                .source("Suppliers")
                                .action("Open supplier", |_, _| {}),
                            cx,
                        );
                    }),
            )
            .child(
                Button::new("raise-success", "Success")
                    .variant(secondary)
                    .on_click(|_, _, cx| {
                        notify::notify(Notification::success("Price list published"), cx);
                    }),
            )
            .child(
                Button::new("raise-warning", "Warning")
                    .variant(secondary)
                    .on_click(|_, _, cx| {
                        notify::notify(
                            Notification::warning("Brass hinges are running low")
                                .body("12 left, 40 on open orders."),
                            cx,
                        );
                    }),
            )
            .child(
                Button::new("raise-error", "Error")
                    .variant(secondary)
                    .on_click(|_, _, cx| {
                        notify::notify(
                            Notification::error("Backup failed").body("The disk is full."),
                            cx,
                        );
                    }),
            )
            .child(
                Button::new("raise-quiet", "Quiet success")
                    .variant(secondary)
                    .on_click(|_, _, cx| {
                        notify::notify(Notification::success("Stock count imported").quiet(), cx);
                    }),
            )
            .child(
                Button::new("feedback", "Save settings")
                    .variant(secondary)
                    .on_click(|_, window, cx| Toast::new("Settings saved").show(window, cx)),
            );
        page(cx)
            .child(page_heading("Notifications"))
            .child(bar)
            .child(section_header("Bell", None, cx))
            .child(states)
            .child(section_header("Activities", None, cx))
            .child(activities)
            .child(section_header("Notifications", None, cx))
            .child(notifications)
            .child(div().type_caption().text_color(role.muted).child(
                "Save settings is feedback: a toast only, never in the center. Quiet notifications log without a toast.",
            ))
    }
}
