//! Every way to get an item, from the sources that know: the official recipes, the Mystic
//! Forge data and the wiki's vendor offers. Buying on the trading post is not here: prices
//! change by the minute and come in a [`Market`](super::Market).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use gw2_api::Coin;
use gw2_api::common::CraftingDiscipline;
use gw2_api::endpoints::currencies::CurrencyId;
use gw2_api::endpoints::items::ItemId;
use gw2_api::endpoints::recipes::{Ingredient, Recipe, RecipeId};
use gw2_wiki_data::{Dataset, Payment};
use serde::{Deserialize, Serialize};

/// One way to make or buy an item: what one run costs and what it makes.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub how: How,
    /// Items one run makes. Fractional only for a random forge recipe priced at its
    /// published average (Mystic Clover); counts of runs are rounded up.
    pub makes: f64,
    /// Coin per run, paid to a vendor.
    pub coin: Coin,
    /// Items one run uses.
    pub items: Vec<(ItemId, u32)>,
    /// Wallet currencies one run uses.
    pub currencies: Vec<(CurrencyId, u64)>,
    /// How often the route can be used.
    pub cap: Option<Cap>,
}

/// Where a [`Route`] comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum How {
    Craft {
        recipe: RecipeId,
        disciplines: Vec<CraftingDiscipline>,
        rating: u32,
    },
    Forge {
        /// The Mystic Forge id (`gw2_mystic_forge::Recipe::id`).
        recipe: u32,
        /// A random recipe priced at its published average.
        average: bool,
    },
    Vendor {
        /// The wiki subobject of one of the offers merged here.
        offer: String,
        vendors: Vec<String>,
        /// Conditions as the wiki words them, unchecked (festival, rank, mastery).
        requirements: Vec<String>,
    },
}

/// A purchase limit: this many runs per day or per week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Daily(u32),
    Weekly(u32),
}

/// Which way an item is got, by an id that stays the same when the catalog is built again
/// (from new wiki data, or after a game build): what a saved plan pins or excludes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id")]
pub enum Way {
    /// From the trading post.
    Buy,
    /// An official recipe, by its id.
    Recipe(u32),
    /// A Mystic Forge recipe, by its id.
    Forge(u32),
    /// A vendor offer, by the wiki subobject it was merged under.
    Offer(String),
}

impl Route {
    pub fn way(&self) -> Way {
        match &self.how {
            How::Craft { recipe, .. } => Way::Recipe(recipe.0),
            How::Forge { recipe, .. } => Way::Forge(*recipe),
            How::Vendor { offer, .. } => Way::Offer(offer.clone()),
        }
    }

    pub fn is_vendor(&self) -> bool {
        matches!(self.how, How::Vendor { .. })
    }

    /// A vendor offer with conditions the planner cannot check yet.
    pub fn is_conditional(&self) -> bool {
        matches!(&self.how, How::Vendor { requirements, .. } if !requirements.is_empty())
    }
}

/// What the sources did not let the catalog use, so a gap is visible rather than silent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Recipes with guild upgrades or unknown ingredient kinds.
    pub recipes: usize,
    /// Random forge recipes with no published average.
    pub random_forge: usize,
    /// Offers that no longer exist in the game.
    pub historical_offers: usize,
    /// Offers whose item or a cost names no known item or currency, by that name.
    pub unresolved_offers: BTreeMap<String, usize>,
}

#[derive(Debug, Default, Clone)]
pub struct Catalog {
    routes: HashMap<ItemId, Vec<Route>>,
    pub skipped: Skipped,
}

/// Wiki cost names that are items under another page name.
const COST_ALIASES: &[(&str, &str)] = &[("Ectoplasm", "Glob of Ectoplasm")];

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every route to `item`.
    pub fn routes(&self, item: &ItemId) -> &[Route] {
        self.routes.get(item).map_or(&[], Vec::as_slice)
    }

    pub fn add(&mut self, item: ItemId, route: Route) {
        self.routes.entry(item).or_default().push(route);
    }

    /// Every item a plan for `goal` may touch: the goal and, through every route, every
    /// ingredient. What a plan needs prices and item details for.
    pub fn reachable(&self, goal: &ItemId) -> HashSet<ItemId> {
        let mut seen = HashSet::from([goal.clone()]);
        let mut todo = VecDeque::from([goal.clone()]);
        while let Some(item) = todo.pop_front() {
            for route in self.routes(&item) {
                for (child, _) in &route.items {
                    if seen.insert(child.clone()) {
                        todo.push_back(child.clone());
                    }
                }
            }
        }
        seen
    }

    /// The official crafting recipes (`/v2/recipes`).
    pub fn add_recipes<'a>(&mut self, recipes: impl IntoIterator<Item = &'a Recipe>) {
        for r in recipes {
            let mut items = Vec::new();
            let mut currencies = Vec::new();
            let mut usable = true;
            for ingredient in &r.ingredients {
                match ingredient {
                    Ingredient::Item { id, count } => items.push((id.clone(), *count)),
                    Ingredient::Currency { id, count } => {
                        currencies.push((id.clone(), u64::from(*count)))
                    }
                    Ingredient::GuildUpgrade { .. } | Ingredient::Unknown { .. } => usable = false,
                }
            }
            if !usable {
                self.skipped.recipes += 1;
                continue;
            }
            self.add(
                r.output_item.clone(),
                Route {
                    how: How::Craft {
                        recipe: r.id.clone(),
                        disciplines: r.disciplines.clone(),
                        rating: r.min_rating,
                    },
                    makes: f64::from(r.output_item_count),
                    coin: Coin::ZERO,
                    items,
                    currencies,
                    cap: None,
                },
            );
        }
    }

    /// Mystic Forge recipes. A random recipe is used only where `averages` gives its
    /// output's published rate per attempt, and only in its one-attempt form (the Mystic
    /// Clover combine: about 0.31 per attempt, from the wiki's drop research).
    pub fn add_forge<'a>(
        &mut self,
        recipes: impl IntoIterator<Item = &'a gw2_mystic_forge::Recipe>,
        averages: &HashMap<u32, f64>,
    ) {
        for r in recipes {
            let makes = match r.yield_ {
                gw2_mystic_forge::Yield::Fixed(n) => Some((f64::from(n), false)),
                gw2_mystic_forge::Yield::Average(a) => Some((a, true)),
                // A published average is per attempt: it prices the recipe that is one
                // attempt (the 10-at-once combine may fare differently).
                gw2_mystic_forge::Yield::Random(1) => averages.get(&r.output).map(|&a| (a, true)),
                gw2_mystic_forge::Yield::Random(_) => None,
            };
            let Some((makes, average)) = makes else {
                self.skipped.random_forge += 1;
                continue;
            };
            self.add(
                ItemId(r.output),
                Route {
                    how: How::Forge {
                        recipe: r.id,
                        average,
                    },
                    makes,
                    coin: Coin::ZERO,
                    items: r
                        .ingredients
                        .iter()
                        .map(|i| (ItemId(i.item), i.count))
                        .collect(),
                    currencies: Vec::new(),
                    cap: None,
                },
            );
        }
    }

    /// The wiki's vendor offers. One offer sold by several vendors (same item, quantity and
    /// costs) becomes one route, assumed to share one cap; where only some copies state the
    /// cap, the stated cap wins. Historical offers are left out.
    pub fn add_offers(&mut self, wiki: &Dataset) {
        struct Merged {
            items: Vec<ItemId>,
            route: Route,
        }
        let mut merged: BTreeMap<(String, u32, Vec<String>), Merged> = BTreeMap::new();
        for offer in &wiki.offers {
            if offer.historical {
                self.skipped.historical_offers += 1;
                continue;
            }
            let sold = wiki.item_ids(&offer.item);
            if sold.is_empty() {
                *self
                    .skipped
                    .unresolved_offers
                    .entry(offer.item.clone())
                    .or_default() += 1;
                continue;
            }
            let mut coin = 0i64;
            let mut items = Vec::new();
            let mut currencies = Vec::new();
            let mut unresolved = None;
            for cost in &offer.costs {
                match &cost.payment {
                    Payment::Coin => coin += cost.amount as i64,
                    Payment::Currency { id, .. } => currencies.push((CurrencyId(*id), cost.amount)),
                    Payment::Item { name } => {
                        let name = COST_ALIASES
                            .iter()
                            .find(|(alias, _)| alias == name)
                            .map_or(name.as_str(), |(_, page)| page);
                        match wiki.item_ids(name).first() {
                            Some(&id) => items.push((ItemId(id), cost.amount as u32)),
                            None => unresolved = Some(name.to_string()),
                        }
                    }
                    Payment::Unresolved { name } => unresolved = Some(name.clone()),
                }
            }
            if let Some(name) = unresolved {
                *self.skipped.unresolved_offers.entry(name).or_default() += 1;
                continue;
            }
            if offer.costs.is_empty() {
                continue;
            }
            let cap = offer
                .weekly_cap
                .map(Cap::Weekly)
                .or(offer.daily_cap.map(Cap::Daily));
            let mut key_costs: Vec<String> = offer.costs.iter().map(|c| format!("{c:?}")).collect();
            key_costs.sort();
            let key = (offer.item.clone(), offer.quantity, key_costs);
            let entry = merged.entry(key).or_insert_with(|| Merged {
                items: sold.iter().map(|&id| ItemId(id)).collect(),
                route: Route {
                    how: How::Vendor {
                        offer: offer.wiki.clone(),
                        vendors: Vec::new(),
                        requirements: Vec::new(),
                    },
                    makes: f64::from(offer.quantity.max(1)),
                    coin: Coin(coin),
                    items,
                    currencies,
                    cap: None,
                },
            });
            if entry.route.cap.is_none() {
                entry.route.cap = cap;
            }
            if let How::Vendor {
                vendors,
                requirements,
                ..
            } = &mut entry.route.how
            {
                for v in &offer.vendors {
                    if !vendors.contains(v) {
                        vendors.push(v.clone());
                    }
                }
                for r in &offer.requirements {
                    if !requirements.contains(r) {
                        requirements.push(r.clone());
                    }
                }
            }
        }
        for Merged { items, route } in merged.into_values() {
            for item in items {
                self.add(item, route.clone());
            }
        }
    }
}
