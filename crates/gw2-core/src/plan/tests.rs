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

/// Plan one of `item`, made rather than bought (as asking what making it takes).
fn run(item: u32, catalog: &Catalog, market: &Market, holdings: &Holdings) -> Plan {
    let settings = Settings {
        craft_always: [id(item)].into(),
        ..Settings::default()
    };
    plan(&[(id(item), 1)], catalog, market, holdings, &settings)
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
fn a_demand_is_bought_where_cheaper_unless_it_is_to_be_crafted() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    let market = market(&[(1, 1), (2, 500)]);
    let plan = run(1, &catalog, &market, &Holdings::default());
    assert!(matches!(
        plan.roots[0].source,
        Source::Route { runs: 1, .. }
    ));
    assert_eq!(plan.totals.coin, Coin(500));
    let plan = super::plan(
        &[(id(1), 1)],
        &catalog,
        &market,
        &Holdings::default(),
        &Settings::default(),
    );
    assert_eq!(plan.totals.buy, HashMap::from([(id(1), 1)]));
}

#[test]
fn a_legendary_inside_a_demand_is_crafted_too() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    let market = market(&[(2, 1), (3, 900)]);
    let settings = Settings {
        craft_always: [id(2)].into(),
        ..Settings::default()
    };
    let plan = plan(
        &[(id(1), 1)],
        &catalog,
        &market,
        &Holdings::default(),
        &settings,
    );
    assert_eq!(plan.totals.buy, HashMap::from([(id(3), 1)]));
}

#[test]
fn stock_is_used_first_but_not_for_a_demand_itself() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    let market = market(&[(2, 3)]);
    let holdings = Holdings {
        items: HashMap::from([(id(1), 1), (id(2), 4)]),
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    assert_eq!(plan.roots[0].from_stock, 0);
    assert_eq!(plan.roots[0].children[0].from_stock, 4);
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
        plan.roots[0].children[0].source,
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
    assert_eq!(plan.needs.len(), 1);
    assert_eq!(
        (&plan.needs[0].item, plan.needs[0].count, plan.needs[0].why),
        (&id(9), 3, Why::NoRoute)
    );
}

#[test]
fn a_cycle_ends() {
    // 2 from 3 and 3 from 2: neither has a value, both end as things to obtain.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    catalog.add(id(3), craft(1, &[(2, 1)]));
    let plan = run(1, &catalog, &Market::default(), &Holdings::default());
    assert!(plan.needs.iter().any(|n| n.why == Why::TooDeep));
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
    let Source::Split { parts } = &plan.roots[0].children[0].source else {
        panic!(
            "expected a split, got {:?}",
            plan.roots[0].children[0].source
        );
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
    // One attempt (the real one takes 6 Philosopher's Stones), and ten at once.
    static ONE_ATTEMPT: [gw2_mystic_forge::Ingredient; 2] = [
        gw2_mystic_forge::Ingredient { item: 2, count: 1 },
        gw2_mystic_forge::Ingredient { item: 3, count: 6 },
    ];
    static TEN_AT_ONCE: [gw2_mystic_forge::Ingredient; 2] = [
        gw2_mystic_forge::Ingredient { item: 2, count: 10 },
        gw2_mystic_forge::Ingredient { item: 3, count: 10 },
    ];
    let recipe = |id, attempts, ingredients| gw2_mystic_forge::Recipe {
        id,
        wiki: "Mystic Clover#recipe1",
        output: 1,
        yield_: gw2_mystic_forge::Yield::Random(attempts),
        ingredients,
    };
    let recipes = [
        recipe(101, 1, &ONE_ATTEMPT[..]),
        recipe(102, 10, &TEN_AT_ONCE[..]),
    ];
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
    let Source::Split { parts } = &plan.roots[0].children[0].source else {
        panic!(
            "expected a split, got {:?}",
            plan.roots[0].children[0].source
        );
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
        &[(id(1), 1)],
        &catalog,
        &market,
        &Holdings::default(),
        &settings,
    );
    assert_eq!(
        plan.roots[0].children[0].source,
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
    assert_eq!(plan.roots[0].children[0].children[0].from_stock, 10);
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
    assert_eq!(plan.roots[0].children[1].children[0].from_stock, 2);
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
fn what_was_got_for_the_plan_and_is_no_longer_needed_is_sold() {
    // An earlier plan got item 2 and 4 of item 5 for these demands; now only item 2 is needed.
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
    // Item 6 is the account's own, not got for this plan: not a leftover.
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
        id: u64::from(item) * 100 + units,
        item: id(item),
        units,
        unit: Coin(unit),
        created: 0,
    };
    let holdings = Holdings {
        orders: vec![order(2, 4, 14), order(2, 3, 16), order(7, 2, 50)],
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    assert_eq!(plan.roots[0].children[0].from_orders, 5);
    assert_eq!(plan.totals.coin, Coin::ZERO);
    assert_eq!(plan.totals.held, Coin(3 * 16 + 2 * 14));
    assert_eq!(
        plan.cancels,
        [Cancel {
            order: 702,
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

/// A recipe with its own id, so saved plans can tell recipes apart.
fn recipe(recipe_id: u32, items: &[(u32, u32)]) -> Route {
    Route {
        how: How::Craft {
            recipe: RecipeId(recipe_id),
            disciplines: Vec::new(),
            rating: 0,
        },
        ..craft(1, items)
    }
}

#[test]
fn a_pinned_way_is_taken_and_an_excluded_one_never() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), recipe(20, &[(3, 1)]));
    let market = market(&[(2, 10), (3, 50)]);
    let with = |settings: Settings| {
        plan(
            &[(id(1), 1)],
            &catalog,
            &market,
            &Holdings::default(),
            &settings,
        )
    };
    let plan = with(Settings::default());
    assert_eq!(plan.choices.get(&id(2)), Some(&Way::Buy));
    let plan = with(Settings {
        pins: HashMap::from([(id(2), Way::Recipe(20))]),
        ..Settings::default()
    });
    assert_eq!(plan.choices.get(&id(2)), Some(&Way::Recipe(20)));
    assert_eq!(plan.totals.coin, Coin(50));
    let plan = with(Settings {
        excluded: [(id(2), Way::Buy)].into(),
        ..Settings::default()
    });
    assert_eq!(plan.choices.get(&id(2)), Some(&Way::Recipe(20)));
}

fn rules() -> Rules {
    Rules {
        min_saving: Coin(50),
        min_share: 0.01,
        min_interval: 3600,
        tick_life: 1800,
    }
}

fn saved(item: u32, count: u64, state: SavedPlanState) -> SavedPlan {
    SavedPlan {
        id: i64::from(item),
        created: 0,
        demands: vec![(id(item), count)],
        state,
    }
}

#[test]
fn a_saved_plan_keeps_its_ways_until_a_switch_saves_enough_and_has_rested() {
    // 10 of item 2: bought at 100c, or crafted from item 3 at its price.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    catalog.add(id(2), recipe(20, &[(3, 1)]));
    let at = |item_3: i64, state: &SavedPlanState, now: i64| {
        let market = market(&[(2, 100), (3, item_3)]);
        replan(
            &[saved(1, 1, state.clone())],
            &catalog,
            &market,
            Account {
                holdings: &Holdings::default(),
                orders: &[],
            },
            &Settings::default(),
            &rules(),
            now,
        )
        .remove(0)
    };
    let first = at(95, &SavedPlanState::default(), 0);
    assert_eq!(first.state.routes.get(&id(2)), Some(&Way::Recipe(20)));
    assert_eq!(first.change, None);
    // Buying saves 10c: below the threshold, the plan keeps crafting.
    let noise = at(101, &first.state, 100);
    assert_eq!(noise.state.routes.get(&id(2)), Some(&Way::Recipe(20)));
    assert_eq!(noise.plan.totals.coin, Coin(1010));
    // Buying saves 200c: the plan switches and says so.
    let switched = at(120, &noise.state, 200);
    assert_eq!(switched.state.routes.get(&id(2)), Some(&Way::Buy));
    assert_eq!(
        switched.change,
        Some(Change {
            at: 200,
            switches: vec![Switch {
                item: id(2),
                from: Way::Recipe(20),
                to: Way::Buy
            }],
            saves: Coin(200),
            sold: Vec::new(),
        })
    );
    // Crafting is cheaper again, but the last switch was too recent.
    let soon = at(80, &switched.state, 1000);
    assert_eq!(soon.state.routes.get(&id(2)), Some(&Way::Buy));
    let later = at(80, &soon.state, 200 + 3600);
    assert_eq!(later.state.routes.get(&id(2)), Some(&Way::Recipe(20)));
}

#[test]
fn what_was_got_for_an_old_way_is_sold_after_a_switch() {
    // Item 2 is crafted from item 3; the player buys 10 of item 3 for it. Then item 2
    // gets cheap: the plan buys it, and sells the item 3 it no longer needs.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    catalog.add(id(2), recipe(20, &[(3, 1)]));
    let item_3 = book(&[(60, 1000)], &[(50, 1000)]);
    let run_at = |item_2: i64, held: u64, state: &SavedPlanState, now: i64| {
        let mut market = market(&[(2, item_2)]);
        market.books.insert(id(3), item_3.clone());
        let holdings = Holdings {
            items: HashMap::from([(id(3), held)]),
            ..Holdings::default()
        };
        replan(
            &[saved(1, 1, state.clone())],
            &catalog,
            &market,
            Account {
                holdings: &holdings,
                orders: &[],
            },
            &Settings::default(),
            &rules(),
            now,
        )
        .remove(0)
    };
    let first = run_at(1000, 0, &SavedPlanState::default(), 0);
    assert_eq!(first.plan.totals.buy, HashMap::from([(id(3), 10)]));
    assert_eq!(first.state.baseline.get(&id(3)), Some(&0));
    let after = run_at(10, 10, &first.state, 100);
    assert_eq!(after.state.routes.get(&id(2)), Some(&Way::Buy));
    let change = after.change.expect("a switch");
    assert_eq!(change.sold, [(id(3), 10)]);
    assert_eq!(
        after.plan.leftovers,
        [Leftover {
            item: id(3),
            units: 10,
            sell: Some(Sell {
                units: 10,
                at: Coin(50),
                coin: Coin(425)
            })
        }]
    );
}

#[test]
fn ticks_count_until_the_api_shows_them() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 5)]));
    let market = market(&[(2, 10)]);
    let state = SavedPlanState {
        ticks: vec![Tick {
            item: id(2),
            units: 5,
            at: 0,
            seen: 0,
        }],
        ..SavedPlanState::default()
    };
    let run_at = |held: u64, now: i64| {
        let holdings = Holdings {
            items: HashMap::from([(id(2), held)]),
            ..Holdings::default()
        };
        replan(
            &[saved(1, 1, state.clone())],
            &catalog,
            &market,
            Account {
                holdings: &holdings,
                orders: &[],
            },
            &Settings::default(),
            &rules(),
            now,
        )
        .remove(0)
    };
    let pending = run_at(0, 60);
    assert!(pending.plan.totals.buy.is_empty());
    assert_eq!(pending.state.ticks.len(), 1);
    // The API shows them: the tick goes, the stock covers the need.
    let shown = run_at(5, 120);
    assert!(shown.state.ticks.is_empty());
    assert!(shown.plan.totals.buy.is_empty());
    // Never shown: after its life the tick goes, and the plan buys them.
    let expired = run_at(0, 1800);
    assert!(expired.state.ticks.is_empty());
    assert_eq!(expired.plan.totals.buy, HashMap::from([(id(2), 5)]));
}

#[test]
fn saved_plans_share_stock_in_order_and_a_leftover_the_next_uses_is_not_sold() {
    // Plan 1 needs 5 of item 2 and holds 3 of item 5 got for it earlier; plan 4 needs 5 of
    // item 2 and 2 of item 5. The account holds 6 of item 2.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 5)]));
    catalog.add(id(4), craft(1, &[(2, 5), (5, 2)]));
    let mut market = market(&[(2, 10)]);
    market.books.insert(id(5), book(&[(30, 100)], &[(20, 100)]));
    let first = SavedPlanState {
        baseline: HashMap::from([(id(5), 0)]),
        ..SavedPlanState::default()
    };
    let holdings = Holdings {
        items: HashMap::from([(id(2), 6), (id(5), 3)]),
        ..Holdings::default()
    };
    let done = replan(
        &[saved(1, 1, first), saved(4, 1, SavedPlanState::default())],
        &catalog,
        &market,
        Account {
            holdings: &holdings,
            orders: &[],
        },
        &Settings::default(),
        &rules(),
        0,
    );
    assert!(done[0].plan.totals.buy.is_empty());
    assert_eq!(done[1].plan.totals.buy, HashMap::from([(id(2), 4)]));
    assert_eq!(done[1].plan.roots[0].children[1].from_stock, 2);
    assert_eq!(done[0].plan.leftovers.len(), 1);
    assert_eq!(done[0].plan.leftovers[0].units, 1);
    assert_eq!(done[0].plan.totals.sold, after_fees(Coin(20)));
}

#[test]
fn a_saved_plan_state_is_saved_as_text_and_read_back() {
    let state = SavedPlanState {
        pins: HashMap::from([(id(2), Way::Offer("Miyani#3".into()))]),
        excluded: [(id(3), Way::Buy)].into(),
        routes: HashMap::from([(id(2), Way::Forge(7)), (id(4), Way::Recipe(9))]),
        baseline: HashMap::from([(id(4), 12)]),
        ticks: vec![Tick {
            item: id(4),
            units: 3,
            at: 50,
            seen: 12,
        }],
        switched: Some(40),
        orders: vec![7, 9],
    };
    let text = state.to_json();
    assert_eq!(SavedPlanState::from_json(&text).unwrap(), state);
    assert_eq!(
        SavedPlanState::from_json("{}").unwrap(),
        SavedPlanState::default()
    );
}

#[test]
fn demands_share_one_week_of_a_capped_offer() {
    // Two demands need 3 clovers (item 2) each; the offer sells 4 a week for currency 7,
    // the rest is crafted at 30c.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 3)]));
    catalog.add(id(4), craft(1, &[(2, 3)]));
    catalog.add(id(2), vendor(0, &[(7, 10)], Some(Cap::Weekly(4))));
    catalog.add(id(2), craft(1, &[(3, 1)]));
    let market = market(&[(3, 30)]);
    let holdings = Holdings {
        wallet: HashMap::from([(CurrencyId(7), 1000)]),
        ..Holdings::default()
    };
    let plan = plan(
        &[(id(1), 1), (id(4), 1)],
        &catalog,
        &market,
        &holdings,
        &Settings::default(),
    );
    assert_eq!(plan.roots.len(), 2);
    assert_eq!(plan.totals.currencies, HashMap::from([(CurrencyId(7), 40)]));
    assert_eq!(plan.totals.coin, Coin(2 * 30));
    assert_eq!(plan.totals.weeks, 1);
}

#[test]
fn what_the_plan_cannot_get_is_a_need_with_its_sources() {
    // Item 2 is sold only by a vendor for item 3, which nothing gives.
    let offer = Route {
        items: vec![(id(3), 1)],
        ..vendor(0, &[], None)
    };
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 2)]));
    catalog.add(id(2), offer.clone());
    let plan = run(1, &catalog, &Market::default(), &Holdings::default());
    assert_eq!(
        plan.needs,
        [Need {
            item: id(2),
            count: 2,
            why: Why::Unreachable,
            sources: vec![offer]
        }]
    );
}

#[test]
fn currencies_beyond_the_wallet_are_short() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 1)]));
    catalog.add(id(2), vendor(0, &[(2, 500)], None));
    let holdings = Holdings {
        wallet: HashMap::from([(CurrencyId(2), 200)]),
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &Market::default(), &holdings);
    assert_eq!(plan.short, HashMap::from([(CurrencyId(2), 300)]));
}

#[test]
fn a_saved_plan_claims_the_orders_placed_for_it() {
    // Plans 1 and 4 both need item 2; plan 4 was saved at 100. Orders: one placed before
    // either plan existed (the player's own), two placed later for item 2, one for item 9
    // that no plan uses. Plan 1 comes first and claims both later ones.
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 3)]));
    catalog.add(id(4), craft(1, &[(2, 3)]));
    let market = Market {
        books: HashMap::from([(id(2), book(&[(20, 100)], &[(15, 100)]))]),
    };
    let order = |order_id, item, units, unit, created| OpenOrder {
        id: order_id,
        item: id(item),
        units,
        unit: Coin(unit),
        created,
    };
    let orders = [
        order(1, 2, 50, 16, -10),
        order(2, 2, 2, 15, 150),
        order(3, 2, 4, 16, 160),
        order(4, 9, 1, 16, 170),
    ];
    let plans = |first: SavedPlanState, second: SavedPlanState| {
        let mut later = saved(4, 1, second);
        later.created = 100;
        replan(
            &[saved(1, 1, first), later],
            &catalog,
            &market,
            Account {
                holdings: &Holdings::default(),
                orders: &orders,
            },
            &Settings::default(),
            &rules(),
            200,
        )
    };
    let done = plans(SavedPlanState::default(), SavedPlanState::default());
    assert_eq!(done[0].state.orders, [2, 3]);
    assert!(done[1].state.orders.is_empty());
    assert_eq!(done[0].plan.roots[0].children[0].from_orders, 3);
    // Plan 1 needs 3: the 16c order fills first and covers them (its fourth unit is a
    // leftover); the 15c one is not needed and is cancelled.
    assert_eq!(done[0].plan.cancels.len(), 1);
    assert_eq!(done[0].plan.cancels[0].order, 2);
    assert_eq!(done[1].plan.totals.buy, HashMap::from([(id(2), 3)]));

    // An order claimed by plan 4 stays plan 4's, though plan 1 comes first.
    let claimed = SavedPlanState {
        orders: vec![3],
        ..SavedPlanState::default()
    };
    let done = plans(SavedPlanState::default(), claimed);
    assert_eq!(done[0].state.orders, [2]);
    assert_eq!(done[1].state.orders, [3]);
    // Once an order is gone (filled or cancelled), no plan keeps it.
    assert!(!done.iter().any(|d| d.state.orders.contains(&1)));
}

#[test]
fn coin_beyond_the_wallet_is_short_too() {
    let mut catalog = Catalog::new();
    catalog.add(id(1), craft(1, &[(2, 10)]));
    let market = market(&[(2, 100)]);
    let holdings = Holdings {
        wallet: HashMap::from([(CurrencyId(1), 400)]),
        ..Holdings::default()
    };
    let plan = run(1, &catalog, &market, &holdings);
    assert_eq!(plan.short, HashMap::from([(CurrencyId(1), 600)]));
    assert!(plan.wallet.is_empty());
}
