use std::time::Duration;

use chrono::{DateTime, TimeZone as _, Utc};
use veelume_kit::gpui::{self, TestAppContext};

use super::*;
use crate::model::{ARCHIVED, OrderStatus};

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 9, 30, 0).unwrap()
}

fn backend(cx: &TestAppContext, simulate: Simulate) -> Backend {
    Backend::new(Data::seed(now()), simulate, now(), cx.executor())
}

#[gpui::test]
async fn reads_answer_from_the_seed(cx: &mut TestAppContext) {
    let b = backend(cx, Simulate::instant());
    let all = b.orders(OrderFilter::All).await.unwrap();
    assert_eq!(all.len(), 120 + ARCHIVED);
    let open = b.orders(OrderFilter::Open).await.unwrap().len();
    let ready = b.orders(OrderFilter::Ready).await.unwrap().len();
    let delivered = b.orders(OrderFilter::Delivered).await.unwrap().len();
    assert_eq!(
        open + ready + delivered,
        120 + ARCHIVED,
        "the sub pages split the orders"
    );
    assert!(
        all.windows(2).all(|w| w[0].number > w[1].number),
        "newest first"
    );
    assert_eq!(b.materials().await.unwrap().len(), 60);
    assert_eq!(b.customers().await.unwrap().len(), 40);
    assert_eq!(b.suppliers().await.unwrap().len(), 12);
    assert_eq!(b.pricing().await.unwrap().products.len(), 15);

    let detail = b.order(all[0].number).await.unwrap();
    assert_eq!(detail.order.total(), all[0].total);
    assert_eq!(
        detail.lines.iter().map(|l| l.total).sum::<Cents>(),
        all[0].total
    );
    let record = b.customer(detail.customer.id).await.unwrap();
    assert!(record.orders.iter().any(|o| o.number == all[0].number));
    assert_eq!(record.row.orders, record.orders.len());

    let overview = b.overview().await.unwrap();
    assert_eq!(overview.open, open);
    assert_eq!(overview.ready, ready);
    assert_eq!(overview.revenue_by_month.len(), 6);
    assert!(!overview.below_reorder.is_empty());
    assert_eq!(overview.activity.len(), 8);
}

#[gpui::test]
async fn latency_waits_as_set(cx: &mut TestAppContext) {
    let b = backend(cx, Simulate::instant());
    let clock = cx.executor();
    for (latency, min, max) in [
        (Latency::None, 0, 0),
        (Latency::Normal, 300, 800),
        (Latency::Slow, 3_000, 3_000),
    ] {
        b.set_simulate(Simulate {
            latency,
            ..Simulate::default()
        });
        for _ in 0..4 {
            let start = clock.now();
            b.profile().await.unwrap();
            let waited = clock.now().duration_since(start).as_millis();
            assert!(
                (min..=max).contains(&waited),
                "{latency:?} waited {waited} ms"
            );
        }
    }
}

#[gpui::test]
async fn fail_next_fails_one_request(cx: &mut TestAppContext) {
    let mut switches = Simulate::instant();
    switches.fail_next = true;
    let b = backend(cx, switches);
    let error = b.materials().await.unwrap_err();
    assert_eq!(error, BackendError::Unavailable(Area::Materials));
    assert!(error.can_retry());
    assert!(!b.simulate().fail_next, "turns itself off");
    assert!(b.materials().await.is_ok());
}

#[gpui::test]
async fn a_failing_area_fails_every_request_there_only(cx: &mut TestAppContext) {
    let mut switches = Simulate::instant();
    switches.failing.insert(Area::Orders);
    let b = backend(cx, switches);
    for _ in 0..3 {
        assert_eq!(
            b.orders(OrderFilter::All).await.unwrap_err(),
            BackendError::Unavailable(Area::Orders)
        );
    }
    assert!(b.set_status(1001, OrderStatus::Ready).await.is_err());
    assert!(b.customers().await.is_ok());
    assert!(b.overview().await.is_ok());
}

#[gpui::test]
async fn offline_fails_everything_at_once(cx: &mut TestAppContext) {
    let b = backend(
        cx,
        Simulate {
            latency: Latency::Slow,
            offline: true,
            ..Simulate::default()
        },
    );
    let clock = cx.executor();
    let start = clock.now();
    assert_eq!(b.overview().await.unwrap_err(), BackendError::Offline);
    assert_eq!(b.suppliers().await.unwrap_err(), BackendError::Offline);
    assert_eq!(
        clock.now(),
        start,
        "no waiting for a server that cannot answer"
    );
}

#[gpui::test]
async fn a_denied_area_says_so(cx: &mut TestAppContext) {
    let mut switches = Simulate::instant();
    switches.denied.insert(Area::Workshop);
    let b = backend(cx, switches);
    let error = b.profile().await.unwrap_err();
    assert_eq!(error, BackendError::Denied(Area::Workshop));
    assert!(!error.can_retry());
    assert!(error.to_string().contains("workshop profile"));
    assert!(b.materials().await.is_ok());
}

#[gpui::test]
async fn writes_change_the_store(cx: &mut TestAppContext) {
    let b = backend(cx, Simulate::instant());
    let oak = b.set_stock(1, 7).await.unwrap();
    assert_eq!((oak.stock, oak.history.last().copied()), (7, Some(7)));
    let materials = b.materials().await.unwrap();
    assert_eq!(materials[0].material.stock, 7);
    let overview = b.overview().await.unwrap();
    assert_eq!(
        overview.activity[0].text,
        "Stock of Oak board 27 mm counted."
    );

    let draft = b
        .orders(OrderFilter::Open)
        .await
        .unwrap()
        .into_iter()
        .find(|o| o.status == OrderStatus::Draft)
        .expect("a draft order");
    cx.executor().advance_clock(Duration::from_secs(60));
    let moved = b
        .set_status(draft.number, OrderStatus::Confirmed)
        .await
        .unwrap();
    assert_eq!(moved.status, OrderStatus::Confirmed);
    assert_eq!(moved.updated, now() + chrono::Duration::seconds(60));

    let saved = b.update_profile(|p| p.hourly_rate = 6_000).await.unwrap();
    assert_eq!(b.profile().await.unwrap(), saved);
    let renamed = b
        .update_profile(|p| p.name = "Workbench Joinery".into())
        .await
        .unwrap();
    assert_eq!(
        renamed.hourly_rate, 6_000,
        "one change keeps the other's fields"
    );
    assert!(matches!(
        b.update_profile(|p| p.name = "  ".into()).await,
        Err(BackendError::Invalid(_))
    ));
    assert_eq!(
        b.profile().await.unwrap().name,
        "Workbench Joinery",
        "nothing stored"
    );

    let customer = b.save_notes(3, "Call first.".into()).await.unwrap();
    assert_eq!(customer.notes, "Call first.");
    assert_eq!(
        b.customer(3).await.unwrap().row.customer.notes,
        "Call first."
    );
    assert_eq!(
        b.set_stock(999, 1).await.unwrap_err().to_string(),
        "Material 999 no longer exists."
    );
}

#[gpui::test]
async fn deleted_orders_can_be_restored_within_the_undo_window(cx: &mut TestAppContext) {
    let b = backend(cx, Simulate::instant());
    let deleted = b.delete_order(1050).await.unwrap();
    assert_eq!(deleted.undo_for, UNDO_WINDOW);
    assert_eq!(
        b.orders(OrderFilter::All).await.unwrap().len(),
        119 + ARCHIVED
    );
    assert_eq!(
        b.order(1050).await.unwrap_err(),
        BackendError::NotFound("Order 1050".into())
    );

    cx.executor()
        .advance_clock(UNDO_WINDOW - Duration::from_secs(1));
    let restored = b.undo_delete(1050).await.unwrap();
    assert_eq!(restored.number, 1050);
    let all = b.orders(OrderFilter::All).await.unwrap();
    assert_eq!(all.len(), 120 + ARCHIVED);
    assert!(
        all.windows(2).all(|w| w[0].number > w[1].number),
        "back in place"
    );

    b.delete_order(1050).await.unwrap();
    cx.executor()
        .advance_clock(UNDO_WINDOW + Duration::from_secs(1));
    assert_eq!(
        b.undo_delete(1050).await.unwrap_err(),
        BackendError::UndoExpired(1050)
    );
    assert_eq!(
        b.orders(OrderFilter::All).await.unwrap().len(),
        119 + ARCHIVED
    );
}

#[gpui::test]
async fn delivered_orders_older_than_a_year_go_together(cx: &mut TestAppContext) {
    let b = backend(cx, Simulate::instant());
    let stale = b.stale_delivered().await.unwrap();
    assert_eq!(stale.len(), ARCHIVED);
    assert_eq!(b.delete_orders(stale.clone()).await.unwrap(), ARCHIVED);
    assert_eq!(b.orders(OrderFilter::All).await.unwrap().len(), 120);
    assert!(b.stale_delivered().await.unwrap().is_empty());
    assert_eq!(b.delete_orders(stale).await.unwrap(), 0, "already gone");
}

#[test]
fn switches_parse() {
    let mut s = Simulate::default();
    s.apply("slow, offline,fail:orders,deny:workshop,fail-next")
        .unwrap();
    assert_eq!(s.latency, Latency::Slow);
    assert!(s.offline && s.fail_next);
    assert!(s.failing.contains(&Area::Orders));
    assert!(s.denied.contains(&Area::Workshop));
    assert!(s.apply("fail:attic").is_err());
    assert!(s.apply("sideways").is_err());
    s.apply("instant").unwrap();
    assert_eq!(s.latency, Latency::None);
}

#[test]
fn errors_read_as_sentences() {
    for error in [
        BackendError::Offline,
        BackendError::Unavailable(Area::Orders),
        BackendError::Denied(Area::Suppliers),
        BackendError::NotFound("Order 1001".into()),
        BackendError::UndoExpired(1001),
    ] {
        let text = error.to_string();
        assert!(text.ends_with('.'), "{text}");
        assert!(text.starts_with(char::is_uppercase), "{text}");
    }
}
