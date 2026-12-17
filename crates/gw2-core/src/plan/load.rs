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

use super::{Book, Buying, Catalog, Holdings, Level, Market, Plan, Settings, Skipped, plan};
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

/// Plan `count` of `goal` from where the account stands.
pub(crate) async fn prepare(
    public: &Gw2Client<Unauthenticated>,
    auth: Option<&Gw2Client<Authenticated>>,
    catalog: &Catalog,
    wiki: bool,
    goal: ItemId,
    count: u64,
    buying: Buying,
) -> Result<Planned, Error> {
    let reach: Vec<ItemId> = catalog.reachable(&goal).into_iter().collect();
    let items = public.items();
    let items = items.get_many(reach).await?;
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
    let (holdings, unread) = match auth {
        Some(client) => holdings(client).await,
        None => (Holdings::default(), Vec::new()),
    };
    let settings = Settings {
        craft_always,
        buying,
        ..Settings::default()
    };
    let plan = plan(&goal, count, catalog, &market, &holdings, &settings);
    Ok(Planned {
        plan,
        names,
        account: auth.is_some(),
        unread,
        wiki,
        skipped: catalog.skipped.clone(),
    })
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
/// bags and the wallet. A part the key cannot read is named in the second value and counts
/// as empty, so a key without `characters` still plans.
async fn holdings(client: &Gw2Client<Authenticated>) -> (Holdings, Vec<&'static str>) {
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
    (
        Holdings {
            items: held,
            wallet,
            ..Holdings::default()
        },
        unread,
    )
}

fn skip(unread: &mut Vec<&'static str>, part: &'static str, error: &gw2_api::Gw2ApiError) {
    tracing::warn!(part, %error, "holdings: could not read this part of the account");
    unread.push(part);
}
