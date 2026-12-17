use std::collections::HashMap;

use gw2_api::Coin;
use gw2_api::endpoints::currencies::CurrencyId;
use gw2_api::endpoints::items::ItemId;
use gw2_api::endpoints::recipes::RecipeId;

use super::*;

fn id(n: u32) -> ItemId {
    ItemId(n)
}

fn craft(makes: u32, items: &[(u32, u32)]) -> Route {
    Route {
        how: How::Craft {
            recipe: RecipeId(0),
            disciplines: Vec::new(),
            rating: 0,
        },
        makes: f64::from(makes),
        coin: Coin::ZERO,
        items: items.iter().map(|&(i, n)| (id(i), n)).collect(),
        currencies: Vec::new(),
        cap: None,
    }
}

fn vendor(coin: i64, currencies: &[(u32, u64)], cap: Option<Cap>) -> Route {
    Route {
        how: How::Vendor {
            offer: "Vendor#1".into(),
            vendors: vec!["Vendor".into()],
            requirements: Vec::new(),
        },
        makes: 1.0,
        coin: Coin(coin),
        items: Vec::new(),
        currencies: currencies
            .iter()
            .map(|&(c, n)| (CurrencyId(c), n))
            .collect(),
        cap,
    }
}

/// Any number of each item for sale at one price.
fn market(prices: &[(u32, i64)]) -> Market {
    Market {
        books: prices
            .iter()
            .map(|&(i, p)| (id(i), Book::flat(Coin(p))))
            .collect(),
    }
}

/// An order book: sell listings and buy orders as (unit price, quantity).
fn book(sells: &[(i64, u64)], buys: &[(i64, u64)]) -> Book {
    let levels = |l: &[(i64, u64)]| {
        l.iter()
            .map(|&(unit, quantity)| Level {
                unit: Coin(unit),
                quantity,
            })
            .collect()
    };
    Book::new(levels(sells), levels(buys))
}

fn run(goal: u32, catalog: &Catalog, market: &Market, holdings: &Holdings) -> Plan {
    plan(
        &id(goal),
        1,
        catalog,
        market,
        holdings,
        &Settings::default(),
    )
}

#[test]
fn ingredients_take_their_cheapest_route() {
    // 1 from 2×2 + 1×3; 2 crafts from 5×4 (20c) but sells for 30c; 3 only sells.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 2), (3, 1)]));
    catalog.add(id(2), craft(1, &[(4, 5)]));
    let market = market(&[(2, 30), (3, 7), (4, 4)]);
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(plan.totals.coin, Coin(2 * 20 + 7));
    assert_eq!(plan.totals.buy, HashMap::from([(id(4), 10), (id(3), 1)]));
}

#[test]
fn the_goal_is_crafted_even_when_for_sale() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    let market = market(&[(1, 1), (2, 500)]);
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert!(matches!(plan.root.source, Source::Route { runs: 1, .. }));
    assert_eq!(plan.totals.coin, Coin(500));
}

#[test]
fn a_legendary_inside_the_goal_is_crafted_too() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    let market = market(&[(2, 1), (3, 900)]);
    let settings = Settings {
        craft_always: [id(2)].into(),
        ..Settings::default()
    };
    let plan = plan(
        &id(1),
        1,
        &catalog,
        &market,
        &Holdings::default(),
        &settings,
    );
    assert_eq!(plan.totals.buy, HashMap::from([(id(3), 1)]));
}

#[test]
fn stock_is_used_first_but_not_for_the_goal() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    let market = market(&[(2, 3)]);
    let holdings = Holdings {
        items: HashMap::from([(id(1), 1), (id(2), 4)]),
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    assert_eq!(plan.root.from_stock, 0);
    assert_eq!(plan.root.children[0].from_stock, 4);
    assert_eq!(plan.totals.buy, HashMap::from([(id(2), 6)]));
}

#[test]
fn runs_round_up_to_cover_the_need() {
    // 7 of item 2 from a recipe making 5: two runs.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 7)]));
    catalog.add(id(2), craft(5, &[(3, 1)]));
    let market = market(&[(3, 10)]);
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert!(matches!(
        plan.root.children[0].source,
        Source::Route { runs: 2, .. }
    ));
    assert_eq!(plan.totals.buy, HashMap::from([(id(3), 2)]));
}

#[test]
fn coin_routes_win_over_currency_routes_and_unknowns_are_obtained() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1), (3, 1)]));
    catalog.add(id(2), vendor(100, &[], None));
    catalog.add(id(2), vendor(0, &[(2, 500)], None));
    catalog.add(id(3), vendor(0, &[(2, 500)], None));
    let plan = run(1, &catalog, &Market::default(), &Holdings::default());
    assert_eq!(plan.totals.coin, Coin(100));
    assert_eq!(
        plan.totals.currencies,
        HashMap::from([(CurrencyId(2), 500)])
    );

    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(9, 3)]));
    let plan = run(1, &catalog, &Market::default(), &Holdings::default());
    assert_eq!(plan.totals.obtain, HashMap::from([(id(9), 3)]));
}

#[test]
fn a_cycle_ends() {
    // 2 from 3 and 3 from 2: neither has a value, both end as things to obtain.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    catalog.add(id(3), craft(1, &[(2, 1)]));
    let plan = run(1, &catalog, &Market::default(), &Holdings::default());
    assert!(!plan.totals.obtain.is_empty());
}

#[test]
fn weekly_capped_offers_cover_what_the_wallet_pays_the_rest_is_forged() {
    // 10 clovers: a weekly offer of 4 for 50 of currency 7 each (wallet: 150, so 3), the
    // rest from a recipe at 30c a clover.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    catalog.add(id(2), vendor(0, &[(7, 50)], Some(Cap::Weekly(4))));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    let market = market(&[(3, 30)]);
    let holdings = Holdings {
        wallet: HashMap::from([(CurrencyId(7), 150)]),
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    let Source::Split { parts } = &plan.root.children[0].source else {
        panic!("expected a split, got {:?}", plan.root.children[0].source);
    };
    assert_eq!(parts.iter().map(|p| p.units).collect::<Vec<_>>(), [3, 7]);
    assert_eq!(
        plan.totals.currencies,
        HashMap::from([(CurrencyId(7), 150)])
    );
    assert_eq!(plan.totals.coin, Coin(7 * 30));
    assert_eq!(plan.totals.weeks, 1);
}

#[test]
fn a_dearer_capped_coin_offer_is_not_used() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 2)]));
    catalog.add(id(2), vendor(80, &[], Some(Cap::Weekly(5))));
    let market = market(&[(2, 50)]);
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(plan.totals.coin, Coin(100));
    assert_eq!(plan.totals.weeks, 0);
}

#[test]
fn the_catalog_merges_offers_and_counts_what_it_cannot_use() {
    // Two vendors sell the same offer (one states its cap); one offer is historical; one
    // costs an unknown name; "Ectoplasm" is the item page "Glob of Ectoplasm".
    let dataset: gw2_wiki_data::Dataset = serde_json::from_value(serde_json::json!({
        "format": gw2_wiki_data::FORMAT_VERSION,
        "source": {"url": "", "license": "", "fetched": "", "game_build": 1},
        "items": {"Mystic Clover": [19675], "Glob of Ectoplasm": [19721]},
        "offers": [
            {"wiki": "A#1", "item": "Mystic Clover", "quantity": 1, "vendors": ["A"], "locations": [],
             "historical": false, "weekly_cap": 4, "daily_cap": null, "requirements": [],
             "costs": [{"amount": 35, "payment": {"kind": "Currency", "id": 23, "name": "Spirit Shard"}},
                       {"amount": 1, "payment": {"kind": "Item", "name": "Ectoplasm"}}]},
            {"wiki": "B#1", "item": "Mystic Clover", "quantity": 1, "vendors": ["B"], "locations": [],
             "historical": false, "weekly_cap": null, "daily_cap": null, "requirements": [],
             "costs": [{"amount": 1, "payment": {"kind": "Item", "name": "Ectoplasm"}},
                       {"amount": 35, "payment": {"kind": "Currency", "id": 23, "name": "Spirit Shard"}}]},
            {"wiki": "C#1", "item": "Mystic Clover", "quantity": 1, "vendors": ["C"], "locations": [],
             "historical": true, "weekly_cap": null, "daily_cap": null, "requirements": [],
             "costs": [{"amount": 1, "payment": {"kind": "Coin"}}]},
            {"wiki": "D#1", "item": "Mystic Clover", "quantity": 1, "vendors": ["D"], "locations": [],
             "historical": false, "weekly_cap": null, "daily_cap": null, "requirements": [],
             "costs": [{"amount": 3, "payment": {"kind": "Unresolved", "name": "Shiny Pebble"}}]}
        ],
        "containers": [], "drop_tables": [], "objects": [], "track_rewards": [], "achievement_rewards": []
    }))
    .unwrap();
    let mut catalog = Catalog::new();
    catalog.add_offers(&dataset);
    let routes = catalog.routes(&id(19675));
    assert_eq!(routes.len(), 1);
    let How::Vendor { vendors, .. } = &routes[0].how else {
        panic!("a vendor route");
    };
    assert_eq!(vendors, &["A", "B"]);
    assert_eq!(routes[0].cap, Some(Cap::Weekly(4)));
    assert_eq!(routes[0].items, [(id(19721), 1)]);
    assert_eq!(routes[0].currencies, [(CurrencyId(23), 35)]);
    assert_eq!(catalog.skipped.historical_offers, 1);
    assert_eq!(
        catalog.skipped.unresolved_offers.get("Shiny Pebble"),
        Some(&1)
    );
}

#[test]
fn a_random_forge_recipe_counts_only_with_a_published_average() {
    static ONE_EACH: [gw2_mystic_forge::Ingredient; 2] = [
        gw2_mystic_forge::Ingredient { item: 2, count: 1 },
        gw2_mystic_forge::Ingredient { item: 3, count: 1 },
    ];
    static TEN_EACH: [gw2_mystic_forge::Ingredient; 1] =
        [gw2_mystic_forge::Ingredient { item: 2, count: 10 }];
    let recipe = |id, ingredients| gw2_mystic_forge::Recipe {
        id,
        wiki: "Mystic Clover#recipe1",
        output: 1,
        yield_: gw2_mystic_forge::Yield::Random(1),
        ingredients,
    };
    let recipes = [recipe(101, &ONE_EACH[..]), recipe(102, &TEN_EACH[..])];
    let mut catalog = Catalog::new();
    catalog.add_forge(&recipes, &HashMap::from([(1, 0.31)]));
    assert_eq!(catalog.routes(&id(1)).len(), 1);
    assert_eq!(catalog.routes(&id(1))[0].makes, 0.31);
    assert_eq!(catalog.skipped.random_forge, 1);
}

#[test]
fn reachable_follows_every_route() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(1), craft(1, &[(3, 1)]));
    catalog.add(id(3), craft(1, &[(4, 1), (1, 1)]));
    assert_eq!(
        catalog.reachable(&id(1)),
        [id(1), id(2), id(3), id(4)].into()
    );
}

#[test]
fn a_book_prices_many_units_by_its_depth() {
    let b = book(&[(20, 100), (10, 5), (12, 5)], &[(8, 3), (6, 10)]);
    let fill = b.take(0, 8, f64::INFINITY);
    assert_eq!((fill.units, fill.coin, fill.last), (8, Coin(86), Coin(12)));
    // After 5 are taken, the next 3 come from the second listing.
    assert_eq!(b.take(5, 3, f64::INFINITY).coin, Coin(36));
    // Nothing over the limit: 10 units, the 20c listing stays.
    let fill = b.take(0, 20, 15.0);
    assert_eq!((fill.units, fill.coin), (10, Coin(110)));
    // 20 units at most 15c each: 10 listed, 10 from the other route at 15c.
    assert_eq!(b.average(20, 15.0), Some(13.0));
    assert_eq!(b.order_price(), Some(Coin(9)));
    assert_eq!(book(&[(10, 1)], &[(10, 1)]).order_price(), Some(Coin(10)));
}

#[test]
fn buying_stops_where_the_listings_cost_more_than_crafting() {
    // 30 of item 2: 20 listed at 10c and 12c, then 20c; crafting one costs 15c.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 30)]));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    let mut market = market(&[(3, 15)]);
    market
        .books
        .insert(id(2), book(&[(10, 10), (12, 10), (20, 100)], &[]));
    let plan = run(1, &catalog, &market, &Holdings::default());
    let Source::Split { parts } = &plan.root.children[0].source else {
        panic!("expected a split, got {:?}", plan.root.children[0].source);
    };
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].units, 20);
    assert_eq!(
        parts[0].source,
        Source::Buy {
            coin: Coin(220),
            last: Coin(12)
        }
    );
    assert!(matches!(parts[1].source, Source::Route { runs: 10, .. }));
    assert_eq!(plan.totals.coin, Coin(220 + 150));
    assert_eq!(plan.totals.buy, HashMap::from([(id(2), 20), (id(3), 10)]));
}

#[test]
fn listings_bought_in_one_branch_are_gone_for_the_next() {
    // Two parts take 3 of item 9 each; 4 are listed at 10c, then 30c; crafting is 20c.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1), (3, 1)]));
    catalog.add(id(2), craft(1, &[(9, 3)]));
    catalog.add(id(3), craft(1, &[(9, 3)]));
    catalog.add(id(9), craft(1, &[(8, 1)]));
    let mut market = market(&[(8, 20)]);
    market.books.insert(id(9), book(&[(10, 4), (30, 100)], &[]));
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(plan.totals.coin, Coin(4 * 10 + 2 * 20));
    assert_eq!(plan.totals.buy, HashMap::from([(id(9), 4), (id(8), 2)]));
}

#[test]
fn rounds_buy_the_part_when_its_ingredient_runs_dear() {
    // Item 2 sells at 100c, or is crafted from item 3. One item 3 is listed at 10c, the
    // rest at 1000c: valued at its first listing, crafting looks cheap, but 10 of them
    // cost 9010c. The second round values item 3 at that and buys item 2 instead.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    let mut market = market(&[(2, 100)]);
    market
        .books
        .insert(id(3), book(&[(10, 1), (1000, 100)], &[]));
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(plan.totals.coin, Coin(1000));
    assert_eq!(plan.totals.buy, HashMap::from([(id(2), 10)]));
}

#[test]
fn listings_that_run_out_become_a_buy_order() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 5)]));
    let market = Market {
        books: HashMap::from([(id(2), book(&[(10, 3)], &[]))]),
    };
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(plan.totals.buy, HashMap::from([(id(2), 3)]));
    assert_eq!(plan.totals.orders, HashMap::from([(id(2), 2)]));
    assert_eq!(plan.totals.coin, Coin(50));
}

#[test]
fn patient_buying_places_orders_over_the_highest() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 5)]));
    let market = Market {
        books: HashMap::from([(id(2), book(&[(20, 100)], &[(15, 50)]))]),
    };
    let settings = Settings {
        buying: Buying::Patient,
        ..Settings::default()
    };
    let plan = plan(
        &id(1),
        1,
        &catalog,
        &market,
        &Holdings::default(),
        &settings,
    );
    assert_eq!(
        plan.root.children[0].source,
        Source::Order { unit: Coin(16) }
    );
    assert_eq!(plan.totals.orders, HashMap::from([(id(2), 5)]));
    assert!(plan.totals.buy.is_empty());
    assert_eq!(plan.totals.coin, Coin(80));
}

#[test]
fn held_items_count_at_what_they_would_sell_for() {
    // Item 2 sells for 100c, or is crafted from 10 of item 3, which the account holds.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), craft(1, &[(3, 10)]));
    let holdings = Holdings {
        items: HashMap::from([(id(3), 10)]),
        ..Holdings::default()
    };
    let with_orders_at = |unit| {
        let mut market = market(&[(2, 100)]);
        market
            .books
            .insert(id(3), book(&[(unit + 10, 1000)], &[(unit, 1000)]));
        run(1, &catalog, &market, &holdings)
    };
    // Sold, 10 of item 3 bring 10 × 42c after fees: buying item 2 is cheaper.
    let plan = with_orders_at(50);
    assert_eq!(plan.totals.buy, HashMap::from([(id(2), 1)]));
    assert_eq!(plan.totals.held, Coin::ZERO);
    // Sold, they bring 10 × 4c: crafting from them is cheaper.
    let plan = with_orders_at(5);
    assert!(plan.totals.buy.is_empty());
    assert_eq!(plan.root.children[0].children[0].from_stock, 10);
    assert_eq!(plan.totals.held, Coin(40));
    assert_eq!(plan.totals.cost(), Coin(40));
}

#[test]
fn what_a_run_makes_beyond_its_step_serves_the_next() {
    // Item 9 crafts 5 at a time; two parts need 3 and 2 of it: one run covers both.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1), (3, 1)]));
    catalog.add(id(2), craft(1, &[(9, 3)]));
    catalog.add(id(3), craft(1, &[(9, 2)]));
    catalog.add(id(9), craft(5, &[(8, 1)]));
    let market = market(&[(8, 10)]);
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(plan.totals.buy, HashMap::from([(id(8), 1)]));
    assert_eq!(plan.root.children[1].children[0].from_stock, 2);
    assert!(plan.leftovers.is_empty());

    // Needing 3 and 1, one is left over; nobody buys it.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1), (3, 1)]));
    catalog.add(id(2), craft(1, &[(9, 3)]));
    catalog.add(id(3), craft(1, &[(9, 1)]));
    catalog.add(id(9), craft(5, &[(8, 1)]));
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert_eq!(
        plan.leftovers,
        [Leftover {
            item: id(9),
            units: 1,
            sell: None
        }]
    );
}

#[test]
fn what_the_goal_got_and_no_longer_needs_is_sold() {
    // An earlier plan got item 2 and 4 of item 5; this one needs only item 2.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    let mut market = market(&[(2, 100)]);
    market.books.insert(id(5), book(&[(40, 10)], &[(30, 10)]));
    let holdings = Holdings {
        items: HashMap::from([(id(2), 1), (id(5), 4), (id(6), 9)]),
        reserved: HashMap::from([(id(2), 1), (id(5), 4)]),
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    // Item 6 is the account's own, not the goal's: not a leftover.
    assert_eq!(
        plan.leftovers,
        [Leftover {
            item: id(5),
            units: 4,
            sell: Some(Sell {
                units: 4,
                at: Coin(30),
                coin: Coin(102)
            })
        }]
    );
    assert_eq!(plan.totals.sold, Coin(102));
}

#[test]
fn open_orders_are_used_first_and_unneeded_ones_cancelled() {
    // 5 of item 2 needed; orders for 3 at 16c and 4 at 14c; one for item 7 is not needed.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 5)]));
    let market = Market {
        books: HashMap::from([(id(2), book(&[(20, 100)], &[(15, 50)]))]),
    };
    let order = |item, units, unit| OpenOrder {
        item: id(item),
        units,
        unit: Coin(unit),
    };
    let holdings = Holdings {
        orders: vec![order(2, 4, 14), order(2, 3, 16), order(7, 2, 50)],
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    assert_eq!(plan.root.children[0].from_orders, 5);
    assert_eq!(plan.totals.coin, Coin::ZERO);
    assert_eq!(plan.totals.held, Coin(3 * 16 + 2 * 14));
    assert_eq!(
        plan.cancels,
        [Cancel {
            item: id(7),
            units: 2,
            unit: Coin(50)
        }]
    );
    // The 14c order is needed in part: its other 2 arrive and are sold.
    assert_eq!(plan.leftovers.len(), 1);
    assert_eq!((plan.leftovers[0].item.0, plan.leftovers[0].units), (2, 2));
}

#[test]
fn fees_take_fifteen_percent_against_the_seller() {
    assert_eq!(after_fees(Coin(100)), Coin(85));
    assert_eq!(after_fees(Coin(50)), Coin(42));
    assert_eq!(after_fees(Coin(1)), Coin(0));
}
