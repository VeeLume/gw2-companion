//! Saved plans: plans that re-plan themselves and never drop what the account already got
//! for them.
//!
//! A saved plan keeps its demands, what the player set (pinned and excluded ways), the
//! ways it takes, what the account held of each item when the plan first needed it, and
//! ticks the API does not show yet. A saved plan is not a goal: one may later belong to a
//! goal, which then hands it its demands. Ticks and baselines live in
//! [`SavedPlanState`] only until the account state and the goals' attribution of what was
//! got exist; they are kept to this file so they lift out cleanly. The trees are planned
//! again from current prices and holdings each time:
//!
//! - the plan keeps the ways it took before, unless switching saves at least
//!   [`Rules::min_saving`] and [`Rules::min_share`] of the cost, and the last switch is
//!   [`Rules::min_interval`] ago; a switch is recorded as a [`Change`];
//! - anything the account holds above the plan's baseline was got for it: what the plan
//!   no longer needs of that is a sell step, never dropped silently;
//! - saved plans share the account's stock in the player's order: each plans with what
//!   the ones before it left, and a leftover the next one uses is no longer sold;
//! - an open buy order is a plan's when it was placed after the plan was saved, for an
//!   item its demands can reach (or it got before), and no plan before it in the order
//!   claimed it; it stays the
//!   plan's while it is open. The plan counts it before buying more, and cancels it when
//!   it needs none of it. Orders no plan claims are the player's own and left alone.

use std::collections::{HashMap, HashSet};

use gw2_api::Coin;
use gw2_api::endpoints::items::ItemId;
use serde::{Deserialize, Serialize};

use super::{Catalog, Holdings, Leftover, Market, OpenOrder, Plan, Settings, Way, held, plan};

/// A plan as saved.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedPlan {
    /// The database's id.
    pub id: i64,
    /// When it was saved (unix seconds): only buy orders placed since can be its own.
    pub created: i64,
    /// The items the plan makes or buys, this many of each.
    pub demands: Vec<(ItemId, u64)>,
    pub state: SavedPlanState,
}

/// What a saved plan remembers between plans.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedPlanState {
    /// Ways the player chose: never switched.
    pub pins: HashMap<ItemId, Way>,
    /// Ways the player ruled out.
    pub excluded: HashSet<(ItemId, Way)>,
    /// Ways the current plan takes: kept until switching saves enough.
    pub routes: HashMap<ItemId, Way>,
    /// What the account held of each item when the plan first needed it, lowered whenever
    /// it held less: what it holds above this was got for the plan.
    pub baseline: HashMap<ItemId, u64>,
    /// What the player said they got that the API may not show yet.
    pub ticks: Vec<Tick>,
    /// The open buy orders that are this plan's, by their trading post id.
    pub orders: Vec<u64>,
    /// When the plan last switched ways (unix seconds).
    pub switched: Option<i64>,
}

/// "I got these": counted until the API shows the item changed, or for
/// [`Rules::tick_life`] at most.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tick {
    pub item: ItemId,
    pub units: u64,
    /// When (unix seconds).
    pub at: i64,
    /// What the API showed the account holding of the item then.
    pub seen: u64,
}

/// A switch of ways, for the saved plan's history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// When (unix seconds).
    pub at: i64,
    pub switches: Vec<Switch>,
    /// What the new plan costs less than keeping the old ways.
    pub saves: Coin,
    /// Items got for the old ways that the new plan sells.
    pub sold: Vec<(ItemId, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    pub item: ItemId,
    pub from: Way,
    pub to: Way,
}

/// When a saved plan switches ways.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// The least a switch must save.
    pub min_saving: Coin,
    /// The least share of the plan's cost a switch must save.
    pub min_share: f64,
    /// Seconds between two switches at least, so price noise does not flip ways.
    pub min_interval: i64,
    /// Seconds a tick counts at most.
    pub tick_life: i64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            min_saving: Coin(10_000),
            min_share: 0.02,
            min_interval: 6 * 3600,
            tick_life: 30 * 60,
        }
    }
}

/// What the account has, as [`replan`] takes it.
#[derive(Debug, Clone, Copy)]
pub struct Account<'a> {
    /// Without open orders: which of them a plan may use, [`replan`] says.
    pub holdings: &'a Holdings,
    /// All the account's open buy orders.
    pub orders: &'a [OpenOrder],
}

/// A saved plan planned again: the plan, the state to save, and the switch it made, if
/// any.
#[derive(Debug, Clone, PartialEq)]
pub struct Replanned {
    pub id: i64,
    pub plan: Plan,
    pub state: SavedPlanState,
    pub change: Option<Change>,
}

/// Plan every saved plan again, in the player's order, at `now` (unix seconds).
/// `settings` holds what applies to all of them (buying, crafting always).
pub fn replan(
    saved: &[SavedPlan],
    catalog: &Catalog,
    market: &Market,
    account: Account<'_>,
    settings: &Settings,
    rules: &Rules,
    now: i64,
) -> Vec<Replanned> {
    let Account { holdings, orders } = account;
    let open: HashSet<u64> = orders.iter().map(|o| o.id).collect();
    // Orders already claimed, by the first plan claiming each.
    let mut owner: HashMap<u64, i64> = HashMap::new();
    for one in saved {
        for id in one.state.orders.iter().filter(|id| open.contains(id)) {
            owner.entry(*id).or_insert(one.id);
        }
    }
    let account = &holdings.items; // what the API shows the account holding
    let mut stock = holdings.items.clone();
    let mut wallet = holdings.wallet.clone();
    let mut done: Vec<Replanned> = Vec::new();
    for one in saved {
        let mut state = one.state.clone();
        let held = |item: &ItemId| account.get(item).copied().unwrap_or(0);
        state
            .ticks
            .retain(|t| now - t.at < rules.tick_life && held(&t.item) <= t.seen);
        let mut items = stock.clone();
        let mut ticked: HashMap<ItemId, u64> = HashMap::new();
        for t in &state.ticks {
            *items.entry(t.item.clone()).or_default() += t.units;
            *ticked.entry(t.item.clone()).or_default() += t.units;
        }
        let got = |item: &ItemId, baseline: u64| {
            (held(item) + ticked.get(item).copied().unwrap_or(0)).saturating_sub(baseline)
        };
        state.orders.retain(|id| owner.get(id) == Some(&one.id));
        // Items the plan may use: whatever its demands can reach, and what it got before.
        let reach: HashSet<ItemId> = one
            .demands
            .iter()
            .flat_map(|(item, _)| catalog.reachable(item))
            .collect();
        let uses = |item: &ItemId| reach.contains(item) || state.baseline.contains_key(item);
        let new: Vec<u64> = orders
            .iter()
            .filter(|o| !owner.contains_key(&o.id) && o.created >= one.created && uses(&o.item))
            .map(|o| o.id)
            .collect();
        for id in new {
            owner.insert(id, one.id);
            state.orders.push(id);
        }
        state.orders.sort_unstable();
        let reserved: HashMap<ItemId, u64> = state
            .baseline
            .iter()
            .map(|(item, base)| (item.clone(), got(item, *base)))
            .filter(|(_, n)| *n > 0)
            .collect();
        let one_holdings = Holdings {
            items,
            wallet: wallet.clone(),
            reserved,
            orders: orders
                .iter()
                .filter(|o| state.orders.contains(&o.id))
                .cloned()
                .collect(),
        };
        let mut one_settings = Settings {
            pins: state.pins.clone(),
            excluded: state.excluded.clone(),
            keep: HashMap::new(),
            ..settings.clone()
        };
        let free = plan(&one.demands, catalog, market, &one_holdings, &one_settings);
        let (chosen, change) = if state.routes.is_empty() {
            (free, None)
        } else {
            one_settings.keep = state.routes.clone();
            let kept = plan(&one.demands, catalog, market, &one_holdings, &one_settings);
            let saves = Coin(kept.totals.cost().0 - free.totals.cost().0);
            let enough = saves >= rules.min_saving
                && saves.0 as f64 >= rules.min_share * kept.totals.cost().0 as f64;
            let rested = state.switched.is_none_or(|t| now - t >= rules.min_interval);
            let switches = switches(&state.routes, &free.choices);
            if enough && rested && !switches.is_empty() {
                state.switched = Some(now);
                let change = Change {
                    at: now,
                    switches,
                    saves,
                    sold: free
                        .leftovers
                        .iter()
                        .map(|l| (l.item.clone(), l.units))
                        .collect(),
                };
                (free, Some(change))
            } else {
                (kept, None)
            }
        };
        state.routes = chosen.choices.clone();
        // Baselines: lowered to what the account holds; new for items the plan now
        // needs; dropped for items it no longer needs and holds nothing extra of.
        for (item, base) in state.baseline.iter_mut() {
            *base = (*base).min(held(item));
        }
        for item in chosen.choices.keys() {
            state
                .baseline
                .entry(item.clone())
                .or_insert_with(|| held(item));
        }
        state
            .baseline
            .retain(|item, base| chosen.choices.contains_key(item) || got(item, *base) > 0);
        stock = chosen.remaining.clone();
        wallet = chosen.wallet.clone();
        done.push(Replanned {
            id: one.id,
            plan: chosen,
            state,
            change,
        });
    }
    trim_leftovers(&mut done, &stock, market, settings);
    done
}

/// Ways the old plan took that the new one takes differently, by item.
fn switches(old: &HashMap<ItemId, Way>, new: &HashMap<ItemId, Way>) -> Vec<Switch> {
    let mut switches: Vec<Switch> = old
        .iter()
        .filter_map(|(item, from)| {
            let to = new.get(item)?;
            (to != from).then(|| Switch {
                item: item.clone(),
                from: from.clone(),
                to: to.clone(),
            })
        })
        .collect();
    switches.sort_by_key(|s| s.item.0);
    switches
}

/// A leftover a later saved plan used is not there to sell: each one's leftovers shrink,
/// in order, to what is left at the end.
fn trim_leftovers(
    done: &mut [Replanned],
    last: &HashMap<ItemId, u64>,
    market: &Market,
    settings: &Settings,
) {
    let mut left = last.clone();
    for one in done.iter_mut() {
        let plan = &mut one.plan;
        let mut kept: Vec<Leftover> = Vec::new();
        for leftover in plan.leftovers.drain(..) {
            let there = left.entry(leftover.item.clone()).or_default();
            let units = leftover.units.min(*there);
            *there -= units;
            if units == 0 {
                continue;
            }
            let sell = if units == leftover.units {
                leftover.sell
            } else {
                market
                    .books
                    .get(&leftover.item)
                    .and_then(|book| held::sell(book, settings.buying, units))
            };
            kept.push(Leftover {
                item: leftover.item,
                units,
                sell,
            });
        }
        plan.totals.sold = Coin(kept.iter().filter_map(|l| l.sell).map(|s| s.coin.0).sum());
        plan.leftovers = kept;
    }
}

/// The saved form of a [`SavedPlanState`]: lists in a fixed order, so the same state is the
/// same text.
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    pins: Vec<(ItemId, Way)>,
    #[serde(default)]
    excluded: Vec<(ItemId, Way)>,
    #[serde(default)]
    routes: Vec<(ItemId, Way)>,
    #[serde(default)]
    baseline: Vec<(ItemId, u64)>,
    #[serde(default)]
    ticks: Vec<Tick>,
    #[serde(default)]
    switched: Option<i64>,
    #[serde(default)]
    orders: Vec<u64>,
}

/// Demands as saved: `[[item id, count], …]`.
pub fn demands_to_json(demands: &[(ItemId, u64)]) -> String {
    serde_json::to_string(demands).expect("demands are plain data")
}

pub fn demands_from_json(text: &str) -> Result<Vec<(ItemId, u64)>, serde_json::Error> {
    serde_json::from_str(text)
}

impl SavedPlanState {
    pub fn to_json(&self) -> String {
        fn sorted<V: Clone>(map: &HashMap<ItemId, V>) -> Vec<(ItemId, V)> {
            let mut v: Vec<(ItemId, V)> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            v.sort_by_key(|(k, _)| k.0);
            v
        }
        let mut excluded: Vec<(ItemId, Way)> = self.excluded.iter().cloned().collect();
        excluded.sort_by(|a, b| (a.0.0, &a.1).cmp(&(b.0.0, &b.1)));
        let stored = Stored {
            pins: sorted(&self.pins),
            excluded,
            routes: sorted(&self.routes),
            baseline: sorted(&self.baseline),
            ticks: self.ticks.clone(),
            switched: self.switched,
            orders: self.orders.clone(),
        };
        serde_json::to_string(&stored).expect("a saved plan's state is plain data")
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        let stored: Stored = serde_json::from_str(text)?;
        Ok(Self {
            pins: stored.pins.into_iter().collect(),
            excluded: stored.excluded.into_iter().collect(),
            routes: stored.routes.into_iter().collect(),
            baseline: stored.baseline.into_iter().collect(),
            ticks: stored.ticks,
            switched: stored.switched,
            orders: stored.orders,
        })
    }
}
