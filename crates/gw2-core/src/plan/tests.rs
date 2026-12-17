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

fn market(prices: &[(u32, i64)]) -> Market {
    Market {
        prices: prices.iter().map(|&(i, p)| (id(i), Coin(p))).collect(),
    }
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
