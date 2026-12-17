//! The crafting planner: what a list of items costs at least, from where the account
//! stands. It is one solver for goals, not the goal: a goal (or several, as one shopping
//! list) hands it demands, and it answers with buy, craft, sell and cancel work, and with
//! the [`Need`]s it cannot buy or make, for other solvers.
//!
//! Pure and synchronous, so it is tested offline: the [`Catalog`] says how each item can be
//! made or bought, the [`Market`] what the trading post asks, [`Holdings`] what the account
//! has. [`plan`] values every item by its cheapest route, then walks each demand's tree,
//! the demands sharing stock, the wallet, weekly caps and what runs make:
//!
//! - an item's route is its cheapest in coin alone; failing that, the cheapest that also
//!   takes wallet currencies (fewest currencies outside [`Settings::preferred`] first);
//!   failing that, it is a [`Need`];
//! - legendaries ([`Settings::craft_always`]) are crafted even where a copy is for sale;
//! - what is already there is used before anything is bought or made (not for a demand
//!   itself: whoever demands it asks for what is still missing): surplus of the plan's own
//!   runs, stock, open orders for it; held items count at what they would sell for, so a
//!   plan may buy a part rather than use up valuable stock ([`held`]);
//! - weekly-capped vendor offers the wallet can pay are used first where they beat the
//!   cheapest uncapped route, as many runs as the week has left across the whole plan, and
//!   the rest takes that route ([`Source::Split`]);
//! - trading post buys walk the order book ([`Book`]): units are bought while the next
//!   listing costs no more than the cheapest other route paid in coin, and the rest takes
//!   that route. With [`Buying::Patient`] they are buy orders over the highest one instead.
//!
//! Whether buying or crafting an item is cheaper depends on how many the whole tree needs,
//! which is only known after planning it. So the plan runs in rounds: each values an item
//! by the average cost of buying what the round before needed of it, until the needs stay
//! the same (at most [`ROUNDS`]); the cheapest round is the plan.
//!
//! Counts are whole: a route that makes 5 per run is run often enough to cover the need,
//! and what it makes beyond that serves the next step needing the item, or is a leftover.
//! Leftovers and open orders the plan no longer needs become sell and cancel steps.

mod book;
mod catalog;
mod held;
pub(crate) mod load;
mod saved;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use gw2_api::Coin;
use gw2_api::endpoints::currencies::CurrencyId;
use gw2_api::endpoints::items::ItemId;

pub use book::{Book, Fill, Level};
pub use catalog::{Cap, Catalog, How, Route, Skipped, Way};
pub use held::{Cancel, Leftover, OpenOrder, Sell, after_fees};
pub use load::{Planned, SavedPlanned, SavedPlans};
pub use saved::{
    Account, Change, Replanned, Rules, SavedPlan, SavedPlanState, Switch, Tick, demands_from_json,
    demands_to_json, replan,
};

/// The trading post: an order book for each item that has one.
#[derive(Debug, Default, Clone)]
pub struct Market {
    pub books: HashMap<ItemId, Book>,
}

/// How trading post items are bought.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Buying {
    /// From the listings, now, at what they ask.
    #[default]
    Instant,
    /// With buy orders one copper over the highest: cheaper, but they fill over time.
    Patient,
}

/// Rounds a plan takes at most to settle how many of each item it needs.
pub const ROUNDS: usize = 5;

/// What the account has.
#[derive(Debug, Default, Clone)]
pub struct Holdings {
    pub items: HashMap<ItemId, u64>,
    pub wallet: HashMap<CurrencyId, u64>,
    /// Of `items`, what the account got for these demands under an earlier plan: what the
    /// plan no longer needs of it is a leftover to sell.
    pub reserved: HashMap<ItemId, u64>,
    /// Buy orders placed for these demands that have not filled yet.
    pub orders: Vec<OpenOrder>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Currencies a player spends without thinking twice (Karma, Spirit Shards): routes
    /// paid in them are preferred over routes paid in scarcer ones.
    pub preferred: Vec<CurrencyId>,
    /// How deep the tree goes; deeper parts are left to obtain.
    pub max_depth: usize,
    /// Items crafted even when a copy is for sale: legendaries, since the point is to make
    /// one and the armory unlock comes from crafting it.
    pub craft_always: HashSet<ItemId>,
    pub buying: Buying,
    /// Ways the player chose for items: always taken where possible, and capped offers
    /// stay out of them.
    pub pins: HashMap<ItemId, Way>,
    /// Ways a saved plan took before: taken again where possible, so a re-plan can weigh
    /// keeping them against switching.
    pub keep: HashMap<ItemId, Way>,
    /// Ways the player ruled out for items.
    pub excluded: HashSet<(ItemId, Way)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preferred: vec![CurrencyId(2), CurrencyId(23)],
            max_depth: 18,
            craft_always: HashSet::new(),
            buying: Buying::Instant,
            pins: HashMap::new(),
            keep: HashMap::new(),
            excluded: HashSet::new(),
        }
    }
}

/// How a step gets its items.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// All from the account's stock.
    Stock,
    /// From the trading post's listings now: `coin` in all, the dearest unit at `last`.
    Buy { coin: Coin, last: Coin },
    /// With a buy order at this unit price: in patient buying, or for what the listings
    /// cannot fill now.
    Order { unit: Coin },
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
    /// From stock, or left over from a run elsewhere in the plan.
    pub from_stock: u64,
    /// From buy orders already placed for it.
    pub from_orders: u64,
    pub source: Source,
    pub children: Vec<Step>,
}

/// The whole tree added up.
#[derive(Debug, Clone, PartialEq)]
pub struct Totals {
    /// Coin for the trading post and vendors.
    pub coin: Coin,
    pub currencies: HashMap<CurrencyId, u64>,
    /// What to buy from the trading post's listings now.
    pub buy: HashMap<ItemId, u64>,
    /// What to place buy orders for (their coin is in `coin`).
    pub orders: HashMap<ItemId, u64>,
    /// Weeks of weekly caps the plan waits for (the longest one).
    pub weeks: u64,
    /// Days of daily caps the plan waits for (the longest one).
    pub days: u64,
    /// What the held items the plan uses would sell for, and what its open orders cost.
    pub held: Coin,
    /// What selling the leftovers brings.
    pub sold: Coin,
}

impl Totals {
    /// What the plan costs in all: coin to spend, plus what the held items it uses are
    /// worth, less what its leftovers sell for.
    pub fn cost(&self) -> Coin {
        Coin(self.coin.0 + self.held.0 - self.sold.0)
    }
}

impl Default for Totals {
    fn default() -> Self {
        Self {
            coin: Coin::ZERO,
            currencies: HashMap::new(),
            buy: HashMap::new(),
            orders: HashMap::new(),
            weeks: 0,
            days: 0,
            held: Coin::ZERO,
            sold: Coin::ZERO,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// One tree for each demand, in their order.
    pub roots: Vec<Step>,
    pub totals: Totals,
    /// Sell steps for what the plan leaves over, by item.
    pub leftovers: Vec<Leftover>,
    /// Open orders the plan needs none of.
    pub cancels: Vec<Cancel>,
    /// The way taken for each item in the tree (the main one where a step splits).
    pub choices: HashMap<ItemId, Way>,
    /// What the plan cannot buy or make: for other solvers (achievements, reward tracks,
    /// drops) or the player.
    pub needs: Vec<Need>,
    /// Wallet currencies the plan spends beyond what the wallet holds; coin is currency 1.
    pub short: HashMap<CurrencyId, u64>,
    /// Stock the plan leaves, with what its runs made beyond its needs: what the next
    /// saved plan may use.
    pub remaining: HashMap<ItemId, u64>,
    /// The wallet after what the plan spends.
    pub wallet: HashMap<CurrencyId, u64>,
}

/// An item the plan cannot buy or make.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub item: ItemId,
    pub count: u64,
    pub why: Why,
    /// Every route the catalog knows to it, including those the plan could not use.
    pub sources: Vec<Route>,
}

/// Why a [`Need`] is not bought or made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// No source the catalog knows gives it, and it is not for sale.
    NoRoute,
    /// Its routes take something the plan cannot get.
    Unreachable,
    /// It sits deeper than [`Settings::max_depth`], or inside its own tree.
    TooDeep,
}

/// Plan `demands`: these items, this many of each, as one shopping list.
pub fn plan(
    demands: &[(ItemId, u64)],
    catalog: &Catalog,
    market: &Market,
    holdings: &Holdings,
    settings: &Settings,
) -> Plan {
    let mut demand = HashMap::new();
    let mut best: Option<Plan> = None;
    for _ in 0..ROUNDS {
        let mut planner = Planner {
            catalog,
            market,
            settings,
            demand: &demand,
            holdings,
            values: HashMap::new(),
            stock: holdings.items.clone(),
            made: HashMap::new(),
            orders: held::group(&holdings.orders),
            wallet: holdings.wallet.clone(),
            taken: HashMap::new(),
            needs: HashMap::new(),
            choices: HashMap::new(),
            capped: HashMap::new(),
            missing: BTreeMap::new(),
            totals: Totals::default(),
        };
        let roots: Vec<Step> = demands
            .iter()
            .map(|(item, count)| planner.step(item, *count, 0, &mut Vec::new()))
            .collect();
        let (leftovers, cancels) = planner.settle();
        let wanted = std::mem::take(&mut planner.needs);
        let mut remaining = planner.stock;
        for (item, made) in planner.made {
            *remaining.entry(item).or_default() += made;
        }
        remaining.retain(|_, n| *n > 0);
        let needs = planner
            .missing
            .iter()
            .map(|(item, (count, why))| Need {
                item: ItemId(*item),
                count: *count,
                why: *why,
                sources: catalog.routes(&ItemId(*item)).to_vec(),
            })
            .collect();
        // What the plan spends, coin as the wallet's currency 1; what it leaves is the
        // next saved plan's wallet.
        let mut spent = planner.totals.currencies.clone();
        *spent.entry(CurrencyId(1)).or_default() += planner.totals.coin.0.max(0) as u64;
        let mut short = HashMap::new();
        let mut wallet = holdings.wallet.clone();
        for (currency, spent) in &spent {
            let held = wallet.entry(currency.clone()).or_default();
            if *spent > *held {
                short.insert(currency.clone(), spent - *held);
            }
            *held = held.saturating_sub(*spent);
        }
        wallet.retain(|_, n| *n > 0);
        let round = Plan {
            roots,
            needs,
            short,
            totals: planner.totals,
            leftovers,
            cancels,
            choices: planner.choices,
            remaining,
            wallet,
        };
        if best
            .as_ref()
            .is_none_or(|b| round.totals.cost() < b.totals.cost())
        {
            best = Some(round);
        }
        // An item this round no longer needs keeps the demand it had: forgetting it would
        // make it look cheap again, and the rounds would swing between two plans.
        let mut next = demand.clone();
        next.extend(wanted);
        if next == demand {
            break;
        }
        demand = next;
    }
    best.expect("a plan runs at least one round")
}

/// The cost of one unit by an item's chosen route.
#[derive(Debug, Clone)]
struct Value {
    coin: f64,
    currencies: HashMap<CurrencyId, f64>,
    choice: Choice,
    /// Buying it from the trading post: the average unit cost of what the round needs.
    buy: Option<f64>,
    /// The cheapest uncapped, unconditional route paid in coin alone, and its unit cost:
    /// where buying stops once the listings cost more.
    alt: Option<(usize, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Choice {
    Buy,
    Route(usize),
    /// What the round needs is held or on order; there is no route for more.
    Held,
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
    /// What the round before needed of each item, stock included; empty in the first.
    demand: &'a HashMap<ItemId, u64>,
    holdings: &'a Holdings,
    values: HashMap<ItemId, Value>,
    /// The account's stock this round has not used yet.
    stock: HashMap<ItemId, u64>,
    /// What the round's runs made beyond what their step needed, not used yet.
    made: HashMap<ItemId, u64>,
    /// Open orders for the goal and how much of each this round uses.
    orders: HashMap<ItemId, Vec<held::Ordered>>,
    wallet: HashMap<CurrencyId, u64>,
    /// Listed units this round has bought of each item, cheapest first.
    taken: HashMap<ItemId, u64>,
    /// What this round needs of each item, for the next.
    needs: HashMap<ItemId, u64>,
    /// The way taken for each item.
    choices: HashMap<ItemId, Way>,
    /// Runs of each weekly-capped offer the plan books.
    capped: HashMap<Way, u64>,
    /// What the plan cannot buy or make, by item id.
    missing: BTreeMap<u32, (u64, Why)>,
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
        let mut alt: Option<(usize, f64)> = None;
        let candidate = |coin, currencies, choice| Value {
            coin,
            currencies,
            choice,
            buy: None,
            alt: None,
        };
        let pin = self.pin(item).cloned();
        let mut pinned: Option<Value> = None;
        for (index, route) in self.catalog.routes(item).iter().enumerate() {
            let way = route.way();
            if self.excludes(item, &way) {
                continue;
            }
            let Some((coin, currencies)) = self.route_unit(route, visiting) else {
                continue;
            };
            if pin.as_ref() == Some(&way) {
                pinned = Some(candidate(coin, currencies.clone(), Choice::Route(index)));
            }
            if currencies.is_empty() {
                if route.cap.is_none()
                    && !route.is_conditional()
                    && alt.is_none_or(|(_, c)| coin < c)
                {
                    alt = Some((index, coin));
                }
                if best_coin.as_ref().is_none_or(|b| coin < b.coin) {
                    best_coin = Some(candidate(coin, currencies, Choice::Route(index)));
                }
            } else {
                let mixed = candidate(coin, currencies, Choice::Route(index));
                if best_mixed
                    .as_ref()
                    .is_none_or(|b| self.rank(&mixed) < self.rank(b))
                {
                    best_mixed = Some(mixed);
                }
            }
        }
        visiting.remove(item);
        let buy = if self.excludes(item, &Way::Buy) {
            None
        } else {
            // Buying pinned or kept is buying it all: giving way to another route where
            // the listings run dear would be a switch the saved plan has to weigh.
            let alternative = alt.filter(|_| pin != Some(Way::Buy));
            self.buy_unit(item, alternative.map(|(_, c)| c))
        };
        if let Some(unit) = buy {
            if pin == Some(Way::Buy) {
                pinned = Some(candidate(unit, HashMap::new(), Choice::Buy));
            }
            if best_coin.as_ref().is_none_or(|b| unit <= b.coin) {
                best_coin = Some(candidate(unit, HashMap::new(), Choice::Buy));
            }
        }
        // A pinned or kept way wins wherever it can be valued; otherwise the cheapest.
        let mut value = pinned.or(best_coin).or(best_mixed).unwrap_or(candidate(
            0.0,
            HashMap::new(),
            Choice::None,
        ));
        value.buy = buy;
        value.alt = alt;
        self.blend_held(item, &mut value);
        self.values.insert(item.clone(), value.clone());
        (value.choice != Choice::None).then_some(value)
    }

    /// The way the player pinned for `item`, else the way the saved plan took before.
    fn pin(&self, item: &ItemId) -> Option<&Way> {
        self.settings
            .pins
            .get(item)
            .or_else(|| self.settings.keep.get(item))
    }

    fn excludes(&self, item: &ItemId, way: &Way) -> bool {
        self.settings
            .excluded
            .contains(&(item.clone(), way.clone()))
    }

    /// What one unit of `item` costs on the trading post, given what the round before
    /// needed of it and the route buying gives way to.
    fn buy_unit(&self, item: &ItemId, alternative: Option<f64>) -> Option<f64> {
        let book = self.market.books.get(item)?;
        match self.settings.buying {
            Buying::Instant => {
                book.lowest_sell()?;
                let (held, ordered) = self.held_units(item);
                let needed = self.demand.get(item).copied().unwrap_or(1);
                let units = needed.saturating_sub(held + ordered).max(1);
                book.average(units, alternative.unwrap_or(f64::INFINITY))
            }
            Buying::Patient => book.order_price().map(|c| c.0 as f64),
        }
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
        let (from_stock, from_orders) = if depth == 0 {
            (0, 0)
        } else {
            self.take_held(item, needed)
        };
        let rest = needed - from_stock - from_orders;
        *self.needs.entry(item.clone()).or_default() += needed;
        let mut step = Step {
            item: item.clone(),
            needed,
            from_stock,
            from_orders,
            source: Source::Stock,
            children: Vec::new(),
        };
        if rest == 0 {
            return step;
        }
        let deep = depth >= self.settings.max_depth || path.contains(item);
        if deep {
            step.source = Source::Obtain;
            self.miss(item, rest, Why::TooDeep);
            return step;
        }
        path.push(item.clone());
        let source = match self.split(item, rest) {
            Some(parts) => Source::Split { parts },
            None => self.choose(item),
        };
        step.source = self.spend(item, rest, source, depth, path, &mut step.children);
        if let Some(way) = way_of(&step.source) {
            self.choices.insert(item.clone(), way);
        }
        path.pop();
        step
    }

    /// The source for `rest` of `item` when no split applies.
    fn choose(&mut self, item: &ItemId) -> Source {
        let value = self.value(item, &mut HashSet::new());
        let choice = value.as_ref().map_or(Choice::None, |v| v.choice);
        let makes_it = matches!(choice, Choice::Route(_));
        let forced = !makes_it
            && (matches!(choice, Choice::None | Choice::Held)
                || self.settings.craft_always.contains(item));
        if forced && let Some(index) = self.cheapest_craft(item) {
            return Source::Route {
                route: self.catalog.routes(item)[index].clone(),
                runs: 0,
            };
        }
        match choice {
            Choice::Buy => BUY,
            Choice::Route(index) => Source::Route {
                route: self.catalog.routes(item)[index].clone(),
                runs: 0,
            },
            Choice::Held | Choice::None => Source::Obtain,
        }
    }

    /// The craft or forge route whose ingredients cost least in coin; one whose ingredients
    /// cannot all be valued counts as dearest, but is still taken when nothing else exists.
    fn cheapest_craft(&mut self, item: &ItemId) -> Option<usize> {
        let routes = self.catalog.routes(item);
        let pin = self.pin(item);
        if let Some(index) = routes
            .iter()
            .position(|r| !r.is_vendor() && Some(&r.way()) == pin)
        {
            return Some(index);
        }
        let mut best: Option<(f64, usize)> = None;
        for (index, route) in routes.iter().enumerate() {
            if route.is_vendor() || self.excludes(item, &route.way()) {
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
        if self.settings.pins.contains_key(item) {
            return None;
        }
        let routes = self.catalog.routes(item).to_vec();
        let capped: Vec<&Route> = routes
            .iter()
            .filter(|r| {
                matches!(r.cap, Some(Cap::Weekly(_)))
                    && !r.is_conditional()
                    && !self.excludes(item, &r.way())
            })
            .collect();
        if capped.is_empty() {
            return None;
        }
        // The fallback: the trading post (which gives way to the cheapest uncapped coin
        // route where the listings cost more), or that route.
        self.value(item, &mut HashSet::new());
        let value = self.values.get(item)?;
        let alt = value.alt.map(|(index, coin)| {
            (
                coin,
                Source::Route {
                    route: routes[index].clone(),
                    runs: 0,
                },
            )
        });
        let (fallback_cost, fallback) = match (value.buy, alt) {
            (Some(buy), Some((coin, _))) if buy <= coin => (buy, BUY),
            (Some(buy), None) => (buy, BUY),
            (_, alt) => alt?,
        };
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
            let left = u64::from(cap).saturating_sub(self.week_used(route));
            let runs = left.min(affordable).min(runs_for(rest, route.makes));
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
            Source::Buy { .. } => self.purchase(item, units, depth, path, children),
            Source::Order { unit } => {
                self.totals.coin = self.totals.coin + Coin(unit.0 * units as i64);
                *self.totals.orders.entry(item.clone()).or_default() += units;
                Source::Order { unit }
            }
            Source::Route { route, .. } => {
                let runs = runs_for(units, route.makes);
                // Whole yields only: an averaged forge yield promises no exact surplus.
                if route.makes.fract() == 0.0 {
                    let extra = (runs * route.makes as u64).saturating_sub(units);
                    if extra > 0 {
                        *self.made.entry(item.clone()).or_default() += extra;
                    }
                }
                self.totals.coin = self.totals.coin + Coin(route.coin.0 * runs as i64);
                for (id, per_run) in &route.currencies {
                    *self.totals.currencies.entry(id.clone()).or_default() += per_run * runs;
                }
                if let Some(cap) = route.cap {
                    let booked = self.capped.entry(route.way()).or_default();
                    *booked += runs;
                    let periods = |cap: u32| booked.div_ceil(u64::from(cap.max(1)));
                    match cap {
                        Cap::Weekly(cap) => self.totals.weeks = self.totals.weeks.max(periods(cap)),
                        Cap::Daily(cap) => self.totals.days = self.totals.days.max(periods(cap)),
                    }
                }
                for (child, count) in &route.items {
                    children.push(self.step(child, runs * u64::from(*count), depth + 1, path));
                }
                Source::Route { route, runs }
            }
            Source::Split { parts } => {
                // A part bought from the listings may itself split where they run dear;
                // its parts join this split's.
                let mut out = Vec::new();
                for part in parts {
                    match self.spend(item, part.units, part.source, depth, path, children) {
                        Source::Split { parts } => out.extend(parts),
                        source => out.push(Portion {
                            units: part.units,
                            source,
                        }),
                    }
                }
                Source::Split { parts: out }
            }
            Source::Obtain => {
                let why = if self.catalog.routes(item).is_empty()
                    && !self.market.books.contains_key(item)
                {
                    Why::NoRoute
                } else {
                    Why::Unreachable
                };
                self.miss(item, units, why);
                Source::Obtain
            }
            Source::Stock => Source::Stock,
        }
    }

    /// Runs of a capped offer the plan has booked so far.
    fn week_used(&self, route: &Route) -> u64 {
        self.capped.get(&route.way()).copied().unwrap_or(0)
    }

    fn miss(&mut self, item: &ItemId, units: u64, why: Why) {
        let entry = self.missing.entry(item.0).or_insert((0, why));
        entry.0 += units;
    }

    /// Buy `units` of `item` from the trading post. Patient: one buy order. Instant: the
    /// listings this round has not taken yet, cheapest first, while a unit costs no more
    /// than the item's cheapest other coin route; the rest takes that route, or a buy order
    /// at the dearest listing when there is none.
    fn purchase(
        &mut self,
        item: &ItemId,
        units: u64,
        depth: usize,
        path: &mut Vec<ItemId>,
        children: &mut Vec<Step>,
    ) -> Source {
        let market = self.market;
        let Some(book) = market.books.get(item) else {
            return self.spend(item, units, Source::Obtain, depth, path, children);
        };
        if self.settings.buying == Buying::Patient {
            return match book.order_price() {
                Some(unit) => {
                    self.spend(item, units, Source::Order { unit }, depth, path, children)
                }
                None => self.spend(item, units, Source::Obtain, depth, path, children),
            };
        }
        let alt = self
            .values
            .get(item)
            .and_then(|v| v.alt)
            .filter(|_| self.pin(item) != Some(&Way::Buy));
        let limit = alt.map_or(f64::INFINITY, |(_, coin)| coin);
        let taken = self.taken.entry(item.clone()).or_default();
        let fill = book.take(*taken, units, limit);
        *taken += fill.units;
        self.totals.coin = self.totals.coin + fill.coin;
        if fill.units > 0 {
            *self.totals.buy.entry(item.clone()).or_default() += fill.units;
        }
        let bought = Source::Buy {
            coin: fill.coin,
            last: fill.last,
        };
        let rest = units - fill.units;
        if rest == 0 {
            return bought;
        }
        let other = match (alt, book.highest_sell()) {
            (Some((index, _)), _) => Source::Route {
                route: self.catalog.routes(item)[index].clone(),
                runs: 0,
            },
            (None, Some(unit)) => Source::Order { unit },
            (None, None) => Source::Obtain,
        };
        let other = self.spend(item, rest, other, depth, path, children);
        if fill.units == 0 {
            return other;
        }
        Source::Split {
            parts: vec![
                Portion {
                    units: fill.units,
                    source: bought,
                },
                Portion {
                    units: rest,
                    source: other,
                },
            ],
        }
    }
}

/// The way a booked source took. In a split, buying is the way where any part is bought
/// (the rest is where the listings ran dear); otherwise the last part, what the capped
/// offers left.
fn way_of(source: &Source) -> Option<Way> {
    match source {
        Source::Buy { .. } | Source::Order { .. } => Some(Way::Buy),
        Source::Route { route, .. } => Some(route.way()),
        Source::Split { parts } => {
            if parts
                .iter()
                .any(|p| matches!(p.source, Source::Buy { .. } | Source::Order { .. }))
            {
                Some(Way::Buy)
            } else {
                parts.last().and_then(|p| way_of(&p.source))
            }
        }
        Source::Stock | Source::Obtain => None,
    }
}

/// A trading post buy as chosen, before [`Planner::purchase`] walks the listings.
const BUY: Source = Source::Buy {
    coin: Coin(0),
    last: Coin(0),
};
