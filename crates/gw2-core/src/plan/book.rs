//! Trading post order books: what buying many of an item costs, not just the first one.
//!
//! A legendary takes hundreds of some materials, and the cheapest listing rarely has that
//! many: every unit past it costs what the next listing asks. A [`Book`] holds the sell
//! listings (what can be bought now) and the buy orders (what a patient buyer has to beat).

use gw2_api::Coin;

/// Units at one price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub unit: Coin,
    pub quantity: u64,
}

/// An item's listings: sells from the cheapest, buy orders from the highest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    sells: Vec<Level>,
    buys: Vec<Level>,
}

/// What buying from a book got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fill {
    pub units: u64,
    pub coin: Coin,
    /// The dearest unit bought: the price to buy up to.
    pub last: Coin,
}

impl Book {
    /// A book from listings in any order; empty levels are dropped.
    pub fn new(sells: Vec<Level>, buys: Vec<Level>) -> Self {
        let mut sells: Vec<Level> = sells.into_iter().filter(|l| l.quantity > 0).collect();
        let mut buys: Vec<Level> = buys.into_iter().filter(|l| l.quantity > 0).collect();
        sells.sort_by_key(|l| l.unit.0);
        buys.sort_by_key(|l| std::cmp::Reverse(l.unit.0));
        Self { sells, buys }
    }

    /// Any number for sale at one price: for tests, and where only a price is known.
    pub fn flat(unit: Coin) -> Self {
        Self::new(
            vec![Level {
                unit,
                quantity: u64::MAX,
            }],
            Vec::new(),
        )
    }

    pub fn lowest_sell(&self) -> Option<Coin> {
        self.sells.first().map(|l| l.unit)
    }

    pub fn highest_sell(&self) -> Option<Coin> {
        self.sells.last().map(|l| l.unit)
    }

    pub fn highest_buy(&self) -> Option<Coin> {
        self.buys.first().map(|l| l.unit)
    }

    /// Units listed for sale in all.
    pub fn listed(&self) -> u64 {
        self.sells
            .iter()
            .fold(0u64, |n, l| n.saturating_add(l.quantity))
    }

    /// Buy up to `units` now, after the cheapest `from` listed units are taken, at no more
    /// than `limit` a unit.
    pub fn take(&self, from: u64, units: u64, limit: f64) -> Fill {
        let mut fill = Fill {
            units: 0,
            coin: Coin::ZERO,
            last: Coin::ZERO,
        };
        let mut skip = from;
        for level in &self.sells {
            if fill.units == units || level.unit.0 as f64 > limit {
                break;
            }
            let here = level.quantity.saturating_sub(skip);
            skip = skip.saturating_sub(level.quantity);
            let n = here.min(units - fill.units);
            if n == 0 {
                continue;
            }
            fill.units += n;
            fill.coin = fill.coin + Coin(level.unit.0 * n as i64);
            fill.last = level.unit;
        }
        fill
    }

    /// Sell up to `units` now to the buy orders, highest first; `last` is the lowest order
    /// reached. Before fees.
    pub fn sell(&self, units: u64) -> Fill {
        let mut fill = Fill {
            units: 0,
            coin: Coin::ZERO,
            last: Coin::ZERO,
        };
        for level in &self.buys {
            if fill.units == units {
                break;
            }
            let n = level.quantity.min(units - fill.units);
            fill.units += n;
            fill.coin = fill.coin + Coin(level.unit.0 * n as i64);
            fill.last = level.unit;
        }
        fill
    }

    /// Where a patient buyer places a buy order: one copper over the highest order, never
    /// above what the cheapest listing asks; the cheapest listing when nobody has an order.
    pub fn order_price(&self) -> Option<Coin> {
        match (self.highest_buy(), self.lowest_sell()) {
            (Some(buy), Some(sell)) => Some(Coin((buy.0 + 1).min(sell.0))),
            (Some(buy), None) => Some(Coin(buy.0 + 1)),
            (None, sell) => sell,
        }
    }

    /// The average cost of `units` bought now, each at most `alternative` (a unit costing
    /// more comes from that other route instead); units past the listings cost the
    /// alternative, or the dearest listing as a buy order when there is none.
    pub fn average(&self, units: u64, alternative: f64) -> Option<f64> {
        let units = units.max(1);
        let fill = self.take(0, units, alternative);
        let rest = units - fill.units;
        let rest_unit = if alternative.is_finite() {
            alternative
        } else {
            self.highest_sell()?.0 as f64
        };
        Some((fill.coin.0 as f64 + rest as f64 * rest_unit) / units as f64)
    }
}
