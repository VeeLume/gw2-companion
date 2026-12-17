//! What a plan needs from the API: the catalog's recipes, the details and prices of every
//! item a plan may touch, and the account's holdings. Run on the [`Companion`]'s worker.
//!
//! [`Companion`]: crate::Companion

use std::collections::{HashMap, HashSet};

use gw2_api::common::{ItemFlag, Rarity};
use gw2_api::endpoints::currencies::CurrencyId;
use gw2_api::endpoints::items::ItemId;
use gw2_api::{Authenticated, Gw2Client, Unauthenticated};
use gw2_wiki_data::Dataset;

use gw2_api::endpoints::commerce::ListingEntry;

use gw2_db::Database;
use gw2_db::models::plans;

use super::saved::demands_from_json;
use super::{
    Account, Book, Buying, Catalog, Change, Holdings, Level, Market, OpenOrder, Plan, Replanned,
    Rules, SavedPlan, SavedPlanState, Settings, Skipped, plan, replan,
};
use crate::Error;

/// Mystic Clover: the wiki's drop research puts the one-of-each forge combine at about
/// 0.31 clovers per attempt.
const CLOVER: u32 = 19675;
const CLOVER_PER_ATTEMPT: f64 = 0.31;

/// A plan with what the views need around it.
#[derive(Debug, Clone)]
pub struct Planned {
    pub plan: Plan,
    /// Names of every item in the plan.
    pub names: HashMap<ItemId, String>,
    /// Whether stock and wallet came from an account (no key: everything is bought).
    pub account: bool,
    /// Parts of the account the key could not read; they count as empty.
    pub unread: Vec<&'static str>,
    /// Whether the wiki's vendor offers were known; without them vendor routes are missing.
    pub wiki: bool,
    /// What the catalog's sources held that it could not use.
    pub skipped: Skipped,
}

/// The catalog from the official recipes, the Mystic Forge data and, when loaded, the wiki.
pub(crate) async fn catalog(
    public: &Gw2Client<Unauthenticated>,
    wiki: Option<&Dataset>,
) -> Result<Catalog, Error> {
    let recipes = public.recipes();
    let recipes = recipes.all().await?;
    let mut catalog = Catalog::new();
    catalog.add_recipes(&recipes);
    catalog.add_forge(
        gw2_mystic_forge::recipes(),
        &HashMap::from([(CLOVER, CLOVER_PER_ATTEMPT)]),
    );
    if let Some(wiki) = wiki {
        catalog.add_offers(wiki);
    }
    tracing::info!(
        recipes = recipes.len(),
        wiki = wiki.is_some(),
        skipped = ?catalog.skipped.recipes,
        "planner catalog built"
    );
    Ok(catalog)
}

/// What plans need from the API besides the catalog.
pub(crate) struct Inputs {
    pub market: Market,
    /// Without open orders: which of them a plan may use is for saved plans to say.
    pub holdings: Holdings,
    /// The account's open buy orders.
    pub orders: Vec<OpenOrder>,
    pub names: HashMap<ItemId, String>,
    /// Legendaries: crafted inside a goal even where a copy is for sale.
    pub craft_always: HashSet<ItemId>,
    /// Parts of the account the key could not read.
    pub unread: Vec<&'static str>,
}

/// Details and order books of every item the goals may touch, and the account's holdings.
pub(crate) async fn inputs(
    public: &Gw2Client<Unauthenticated>,
    auth: Option<&Gw2Client<Authenticated>>,
    catalog: &Catalog,
    goals: &[ItemId],
) -> Result<Inputs, Error> {
    let reach: HashSet<ItemId> = goals.iter().flat_map(|g| catalog.reachable(g)).collect();
    let items = public.items();
    let items = items
        .get_many(reach.into_iter().collect::<Vec<_>>())
        .await?;
    let mut names = HashMap::new();
    let mut craft_always = HashSet::new();
    let mut tradeable = Vec::new();
    for item in items {
        if item.rarity == Rarity::Legendary {
            craft_always.insert(item.id.clone());
        }
        let bound = item
            .flags
            .iter()
            .any(|f| matches!(f, ItemFlag::AccountBound | ItemFlag::SoulbindOnAcquire));
        if !bound {
            tradeable.push(item.id.clone());
        }
        names.insert(item.id, item.name);
    }
    let market = market(public, tradeable).await?;
    let (holdings, orders, unread) = match auth {
        Some(client) => holdings(client).await,
        None => (Holdings::default(), Vec::new(), Vec::new()),
    };
    Ok(Inputs {
        market,
        holdings,
        orders,
        names,
        craft_always,
        unread,
    })
}

/// Plan `count` of `item` from where the account stands, without saving it. The item is
/// made, even where a copy is for sale: this answers what making it takes.
pub(crate) async fn prepare(
    public: &Gw2Client<Unauthenticated>,
    auth: Option<&Gw2Client<Authenticated>>,
    catalog: &Catalog,
    wiki: bool,
    item: ItemId,
    count: u64,
    buying: Buying,
) -> Result<Planned, Error> {
    let inputs = inputs(public, auth, catalog, std::slice::from_ref(&item)).await?;
    let mut craft_always = inputs.craft_always;
    craft_always.insert(item.clone());
    let settings = Settings {
        craft_always,
        buying,
        ..Settings::default()
    };
    let plan = plan(
        &[(item, count)],
        catalog,
        &inputs.market,
        &inputs.holdings,
        &settings,
    );
    Ok(Planned {
        plan,
        names: inputs.names,
        account: auth.is_some(),
        unread: inputs.unread,
        wiki,
        skipped: catalog.skipped.clone(),
    })
}

/// The saved plans planned again.
#[derive(Debug, Clone)]
pub struct SavedPlans {
    /// In the player's order.
    pub plans: Vec<SavedPlanned>,
    /// Names of every item in the plans.
    pub names: HashMap<ItemId, String>,
    /// Whether stock and wallet came from an account.
    pub account: bool,
    /// Parts of the account the key could not read; they count as empty.
    pub unread: Vec<&'static str>,
    /// Whether the wiki's vendor offers were known.
    pub wiki: bool,
    pub skipped: Skipped,
}

/// One saved plan planned again.
#[derive(Debug, Clone)]
pub struct SavedPlanned {
    pub id: i64,
    pub demands: Vec<(ItemId, u64)>,
    pub plan: Plan,
    /// Pins, exclusions and ticks as the player set them.
    pub state: SavedPlanState,
    /// The switch this plan made, if it made one.
    pub change: Option<Change>,
}

/// The saved plans, in the player's order.
pub(crate) fn saved_plans(db: &Database) -> Result<Vec<SavedPlan>, Error> {
    plans::list(db)?
        .into_iter()
        .map(|row| {
            let unreadable =
                |e: serde_json::Error| Error::SavedPlan(format!("plan {}: {e}", row.id));
            Ok(SavedPlan {
                id: row.id,
                created: row.created_at,
                demands: demands_from_json(&row.demands).map_err(unreadable)?,
                state: SavedPlanState::from_json(&row.state).map_err(unreadable)?,
            })
        })
        .collect()
}

/// Plan the saved plans again, and what to save of them.
pub(crate) async fn replan_saved(
    public: &Gw2Client<Unauthenticated>,
    auth: Option<&Gw2Client<Authenticated>>,
    catalog: &Catalog,
    wiki: bool,
    saved: Vec<SavedPlan>,
    buying: Buying,
    now: i64,
) -> Result<(SavedPlans, Vec<Replanned>, HashMap<ItemId, u64>), Error> {
    let items: Vec<ItemId> = saved
        .iter()
        .flat_map(|s| s.demands.iter().map(|(item, _)| item.clone()))
        .collect();
    let inputs = inputs(public, auth, catalog, &items).await?;
    let settings = Settings {
        craft_always: inputs.craft_always,
        buying,
        ..Settings::default()
    };
    let done = replan(
        &saved,
        catalog,
        &inputs.market,
        Account {
            holdings: &inputs.holdings,
            orders: &inputs.orders,
        },
        &settings,
        &Rules::default(),
        now,
    );
    let planned = SavedPlans {
        plans: saved
            .iter()
            .zip(&done)
            .map(|(one, r)| SavedPlanned {
                id: one.id,
                demands: one.demands.clone(),
                plan: r.plan.clone(),
                state: r.state.clone(),
                change: r.change.clone(),
            })
            .collect(),
        names: inputs.names,
        account: auth.is_some(),
        unread: inputs.unread,
        wiki,
        skipped: catalog.skipped.clone(),
    };
    Ok((planned, done, inputs.holdings.items))
}

/// Save what the plans remember, and their switches into their history.
pub(crate) fn save_replanned(db: &Database, done: &[Replanned]) -> Result<(), Error> {
    for r in done {
        plans::set_state(db, r.id, &r.state.to_json())?;
        if let Some(change) = &r.change {
            let text =
                serde_json::to_string(change).map_err(|e| Error::SavedPlan(e.to_string()))?;
            plans::add_change(db, r.id, change.at, &text)?;
        }
    }
    Ok(())
}

/// The order books of the tradeable items that have listings or buy orders.
async fn market(public: &Gw2Client<Unauthenticated>, ids: Vec<ItemId>) -> Result<Market, Error> {
    if ids.is_empty() {
        return Ok(Market::default());
    }
    let commerce = public.commerce();
    let listings = commerce.listings();
    let listings = listings.get_many(ids).await?;
    let levels = |entries: Vec<ListingEntry>| {
        entries
            .into_iter()
            .map(|e| Level {
                unit: e.unit_price,
                quantity: u64::from(e.quantity),
            })
            .collect()
    };
    Ok(Market {
        books: listings
            .into_iter()
            .map(|l| (l.id, Book::new(levels(l.sells), levels(l.buys))))
            .filter(|(_, book)| book.lowest_sell().is_some() || book.highest_buy().is_some())
            .collect(),
    })
}

/// Everything the account holds: bank, material storage, shared slots, every character's
/// bags, the wallet and what waits in the trading post's delivery box (its coin in the
/// wallet's coin); and the account's open buy orders. A part the key cannot read is named
/// in the last value and counts as empty, so a key without `characters` or `tradingpost`
/// still plans.
async fn holdings(
    client: &Gw2Client<Authenticated>,
) -> (Holdings, Vec<OpenOrder>, Vec<&'static str>) {
    let mut held: HashMap<ItemId, u64> = HashMap::new();
    let mut unread = Vec::new();
    let mut add = |id: ItemId, count: u32| *held.entry(id).or_default() += u64::from(count);
    let account = client.account();

    let bank = account.bank();
    match bank.get().await {
        Ok(slots) => slots.into_iter().flatten().for_each(|s| add(s.id, s.count)),
        Err(error) => skip(&mut unread, "bank", &error),
    }
    let materials = account.materials();
    match materials.get().await {
        Ok(entries) => entries.into_iter().for_each(|m| add(m.id, m.count)),
        Err(error) => skip(&mut unread, "material storage", &error),
    }
    let shared = account.inventory();
    match shared.get().await {
        Ok(slots) => slots.into_iter().flatten().for_each(|s| add(s.id, s.count)),
        Err(error) => skip(&mut unread, "shared inventory slots", &error),
    }
    let characters = client.characters();
    match characters.all().await {
        Ok(characters) => characters
            .into_iter()
            .flat_map(|c| c.bags)
            .flatten()
            .flat_map(|bag| bag.inventory)
            .flatten()
            .for_each(|s| add(s.id, s.count)),
        Err(error) => skip(&mut unread, "character bags", &error),
    }
    let mut wallet: HashMap<CurrencyId, u64> = HashMap::new();
    let entries = account.wallet();
    match entries.get().await {
        Ok(entries) => {
            for e in entries {
                *wallet.entry(e.id).or_default() += e.value.max(0) as u64;
            }
        }
        Err(error) => skip(&mut unread, "wallet", &error),
    }
    let commerce = client.commerce();
    let delivery = commerce.delivery();
    match delivery.get().await {
        Ok(delivery) => {
            delivery.items.into_iter().for_each(|i| add(i.id, i.count));
            *wallet.entry(CurrencyId(COIN)).or_default() += delivery.coins.0.max(0) as u64;
        }
        Err(error) => skip(&mut unread, "trading post delivery box", &error),
    }
    let transactions = commerce.transactions();
    let current = transactions.current();
    let orders = match current.buys().get().await {
        Ok(buys) => buys
            .into_iter()
            .map(|t| OpenOrder {
                id: t.id,
                item: t.item_id,
                units: u64::from(t.quantity),
                unit: t.price,
                created: t.created.timestamp(),
            })
            .collect(),
        Err(error) => {
            skip(&mut unread, "trading post buy orders", &error);
            Vec::new()
        }
    };
    (
        Holdings {
            items: held,
            wallet,
            ..Holdings::default()
        },
        orders,
        unread,
    )
}

/// The wallet's id for coin.
const COIN: u32 = 1;

fn skip(unread: &mut Vec<&'static str>, part: &'static str, error: &gw2_api::Gw2ApiError) {
    tracing::warn!(part, %error, "holdings: could not read this part of the account");
    unread.push(part);
}
