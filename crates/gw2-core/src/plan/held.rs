//! What the account already has for a plan, and what is left over after it.
//!
//! Held items are not free: each could be sold instead, so the planner values them at what
//! selling would bring after the trading post's 15% (untradeable ones at nothing), and buy
//! orders still open for the goal at what they cost. Units a plan uses come first from
//! surplus its own runs made elsewhere in the tree, then from stock, then from those
//! orders. What a goal got under an earlier plan and no longer needs is a leftover with a
//! sell step; an order none of whose units are needed is a cancel step.

use std::collections::{BTreeMap, HashMap};

use gw2_api::Coin;
use gw2_api::endpoints::items::ItemId;

use super::{Book, Buying, Choice, Planner, Value};

/// A buy order placed for a goal that has not filled yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOrder {
    /// The trading post's id for it.
    pub id: u64,
    pub item: ItemId,
    /// Units still to fill.
    pub units: u64,
    pub unit: Coin,
    /// When it was placed (unix seconds).
    pub created: i64,
}

/// Items the plan leaves over: got for the goal under an earlier plan and no longer
/// needed, made by a run beyond what the plan uses, or arriving from an order that is
/// needed only in part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub item: ItemId,
    pub units: u64,
    /// How to sell them; `None` where nobody buys them.
    pub sell: Option<Sell>,
}

/// A sell step: `units` at `at` (instant: down to that buy order; patient: listed at it)
/// bring `coin` after fees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sell {
    pub units: u64,
    pub at: Coin,
    pub coin: Coin,
}

/// A cancel step: an open order the plan needs none of; cancelling it refunds `units`
/// at `unit`. (An order can only be cancelled whole, so one needed in part stays, and its
/// extra units are a leftover.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancel {
    /// The order's id on the trading post.
    pub order: u64,
    pub item: ItemId,
    pub units: u64,
    pub unit: Coin,
}

/// An open order as a plan uses it.
#[derive(Debug, Clone)]
pub(super) struct Ordered {
    pub id: u64,
    pub unit: Coin,
    pub units: u64,
    pub used: u64,
}

/// What a sale brings after the trading post's listing fee (5%) and exchange fee (10%),
/// rounded against the seller.
pub fn after_fees(gross: Coin) -> Coin {
    Coin(gross.0 - (gross.0 * 15 + 99) / 100)
}

/// Where a patient seller lists: one copper under the cheapest listing, never below the
/// highest buy order (selling to that is no worse); the highest buy order when nothing is
/// listed.
fn listing_price(book: &Book) -> Option<Coin> {
    match (book.lowest_sell(), book.highest_buy()) {
        (Some(sell), Some(buy)) => Some(Coin((sell.0 - 1).max(buy.0))),
        (Some(sell), None) => Some(Coin(sell.0 - 1)),
        (None, buy) => buy,
    }
}

/// Open orders grouped by item, the highest price first: those fill soonest, so they are
/// the ones kept.
pub(super) fn group(orders: &[OpenOrder]) -> HashMap<ItemId, Vec<Ordered>> {
    let mut grouped: HashMap<ItemId, Vec<Ordered>> = HashMap::new();
    for o in orders.iter().filter(|o| o.units > 0) {
        grouped.entry(o.item.clone()).or_default().push(Ordered {
            id: o.id,
            unit: o.unit,
            units: o.units,
            used: 0,
        });
    }
    for list in grouped.values_mut() {
        list.sort_by_key(|o| std::cmp::Reverse(o.unit));
    }
    grouped
}

impl Planner<'_> {
    /// What one held unit of `item` would sell for after fees: to the highest buy order
    /// (instant), or listed one copper under the cheapest listing (patient).
    pub(super) fn sell_unit(&self, item: &ItemId) -> Coin {
        let Some(book) = self.market.books.get(item) else {
            return Coin::ZERO;
        };
        let gross = match self.settings.buying {
            Buying::Instant => book.highest_buy(),
            Buying::Patient => listing_price(book),
        };
        gross.map_or(Coin::ZERO, |g| after_fees(Coin(g.0.max(0))))
    }

    /// Units of `item` the account holds or has on order for the goal.
    pub(super) fn held_units(&self, item: &ItemId) -> (u64, u64) {
        let held = self.holdings.items.get(item).copied().unwrap_or(0);
        let ordered = self
            .orders
            .get(item)
            .map_or(0, |list| list.iter().map(|o| o.units).sum());
        (held, ordered)
    }

    /// Value what the round needs of `item` with the held units first: those at their sell
    /// value, ordered ones at their price, the rest at `value`. An item held in full needs
    /// no route.
    pub(super) fn blend_held(&self, item: &ItemId, value: &mut Value) {
        let (held, ordered) = self.held_units(item);
        if held + ordered == 0 {
            return;
        }
        let needed = self.demand.get(item).copied().unwrap_or(1).max(1);
        let from_held = held.min(needed);
        let from_orders = ordered.min(needed - from_held);
        let rest = needed - from_held - from_orders;
        if rest > 0 && value.choice == Choice::None {
            return;
        }
        let order_coin: f64 = self.orders.get(item).map_or(0.0, |list| {
            let mut left = from_orders;
            let mut coin = 0.0;
            for o in list {
                let n = o.units.min(left);
                coin += n as f64 * o.unit.0 as f64;
                left -= n;
            }
            coin
        });
        let share = rest as f64 / needed as f64;
        value.coin = (from_held as f64 * self.sell_unit(item).0 as f64
            + order_coin
            + rest as f64 * value.coin)
            / needed as f64;
        for amount in value.currencies.values_mut() {
            *amount *= share;
        }
        if value.choice == Choice::None {
            value.choice = Choice::Held;
        }
    }

    /// Take up to `units` of `item` from what is already there: surplus of the plan's own
    /// runs, then stock, then open orders. Returns (from surplus and stock, from orders).
    pub(super) fn take_held(&mut self, item: &ItemId, units: u64) -> (u64, u64) {
        let mut left = units;
        if let Some(made) = self.made.get_mut(item) {
            let n = (*made).min(left);
            *made -= n;
            left -= n;
        }
        if let Some(held) = self.stock.get_mut(item) {
            let n = (*held).min(left);
            *held -= n;
            left -= n;
            let value = self.sell_unit(item);
            self.totals.held = self.totals.held + Coin(value.0 * n as i64);
        }
        let from_stock = units - left;
        let mut from_orders = 0;
        if let Some(list) = self.orders.get_mut(item) {
            for o in list {
                let n = (o.units - o.used).min(left);
                o.used += n;
                left -= n;
                from_orders += n;
                self.totals.held = self.totals.held + Coin(o.unit.0 * n as i64);
            }
        }
        (from_stock, from_orders)
    }

    /// The leftovers and cancel steps once the tree is walked; their sales go to totals.
    pub(super) fn settle(&mut self) -> (Vec<Leftover>, Vec<Cancel>) {
        let mut left: BTreeMap<u32, u64> = BTreeMap::new();
        for (item, made) in &self.made {
            *left.entry(item.0).or_default() += made;
        }
        for (item, reserved) in &self.holdings.reserved {
            let unused = self.stock.get(item).copied().unwrap_or(0);
            *left.entry(item.0).or_default() += (*reserved).min(unused);
        }
        let mut cancels = Vec::new();
        for (item, list) in &self.orders {
            for o in list {
                if o.used == 0 {
                    cancels.push(Cancel {
                        order: o.id,
                        item: item.clone(),
                        units: o.units,
                        unit: o.unit,
                    });
                } else {
                    *left.entry(item.0).or_default() += o.units - o.used;
                }
            }
        }
        cancels.sort_by_key(|c| (c.item.0, c.unit));
        let mut leftovers = Vec::new();
        for (item, units) in left.into_iter().filter(|(_, n)| *n > 0) {
            let item = ItemId(item);
            let sell = self
                .market
                .books
                .get(&item)
                .and_then(|book| sell(book, self.settings.buying, units));
            if let Some(s) = sell {
                self.totals.sold = self.totals.sold + s.coin;
            }
            leftovers.push(Leftover { item, units, sell });
        }
        (leftovers, cancels)
    }
}

/// How `units` sell: instantly down the buy orders, or listed at once (patient). `None`
/// where they bring nothing.
pub(super) fn sell(book: &Book, buying: Buying, units: u64) -> Option<Sell> {
    let sell = match buying {
        Buying::Instant => {
            let fill = book.sell(units);
            Sell {
                units: fill.units,
                at: fill.last,
                coin: after_fees(fill.coin),
            }
        }
        Buying::Patient => {
            let at = listing_price(book)?;
            Sell {
                units,
                at,
                coin: after_fees(Coin(at.0 * units as i64)),
            }
        }
    };
    (sell.units > 0 && sell.coin > Coin::ZERO).then_some(sell)
}
