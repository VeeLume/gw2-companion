//! The search page: a workshop's 80 orders behind one scope field, with tokens in the
//! field, the Filters panel, the result count and the Sort menu; below, a scope whose
//! filters leave nothing, and one whose orders are loading.
//!
//! The orders start filtered (Status: Open, Ready and Rush: Yes) so the tokens show.
//! `--open panel` opens the Filters panel once the page has drawn.

use std::time::Duration;

use chrono::{DateTime, TimeDelta, TimeZone as _, Utc};
use veelume_kit::dev::DevFlags;
use veelume_kit::format::{Currency, Format, Formatted, Locale};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Window, div, px,
};
use veelume_kit::parts::search::{Choice, Pick};
use veelume_kit::parts::{
    EmptyState, Facet, FacetState, Facets, Icon, ListRow, PageWidth, SearchBar, SearchEvent,
    SortKey, SortOption, SortValue, SortWords, TypeScale as _, icon, page_heading, page_of,
    scroll_area, skeleton_list,
};
use veelume_kit::{space, tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Business,
    Private,
}

#[derive(Clone, Debug)]
struct Order {
    number: SharedString,
    customer: &'static str,
    kind: Kind,
    status: &'static str,
    /// Days from today; below zero is overdue.
    due: i64,
    /// Euro cents.
    total: i64,
    rush: bool,
}

/// Euros without cents: the bands' edges are whole amounts.
const WHOLE_EUROS: Currency = Currency::new("\u{20ac}", 0);

const STATUSES: [&str; 4] = ["Open", "In progress", "Ready", "Shipped"];

const CUSTOMERS: [(&str, Kind); 16] = [
    ("Holzhof Berger", Kind::Business),
    ("Caf\u{e9} Lindner", Kind::Business),
    ("Marie Schulz", Kind::Private),
    ("Zo\u{eb} M\u{fc}ller", Kind::Private),
    ("Jos\u{e9} \u{c1}lvarez", Kind::Private),
    ("Atelier Dubois", Kind::Business),
    ("Jonas Wei\u{df}", Kind::Private),
    ("Hotel Seeblick", Kind::Business),
    ("Anna Kowalczyk", Kind::Private),
    ("S\u{f8}ren Holm", Kind::Private),
    ("Gasthaus Krone", Kind::Business),
    ("Lena Nov\u{e1}k", Kind::Private),
    ("B\u{e4}ckerei Gro\u{df}", Kind::Business),
    ("\u{c9}mile Laurent", Kind::Private),
    ("Studio Nordlicht", Kind::Business),
    ("Br\u{f6}nte M\u{f6}bel", Kind::Business),
];

/// The day the page calls today, so a snapshot is the same on any day.
fn today() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("a valid date")
}

/// 80 orders, the same every run: private customers order under €2,000, shipped
/// orders were due before today.
fn orders() -> Vec<Order> {
    let mut seed: u64 = 0x5eed_1042;
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    (0..80)
        .map(|i| {
            let (customer, kind) = CUSTOMERS[next(CUSTOMERS.len() as u64) as usize];
            let status = match next(10) {
                0..=3 => STATUSES[0],
                4..=5 => STATUSES[1],
                6..=7 => STATUSES[2],
                _ => STATUSES[3],
            };
            let due = if status == "Shipped" {
                -1 - next(20) as i64
            } else {
                next(46) as i64 - 6
            };
            let total = match kind {
                Kind::Business => 30_000 + next(450_000) as i64,
                Kind::Private => 8_000 + next(182_000) as i64,
            };
            Order {
                number: format!("W-{}", 1001 + i).into(),
                customer,
                kind,
                status,
                due,
                total,
                rush: status != "Shipped" && next(5) == 0,
            }
        })
        .collect()
}

fn due_date(days: i64) -> DateTime<Utc> {
    today() + TimeDelta::days(days)
}

/// The orders' scope: words search the number and the customer.
fn facets() -> Facets<Order> {
    let f = Format::new(Locale::EN);
    let euros = |n: i64| f.money(n, &WHOLE_EUROS);
    Facets::new("Search orders by number or customer", "order", "orders")
        .text(|o: &Order| o.number.clone())
        .text(|o: &Order| o.customer.into())
        .facet(Facet::any("status", "Status", |o: &Order| o.status.into()).values(STATUSES))
        .facet(
            Facet::range("due", "Due", |o: &Order| Some(o.due as f64))
                .band("Overdue", None, Some(0.))
                .band("This week", Some(0.), Some(7.))
                .band("Next week", Some(7.), Some(14.))
                .band("Later", Some(14.), None)
                .format(|days, f| f.date(&due_date(days as i64))),
        )
        .facet(
            Facet::range("total", "Total", |o: &Order| Some(o.total as f64 / 100.))
                .band(format!("Under {}", euros(500)), None, Some(500.))
                .band(
                    f.range_of(&euros(500), &euros(2_000)).text,
                    Some(500.),
                    Some(2_000.),
                )
                .band(format!("Over {}", euros(2_000)), Some(2_000.), None)
                .format(|v, f| f.money(v.round() as i64, &WHOLE_EUROS)),
        )
        .facet(
            Facet::one("customer", "Customer", |o: &Order| {
                match o.kind {
                    Kind::Business => "Business",
                    Kind::Private => "Private",
                }
                .into()
            })
            .values(["Business", "Private"]),
        )
        .facet(Facet::yes_no("rush", "Rush", |o: &Order| o.rush))
        .sort_both("due", "Due date", SortWords::Upcoming, |o: &Order| {
            SortValue::Number(o.due as f64)
        })
        .sort(SortOption::new(
            SortKey::descending("total"),
            "Total",
            SortWords::Amount,
            |o: &Order| SortValue::Number(o.total as f64),
        ))
        .sort(SortOption::new(
            SortKey::ascending("total"),
            "Total",
            SortWords::Amount,
            |o: &Order| SortValue::Number(o.total as f64),
        ))
        .sort(SortOption::new(
            SortKey::ascending("customer"),
            "Customer",
            SortWords::Alphabet,
            |o: &Order| SortValue::Text(o.customer.into()),
        ))
}

/// `choices` of the facets named, switched on.
fn state(choices: &[(usize, Choice)]) -> FacetState {
    let f = facets();
    let mut state = FacetState::default();
    for (facet, choice) in choices {
        f.toggle(&mut state, *facet, choice);
    }
    state
}

pub struct SearchPage {
    orders: Entity<SearchBar<Order>>,
    none: Entity<SearchBar<Order>>,
    loading: Entity<SearchBar<Order>>,
    many: Entity<SearchBar<Order>>,
    _changes: [Subscription; 2],
}

impl SearchPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let rows = orders();
        let start = state(&[
            (0, Choice::Value("Open".into())),
            (0, Choice::Value("Ready".into())),
            (4, Choice::Flag(true)),
        ]);
        let orders = cx.new(|cx| {
            SearchBar::new("orders-search", facets(), rows.clone(), window, cx)
                .with_state(start, window, cx)
        });
        let mut nothing = state(&[(3, Choice::Value("Private".into()))]);
        nothing.set(
            "total",
            Some(Pick::Range {
                from: Some(2_000.),
                to: None,
            }),
        );
        let none = cx.new(|cx| {
            SearchBar::new("orders-none", facets(), rows, window, cx)
                .with_state(nothing, window, cx)
        });
        let loading = cx.new(|cx| {
            let mut bar = SearchBar::new("orders-loading", facets(), Vec::new(), window, cx);
            bar.set_loading(true, cx);
            bar
        });
        // Every status and more on: the tokens that do not fit collapse into a count.
        let many_on = state(&[
            (0, Choice::Value("Open".into())),
            (0, Choice::Value("In progress".into())),
            (0, Choice::Value("Ready".into())),
            (0, Choice::Value("Shipped".into())),
            (1, Choice::Band(0)),
            (2, Choice::Band(2)),
            (4, Choice::Flag(true)),
        ]);
        let many = cx.new(|cx| {
            SearchBar::new("orders-many", facets(), self::orders(), window, cx)
                .with_state(many_on, window, cx)
        });
        let redraw = |_: &mut Self, _, _: &SearchEvent, cx: &mut Context<'_, Self>| cx.notify();
        let changes = [cx.subscribe(&orders, redraw), cx.subscribe(&none, redraw)];
        let open = DevFlags::from_args(std::env::args().skip(1))
            .value_of("--open")
            .map(str::to_owned);
        if open.as_deref() == Some("panel") {
            let bar = orders.clone();
            cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                bar.update_in(cx, |bar, window, cx| bar.open_panel(window, cx))
                    .ok();
            })
            .detach();
        }
        Self {
            orders,
            none,
            loading,
            many,
            _changes: changes,
        }
    }

    fn section(title: &'static str, cx: &App) -> impl IntoElement {
        div()
            .pt(space::S8)
            .type_label()
            .text_color(tokens(cx).color.role.muted)
            .child(title)
    }

    /// The orders the bar leaves, as a list; or, when it leaves none, the no-matches
    /// state with its "Clear filters".
    fn results(id: &'static str, bar: &Entity<SearchBar<Order>>, cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let search = bar.read(cx);
        if search.matches().is_empty() {
            let all = search.rows().len();
            let bar = bar.clone();
            return EmptyState::no_matches((id, 0usize), "No orders match these filters")
                .body(format!("Clear them to see all {} orders.", f.count(all)))
                .on_clear(move |_, window, cx| bar.update(cx, |bar, cx| bar.clear(window, cx)))
                .into_any_element();
        }
        let rows = search.rows();
        div()
            .flex()
            .flex_col()
            .children(search.matches().iter().map(|&i| {
                let o = &rows[i];
                let verb = match o.status {
                    "Shipped" => "has shipped".to_owned(),
                    status => format!("is {}", status.to_lowercase()),
                };
                let what = if o.rush { "Rush order" } else { "Order" };
                ListRow::new((id, i), o.customer)
                    .leading(icon(Icon::Document))
                    .detail(format!("{what} {} {verb}", o.number))
                    .value(f.money(o.total, &Currency::EUR))
                    .sub_value(Formatted::from(format!(
                        "Due {}",
                        f.date(&due_date(o.due)).text
                    )))
            }))
            .into_any_element()
    }
}

/// A framed area: the bar on top, what it leaves below.
fn framed(bar: &Entity<SearchBar<Order>>, results: AnyElement, cx: &App) -> impl IntoElement {
    let t = tokens(cx);
    let role = t.color.role;
    div()
        .flex()
        .flex_col()
        .gap(t.metrics.gap)
        .p(t.metrics.padding)
        .rounded(veelume_kit::radius::PANEL)
        .border_1()
        .border_color(role.divider)
        .bg(role.layer)
        .child(bar.clone())
        .child(results)
}

impl Render for SearchPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let orders = Self::results("order", &self.orders, cx);
        let none = Self::results("none", &self.none, cx);
        let content = page_of(PageWidth::Fill, cx)
            .child(page_heading("Search"))
            .child(Self::section("A workshop's orders", cx))
            .child(framed(&self.orders, orders, cx))
            .child(Self::section("When the filters leave nothing", cx))
            .child(framed(&self.none, none, cx))
            .child(Self::section("Many filters in a narrow field", cx))
            .child(
                div()
                    .w(px(720.))
                    .child(framed(&self.many, div().into_any_element(), cx)),
            )
            .child(Self::section("While the orders load", cx))
            .child(framed(
                &self.loading,
                skeleton_list(2, true, true).into_any_element(),
                cx,
            ));
        SearchBar::scope(&self.orders, div().size_full().child(content))
    }
}

/// The page, kept across frames.
pub fn page_view(window: &mut Window, cx: &mut App) -> AnyElement {
    let page = window.use_keyed_state("gallery-search-page", cx, SearchPage::new);
    scroll_area("search-scroll").child(page).into_any_element()
}
