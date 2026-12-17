//! The crafting planner: what it takes to make an item from where the account stands.
//!
//! Pure and synchronous, so it is tested offline: the [`Catalog`] says how each item can be
//! made or bought, the [`Market`] what the trading post asks, [`Holdings`] what the account
//! has. [`plan`] values every item by its cheapest route, then walks the goal's tree:
//!
//! - an item's route is its cheapest in coin alone; failing that, the cheapest that also
//!   takes wallet currencies (fewest currencies outside [`Settings::preferred`] first);
//!   failing that, it is left to obtain;
//! - the goal itself, and any legendary inside it, is crafted even where a copy is for
//!   sale;
//! - stock is used before anything is bought or made (not for the goal itself);
//! - weekly-capped vendor offers the wallet can pay are used first where they beat the
//!   cheapest uncapped route, and the rest takes that route ([`Source::Split`]).
//!
//! Counts are whole: a route that makes 5 per run is run often enough to cover the need.

mod catalog;
pub(crate) mod load;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use gw2_api::Coin;
use gw2_api::endpoints::currencies::CurrencyId;
use gw2_api::endpoints::items::ItemId;

pub use catalog::{Cap, Catalog, How, Route, Skipped};
pub use load::Planned;

/// What the trading post asks: the unit price to buy each item now.
#[derive(Debug, Default, Clone)]
pub struct Market {
    pub prices: HashMap<ItemId, Coin>,
}

/// What the account has.
#[derive(Debug, Default, Clone)]
pub struct Holdings {
    pub items: HashMap<ItemId, u64>,
    pub wallet: HashMap<CurrencyId, u64>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Currencies a player spends without thinking twice (Karma, Spirit Shards): routes
    /// paid in them are preferred over routes paid in scarcer ones.
    pub preferred: Vec<CurrencyId>,
    /// How deep the tree goes; deeper parts are left to obtain.
    pub max_depth: usize,
    /// Items crafted inside a goal even when a copy is for sale: legendaries, since the
    /// goal is to make one and the armory unlock comes from crafting it.
    pub craft_always: HashSet<ItemId>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preferred: vec![CurrencyId(2), CurrencyId(23)],
            max_depth: 18,
            craft_always: HashSet::new(),
        }
    }
}

/// How a step gets its items.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// All from the account's stock.
    Stock,
    /// From the trading post at this unit price.
    Buy { unit: Coin },
    /// By running a route this often.
    Route { route: Route, runs: u64 },
    /// From several sources: capped offers first, the rest from the cheapest other one.
    Split { parts: Vec<Portion> },
    /// No known route: the player has to get these another way.
    Obtain,
}

/// One source of a [`Source::Split`] and the items it gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Portion {
    pub units: u64,
    pub source: Source,
}

/// One item in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub item: ItemId,
    pub needed: u64,
    pub from_stock: u64,
    pub source: Source,
    pub children: Vec<Step>,
}

/// The whole tree added up.
#[derive(Debug, Clone, PartialEq)]
pub struct Totals {
    /// Coin for the trading post and vendors.
    pub coin: Coin,
    pub currencies: HashMap<CurrencyId, u64>,
    /// What to buy on the trading post.
    pub buy: HashMap<ItemId, u64>,
    /// What has no known route.
    pub obtain: HashMap<ItemId, u64>,
    /// Weeks of weekly caps the plan waits for (the longest one).
    pub weeks: u64,
    /// Days of daily caps the plan waits for (the longest one).
    pub days: u64,
}

impl Default for Totals {
    fn default() -> Self {
        Self {
            coin: Coin::ZERO,
            currencies: HashMap::new(),
            buy: HashMap::new(),
            obtain: HashMap::new(),
            weeks: 0,
            days: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub root: Step,
    pub totals: Totals,
}

/// Plan `count` of `goal`.
pub fn plan(
    goal: &ItemId,
    count: u64,
    catalog: &Catalog,
    market: &Market,
    holdings: &Holdings,
    settings: &Settings,
) -> Plan {
    let mut planner = Planner {
        catalog,
        market,
        settings,
        values: HashMap::new(),
        stock: holdings.items.clone(),
        wallet: holdings.wallet.clone(),
        totals: Totals::default(),
    };
    let root = planner.step(goal, count, 0, &mut Vec::new());
    Plan {
        root,
        totals: planner.totals,
    }
}

/// The cost of one unit by an item's chosen route.
#[derive(Debug, Clone)]
struct Value {
    coin: f64,
    currencies: HashMap<CurrencyId, f64>,
    choice: Choice,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Choice {
    Buy,
    Route(usize),
    None,
}

/// Rounding guard for runs: 3 runs of a route making 1/3 must not become 4.
const EPSILON: f64 = 1e-9;

fn runs_for(units: u64, makes: f64) -> u64 {
    (units as f64 / makes - EPSILON).ceil().max(0.0) as u64
}

struct Planner<'a> {
    catalog: &'a Catalog,
    market: &'a Market,
    settings: &'a Settings,
    values: HashMap<ItemId, Value>,
    stock: HashMap<ItemId, u64>,
    wallet: HashMap<CurrencyId, u64>,
    totals: Totals,
}

impl Planner<'_> {
    /// The chosen route of `item` and its unit cost. An item met again inside its own tree
    /// has no value there, so a cycle (A from B, B from A) ends instead of recursing.
    fn value(&mut self, item: &ItemId, visiting: &mut HashSet<ItemId>) -> Option<Value> {
        if let Some(v) = self.values.get(item) {
            return (v.choice != Choice::None).then(|| v.clone());
        }
        if !visiting.insert(item.clone()) {
            return None;
        }
        let mut best_coin: Option<Value> = None;
        let mut best_mixed: Option<Value> = None;
        if let Some(price) = self.market.prices.get(item) {
            best_coin = Some(Value {
                coin: price.0 as f64,
                currencies: HashMap::new(),
                choice: Choice::Buy,
            });
        }
        for (index, route) in self.catalog.routes(item).iter().enumerate() {
            let Some((coin, currencies)) = self.route_unit(route, visiting) else {
                continue;
            };
            let candidate = Value {
                coin,
                currencies,
                choice: Choice::Route(index),
            };
            if candidate.currencies.is_empty() {
                if best_coin.as_ref().is_none_or(|b| candidate.coin < b.coin) {
                    best_coin = Some(candidate);
                }
            } else if best_mixed
                .as_ref()
                .is_none_or(|b| self.rank(&candidate) < self.rank(b))
            {
                best_mixed = Some(candidate);
            }
        }
        visiting.remove(item);
        let value = best_coin.or(best_mixed).unwrap_or(Value {
            coin: 0.0,
            currencies: HashMap::new(),
            choice: Choice::None,
        });
        self.values.insert(item.clone(), value.clone());
        (value.choice != Choice::None).then_some(value)
    }

    /// Unit cost of a route, its ingredients at their chosen routes; `None` when an
    /// ingredient has no value.
    fn route_unit(
        &mut self,
        route: &Route,
        visiting: &mut HashSet<ItemId>,
    ) -> Option<(f64, HashMap<CurrencyId, f64>)> {
        if route.makes <= 0.0 {
            return None;
        }
        let mut coin = route.coin.0 as f64;
        let mut currencies: HashMap<CurrencyId, f64> = HashMap::new();
        for (id, amount) in &route.currencies {
            *currencies.entry(id.clone()).or_default() += *amount as f64;
        }
        for (child, count) in &route.items {
            let v = self.value(child, visiting)?;
            coin += v.coin * f64::from(*count);
            for (id, amount) in v.currencies {
                *currencies.entry(id).or_default() += amount * f64::from(*count);
            }
        }
        coin /= route.makes;
        for amount in currencies.values_mut() {
            *amount /= route.makes;
        }
        Some((coin, currencies))
    }

    /// Mixed routes: fewest currencies outside the preferred ones, then least coin.
    fn rank(&self, v: &Value) -> (usize, f64) {
        let scarce = v
            .currencies
            .keys()
            .filter(|c| !self.settings.preferred.contains(c))
            .count();
        (scarce, v.coin)
    }

    fn step(&mut self, item: &ItemId, needed: u64, depth: usize, path: &mut Vec<ItemId>) -> Step {
        let from_stock = if depth == 0 {
            0
        } else {
            let held = self.stock.entry(item.clone()).or_default();
            let take = (*held).min(needed);
            *held -= take;
            take
        };
        let rest = needed - from_stock;
        let mut step = Step {
            item: item.clone(),
            needed,
            from_stock,
            source: Source::Stock,
            children: Vec::new(),
        };
        if rest == 0 {
            return step;
        }
        let deep = depth >= self.settings.max_depth || path.contains(item);
        if deep {
            step.source = Source::Obtain;
            *self.totals.obtain.entry(item.clone()).or_default() += rest;
            return step;
        }
        path.push(item.clone());
        let source = match (depth > 0).then(|| self.split(item, rest)).flatten() {
            Some(parts) => Source::Split { parts },
            None => self.choose(item, depth),
        };
        step.source = self.spend(item, rest, source, depth, path, &mut step.children);
        path.pop();
        step
    }

    /// The source for `rest` of `item` when no split applies.
    fn choose(&mut self, item: &ItemId, depth: usize) -> Source {
        let value = self.value(item, &mut HashSet::new());
        let choice = value.as_ref().map_or(Choice::None, |v| v.choice);
        let makes_it = matches!(choice, Choice::Route(_));
        let forced = depth == 0
            || !makes_it && (choice == Choice::None || self.settings.craft_always.contains(item));
        if forced && let Some(index) = self.cheapest_craft(item) {
            return Source::Route {
                route: self.catalog.routes(item)[index].clone(),
                runs: 0,
            };
        }
        match choice {
            Choice::Buy => Source::Buy {
                unit: self.market.prices[item],
            },
            Choice::Route(index) => Source::Route {
                route: self.catalog.routes(item)[index].clone(),
                runs: 0,
            },
            Choice::None => Source::Obtain,
        }
    }

    /// The craft or forge route whose ingredients cost least in coin; one whose ingredients
    /// cannot all be valued counts as dearest, but is still taken when nothing else exists.
    fn cheapest_craft(&mut self, item: &ItemId) -> Option<usize> {
        let routes = self.catalog.routes(item);
        let mut best: Option<(f64, usize)> = None;
        for (index, route) in routes.iter().enumerate() {
            if route.is_vendor() {
                continue;
            }
            let cost = self
                .route_unit(route, &mut HashSet::from([item.clone()]))
                .map_or(f64::INFINITY, |(coin, _)| coin);
            if best.is_none_or(|(b, _)| cost < b) {
                best = Some((cost, index));
            }
        }
        best.map(|(_, index)| index)
    }

    /// Weekly-capped offers the wallet can pay, cheapest first, where they beat the
    /// cheapest uncapped coin route; `None` when no capped offer is used.
    fn split(&mut self, item: &ItemId, units: u64) -> Option<Vec<Portion>> {
        let routes = self.catalog.routes(item).to_vec();
        let capped: Vec<&Route> = routes
            .iter()
            .filter(|r| matches!(r.cap, Some(Cap::Weekly(_))) && !r.is_conditional())
            .collect();
        if capped.is_empty() {
            return None;
        }
        // The fallback: the cheapest uncapped route paid in coin alone, or the trading post.
        let mut fallback: Option<(f64, Source)> = self
            .market
            .prices
            .get(item)
            .map(|p| (p.0 as f64, Source::Buy { unit: *p }));
        for route in routes.iter().filter(|r| r.cap.is_none() && !r.is_vendor()) {
            if let Some((coin, currencies)) =
                self.route_unit(route, &mut HashSet::from([item.clone()]))
                && currencies.is_empty()
                && fallback.as_ref().is_none_or(|(b, _)| coin < *b)
            {
                fallback = Some((
                    coin,
                    Source::Route {
                        route: route.clone(),
                        runs: 0,
                    },
                ));
            }
        }
        let (fallback_cost, fallback) = fallback?;
        let mut priced: Vec<(f64, bool, &Route)> = capped
            .into_iter()
            .filter_map(|r| {
                let (coin, currencies) = self.route_unit(r, &mut HashSet::from([item.clone()]))?;
                Some((coin, currencies.is_empty(), r))
            })
            .collect();
        priced.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut parts = Vec::new();
        let mut rest = units;
        for (coin, coin_only, route) in priced {
            if rest == 0 {
                break;
            }
            // A capped offer paid in coin alone is worth it only when it is cheaper; one
            // that takes currencies turns them into items the fallback would buy.
            if coin_only && coin >= fallback_cost {
                continue;
            }
            let Some(Cap::Weekly(cap)) = route.cap else {
                continue;
            };
            let affordable = route
                .currencies
                .iter()
                .map(|(id, per_run)| self.wallet.get(id).copied().unwrap_or(0) / per_run.max(&1))
                .min()
                .unwrap_or(u64::from(cap));
            let runs = u64::from(cap)
                .min(affordable)
                .min(runs_for(rest, route.makes));
            if runs == 0 {
                continue;
            }
            for (id, per_run) in &route.currencies {
                *self.wallet.entry(id.clone()).or_default() -= per_run * runs;
            }
            let units = ((runs as f64 * route.makes) as u64).min(rest);
            rest -= units;
            parts.push(Portion {
                units,
                source: Source::Route {
                    route: route.clone(),
                    runs: 0,
                },
            });
        }
        if parts.is_empty() {
            return None;
        }
        if rest > 0 {
            parts.push(Portion {
                units: rest,
                source: fallback,
            });
        }
        Some(parts)
    }

    /// Book `units` of `item` from `source`: totals, runs and the ingredients' steps.
    fn spend(
        &mut self,
        item: &ItemId,
        units: u64,
        source: Source,
        depth: usize,
        path: &mut Vec<ItemId>,
        children: &mut Vec<Step>,
    ) -> Source {
        match source {
            Source::Buy { unit } => {
                self.totals.coin = self.totals.coin + Coin(unit.0 * units as i64);
                *self.totals.buy.entry(item.clone()).or_default() += units;
                Source::Buy { unit }
            }
            Source::Route { route, .. } => {
                let runs = runs_for(units, route.makes);
                self.totals.coin = self.totals.coin + Coin(route.coin.0 * runs as i64);
                for (id, per_run) in &route.currencies {
                    *self.totals.currencies.entry(id.clone()).or_default() += per_run * runs;
                }
                match route.cap {
                    Some(Cap::Weekly(cap)) => {
                        self.totals.weeks =
                            self.totals.weeks.max(runs.div_ceil(u64::from(cap.max(1))))
                    }
                    Some(Cap::Daily(cap)) => {
                        self.totals.days =
                            self.totals.days.max(runs.div_ceil(u64::from(cap.max(1))))
                    }
                    None => {}
                }
                for (child, count) in &route.items {
                    children.push(self.step(child, runs * u64::from(*count), depth + 1, path));
                }
                Source::Route { route, runs }
            }
            Source::Split { parts } => Source::Split {
                parts: parts
                    .into_iter()
                    .map(|p| Portion {
                        units: p.units,
                        source: self.spend(item, p.units, p.source, depth, path, children),
                    })
                    .collect(),
            },
            Source::Obtain => {
                *self.totals.obtain.entry(item.clone()).or_default() += units;
                Source::Obtain
            }
            Source::Stock => Source::Stock,
        }
    }
}
