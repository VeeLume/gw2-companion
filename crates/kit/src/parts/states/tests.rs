use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use chrono::{TimeZone, Utc};

use super::words;
use super::*;
use crate::format::{Format, Locale};
use crate::gpui::prelude::*;
use crate::gpui::{
    self, Context, Entity, TestAppContext, VisualTestContext, Window, div, px, size,
};
use crate::parts::ListRow;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn at(h: u32, m: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, h, m, 0).unwrap()
}

fn problem() -> Problem {
    Problem::failed("the server did not answer")
}

#[test]
fn a_load_starts_and_finishes() {
    let from = at(14, 20);
    // Without data: Loading, then Ready or Failed.
    let load = Load::<u32>::Loading.start();
    assert_eq!(load, Load::Loading);
    assert_eq!(load.clone().finish(Ok(3), from), Load::Ready(3));
    assert_eq!(load.finish(Err(problem()), from), Load::Failed(problem()));
    // A failure starts over without data.
    assert_eq!(Load::<u32>::Failed(problem()).start(), Load::Loading);
    // With data: Refreshing keeps it; a failure keeps it too, from when it was loaded.
    let load = Load::Ready(3).start();
    assert_eq!(load, Load::Refreshing(3));
    assert_eq!(load.clone().finish(Ok(4), from), Load::Ready(4));
    let failed = load.finish(Err(Problem::Offline), from);
    assert_eq!(failed, Load::RefreshFailed(3, Problem::Offline, from));
    // Refreshing again from a failed refresh; the holder passes the data's time back
    // in (`LoadState` keeps it), and the data stays.
    let again = failed.start();
    assert_eq!(again, Load::Refreshing(3));
    let again = again.finish(Err(problem()), from);
    assert_eq!(again, Load::RefreshFailed(3, problem(), from));
    assert_eq!(again.data(), Some(&3));
    assert_eq!(again.problem(), Some(&problem()));
    // A failure on a failure keeps the first time: the data is still from then.
    let twice = again.finish(Err(Problem::Offline), at(15, 0));
    assert_eq!(twice, Load::RefreshFailed(3, Problem::Offline, from));
}

#[test]
fn errors_become_problems_in_the_users_words() {
    #[derive(Debug)]
    struct Outer(std::io::Error);
    impl std::fmt::Display for Outer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("The server did not answer.")
        }
    }
    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }
    let error = Outer(std::io::Error::other("HTTP 504 from /v2/orders"));
    assert_eq!(
        Problem::from_error(&error),
        Problem::failed("the server did not answer").details("HTTP 504 from /v2/orders")
    );
    let plain = std::io::Error::other("API key refused");
    assert_eq!(
        Problem::from_error(&plain),
        Problem::failed("API key refused")
    );
}

#[test]
fn the_words_say_what_happened() {
    let en = Format::new(Locale::EN).at(at(16, 0));
    let de = Format::new(Locale::DE).at(at(16, 0));
    assert_eq!(
        words::failure_line(&problem(), crate::l10n::Texts::default()),
        "Could not load, the server did not answer"
    );
    assert_eq!(
        words::failure_line(&Problem::Offline, crate::l10n::Texts::default()),
        "Could not load, you are offline"
    );
    let permission = Problem::permission("Your key needs the inventories permission to show this");
    assert_eq!(
        words::failure_line(&permission, crate::l10n::Texts::default()),
        "Your key needs the inventories permission to show this"
    );
    assert_eq!(
        words::page_failure(&problem(), crate::l10n::Texts::default()),
        "Could not load this page, the server did not answer."
    );
    let since = chrono::Local
        .with_ymd_and_hms(2026, 12, 16, 14, 20, 0)
        .unwrap()
        .with_timezone(&Utc);
    let en_now = Format::new(Locale::EN).at(since + chrono::TimeDelta::hours(1));
    assert_eq!(
        words::refresh_failure(&problem(), since, en_now),
        "Could not refresh, from 14:20"
    );
    assert_eq!(
        words::refresh_failure(&Problem::Offline, since, en_now),
        "Offline, from 14:20"
    );
    assert_eq!(words::freshness(at(14, 0), en), "from 2 hours ago");
    assert_eq!(words::freshness(at(14, 0), de), "Stand vor 2 Stunden");
    let yesterday = at(16, 0) - chrono::TimeDelta::hours(30);
    assert!(
        words::freshness(yesterday, en).starts_with("from "),
        "a date or yesterday, never a capital after from"
    );
    assert!(
        !words::freshness(yesterday, en).contains("Yesterday"),
        "{}",
        words::freshness(yesterday, en)
    );
}

/// A view with one part: orders, drawn from their load state.
struct Orders {
    orders: LoadState<Vec<&'static str>>,
}

impl Render for Orders {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(
            self.orders
                .view("orders")
                .header("Orders", None)
                .data(|orders| div().children(orders.iter().map(|o| ListRow::new(*o, *o))))
                .skeleton(|| crate::parts::skeleton_list(3, false, false))
                .on_retry(|_, _, _| {})
                .render(cx),
        )
    }
}

fn orders<'a>(
    load: LoadState<Vec<&'static str>>,
    cx: &'a mut TestAppContext,
) -> (Entity<Orders>, &'a mut VisualTestContext, Rc<Cell<u32>>) {
    cx.update(crate::init);
    let (view, vcx) = cx.add_window_view(move |_, _| Orders { orders: load });
    let notified = Rc::new(Cell::new(0));
    let seen = notified.clone();
    vcx.update(|_, cx| {
        cx.observe(&view, move |_, _| seen.set(seen.get() + 1))
            .detach();
    });
    (view, vcx, notified)
}

/// What the orders part shows now, by the test clock.
fn shown(view: &Entity<Orders>, cx: &mut VisualTestContext) -> &'static str {
    view.read_with(cx, |v, cx| match v.orders.shown(cx) {
        Shown::Nothing => "nothing",
        Shown::Skeleton => "skeleton",
        Shown::Failed(_) => "failed",
        Shown::Data {
            refreshing: true, ..
        } => "refreshing",
        Shown::Data {
            refresh_failed: Some(_),
            ..
        } => "refresh failed",
        Shown::Data { .. } => "data",
    })
}

fn advance(cx: &mut VisualTestContext, by: Duration) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

#[gpui::test]
fn no_skeleton_before_300_ms(cx: &mut TestAppContext) {
    let (view, cx, notified) = orders(LoadState::new(), cx);
    view.update(cx, |v, cx| v.orders.start(cx));
    assert_eq!(shown(&view, cx), "nothing");
    let before = notified.get();
    advance(cx, ms(299));
    assert_eq!(shown(&view, cx), "nothing");
    assert_eq!(
        notified.get(),
        before,
        "no re-render before the skeleton is due"
    );
    advance(cx, ms(1));
    assert_eq!(shown(&view, cx), "skeleton");
    assert!(notified.get() > before, "the timer re-renders the view");
}

#[gpui::test]
fn an_answer_within_300_ms_never_shows_a_skeleton(cx: &mut TestAppContext) {
    let (view, cx, _) = orders(LoadState::new(), cx);
    view.update(cx, |v, cx| v.orders.start(cx));
    advance(cx, ms(200));
    view.update(cx, |v, cx| v.orders.finish(Ok(vec!["Oak table"]), cx));
    assert_eq!(shown(&view, cx), "data");
    advance(cx, ms(1000));
    assert_eq!(shown(&view, cx), "data");
}

#[gpui::test]
fn a_shown_skeleton_stays_400_ms(cx: &mut TestAppContext) {
    let (view, cx, notified) = orders(LoadState::new(), cx);
    view.update(cx, |v, cx| v.orders.start(cx));
    advance(cx, ms(350));
    assert_eq!(shown(&view, cx), "skeleton");
    // The answer comes 50 ms after the skeleton showed: it waits until 700 ms.
    view.update(cx, |v, cx| v.orders.finish(Ok(vec!["Oak table"]), cx));
    assert_eq!(shown(&view, cx), "skeleton");
    advance(cx, ms(349));
    assert_eq!(shown(&view, cx), "skeleton");
    let before = notified.get();
    advance(cx, ms(1));
    assert_eq!(shown(&view, cx), "data");
    assert!(notified.get() > before, "the timer re-renders the view");
}

#[gpui::test]
fn a_failure_also_waits_for_the_skeleton(cx: &mut TestAppContext) {
    let (view, cx, _) = orders(LoadState::new(), cx);
    view.update(cx, |v, cx| v.orders.start(cx));
    advance(cx, ms(320));
    view.update(cx, |v, cx| v.orders.finish(Err(problem()), cx));
    assert_eq!(shown(&view, cx), "skeleton");
    advance(cx, ms(380));
    assert_eq!(shown(&view, cx), "failed");
    // Try again while the failure shows: a new wait, nothing for 300 ms.
    view.update(cx, |v, cx| v.orders.start(cx));
    assert_eq!(shown(&view, cx), "nothing");
    advance(cx, ms(300));
    assert_eq!(shown(&view, cx), "skeleton");
}

#[gpui::test]
fn a_long_answer_shows_once_it_comes(cx: &mut TestAppContext) {
    let (view, cx, _) = orders(LoadState::new(), cx);
    view.update(cx, |v, cx| v.orders.start(cx));
    advance(cx, ms(2000));
    assert_eq!(shown(&view, cx), "skeleton");
    view.update(cx, |v, cx| v.orders.finish(Ok(vec!["Oak table"]), cx));
    assert_eq!(shown(&view, cx), "data", "shown long enough already");
}

#[gpui::test]
fn starting_again_keeps_a_shown_skeleton(cx: &mut TestAppContext) {
    let (view, cx, _) = orders(LoadState::new(), cx);
    view.update(cx, |v, cx| v.orders.start(cx));
    advance(cx, ms(400));
    view.update(cx, |v, cx| v.orders.start(cx));
    assert_eq!(shown(&view, cx), "skeleton", "no flash back to nothing");
}

#[gpui::test]
fn a_refresh_keeps_the_data_and_its_spinner_does_not_flash(cx: &mut TestAppContext) {
    let (view, cx, _) = orders(LoadState::ready(vec!["Oak table"], Utc::now()), cx);
    assert_eq!(shown(&view, cx), "data");
    view.update(cx, |v, cx| v.orders.start(cx));
    assert_eq!(shown(&view, cx), "data", "no spinner in the first 300 ms");
    advance(cx, ms(300));
    assert_eq!(shown(&view, cx), "refreshing");
    view.update(cx, |v, cx| v.orders.finish(Err(Problem::Offline), cx));
    assert_eq!(shown(&view, cx), "refreshing", "the spinner stays 400 ms");
    advance(cx, ms(400));
    assert_eq!(shown(&view, cx), "refresh failed");
    view.read_with(cx, |v, _| {
        assert_eq!(v.orders.data(), Some(&vec!["Oak table"]));
    });
}

/// A list with a normal row and a failed one.
struct Materials;

impl Render for Materials {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .w(px(480.))
            .child(
                ListRow::new("oak", "Oak planks")
                    .detail("Holzhof Berger")
                    .value("120"),
            )
            .child(ListRow::new("walnut", "Walnut planks").failed(&problem(), |_, _, _| {}))
            .child(
                ListRow::new("linseed", "Linseed oil")
                    .detail("Farbenhaus")
                    .value("8")
                    .refresh_failed(&Problem::Offline, Utc::now()),
            )
    }
}

#[gpui::test]
fn a_failed_row_is_named_like_the_others(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, _| Materials);
    cx.simulate_resize(size(px(600.), px(400.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let bounds = |cx: &mut VisualTestContext, s: &'static str| cx.debug_bounds(s).expect(s);
    let ok_title = bounds(cx, "list-row-title-oak");
    let failed_title = bounds(cx, "list-row-title-walnut");
    let ok_detail = bounds(cx, "list-row-detail-oak");
    let failed_detail = bounds(cx, "list-row-detail-walnut");
    let stale_detail = bounds(cx, "list-row-detail-linseed");
    // The same line boxes at the same place: the same type role, the same row.
    assert_eq!(ok_title.size.height, failed_title.size.height);
    assert_eq!(ok_title.origin.x, failed_title.origin.x);
    assert_eq!(ok_detail.size.height, failed_detail.size.height);
    assert_eq!(ok_detail.origin.x, failed_detail.origin.x);
    assert_eq!(ok_detail.size.height, stale_detail.size.height);
    // Rows the same height: the failed row's button fits its row.
    let row = failed_title.origin.y - ok_title.origin.y;
    let list_row = cx.update(|_, cx| crate::tokens(cx).metrics.list_row);
    assert_eq!(row, list_row);
}

/// Orders whose refresh failed, drawn with a header that fills a 400 px column, and
/// again without one, the status going to a header the page owns.
struct Filled {
    orders: LoadState<Vec<&'static str>>,
    own_header: bool,
}

impl Render for Filled {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let view = self
            .orders
            .view("orders")
            .header("Orders", None)
            .fill()
            .on_retry(|_, _, _| {})
            .data(|_| div().debug_selector(|| "orders-body".into()).size_full());
        let column = div().w(px(600.)).h(px(400.)).flex().flex_col();
        if self.own_header {
            let parts = view.render_parts(cx);
            column
                .child(
                    div()
                        .debug_selector(|| "page-header".into())
                        .flex()
                        .items_center()
                        .h(px(40.))
                        .child("Orders")
                        .children(parts.status),
                )
                .child(div().flex_1().min_h_0().child(parts.body))
        } else {
            column.child(view.render(cx))
        }
    }
}

fn filled(own_header: bool, cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| {
        crate::init(cx);
        crate::format::set_locale(Locale::EN, cx);
    });
    let load = LoadState::from_load(
        Load::RefreshFailed(vec!["Oak table"], problem(), at(14, 20)),
        Some(at(14, 20)),
    );
    let (_, cx) = cx.add_window_view(move |_, _| Filled {
        orders: load,
        own_header,
    });
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

#[gpui::test]
fn a_load_view_with_a_header_fills_its_parent(cx: &mut TestAppContext) {
    let cx = filled(false, cx);
    let body = cx.debug_bounds("orders-body").expect("the data");
    let control = cx.update(|_, cx| crate::tokens(cx).metrics.control);
    assert_eq!(
        body.size.height,
        px(400.) - control,
        "the header's height, then the rest"
    );
}

#[gpui::test]
fn a_failed_refresh_puts_try_again_right_after_its_sentence(cx: &mut TestAppContext) {
    let cx = filled(false, cx);
    let note = cx
        .debug_bounds("refresh-failed-note")
        .expect("the sentence");
    let retry = cx.debug_bounds("refresh-failed-retry").expect("Try again");
    let gap = retry.left() - note.right();
    assert!(
        gap >= px(0.) && gap <= crate::space::S8,
        "next to it: {gap:?}"
    );
}

#[gpui::test]
fn a_page_header_can_carry_the_status(cx: &mut TestAppContext) {
    let cx = filled(true, cx);
    let header = cx.debug_bounds("page-header").expect("the page's header");
    let note = cx
        .debug_bounds("refresh-failed-note")
        .expect("the failed refresh");
    assert!(header.contains(&note.center()), "in the page's own header");
    let body = cx.debug_bounds("orders-body").expect("the data");
    assert_eq!(body.size.height, px(360.), "the rest of the column");
}

/// What `f` logs, as plain text.
fn logged(f: impl FnOnce()) -> String {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let sink = Sink::default();
    let writer = sink.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, f);
    String::from_utf8(sink.0.lock().unwrap().clone()).unwrap()
}

#[test]
fn a_failure_shown_is_logged_by_its_view_with_its_details() {
    let log = logged(|| {
        super::load::log_problem(
            "gw2_companion::views::api_key::ApiKeyPage",
            &problem().details("timed out after 30 s"),
        );
    });
    assert!(log.contains("WARN"), "{log}");
    assert!(log.contains("view=\"ApiKeyPage\""), "{log}");
    assert!(log.contains("the server did not answer"), "{log}");
    assert!(log.contains("timed out after 30 s"), "{log}");
}

#[test]
fn being_offline_or_lacking_a_permission_is_logged_as_information() {
    let log = logged(|| {
        super::load::log_problem("kit::Table<app::Row>", &Problem::Offline);
        super::load::log_problem(
            "Wallet",
            &Problem::permission("Your key needs the wallet permission"),
        );
    });
    assert!(!log.contains("WARN"), "{log}");
    assert!(log.contains("view=\"Table\""), "{log}");
    assert!(log.contains("wallet permission"), "{log}");
}
