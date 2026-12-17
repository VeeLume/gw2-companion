//! What the GW2 wiki knows and the official API does not.
//!
//! The API has items, recipes and prices, but not where an item can be bought and for what,
//! what a container holds and how often, or what a key opens. The wiki has all of it, partly
//! as Semantic MediaWiki data and partly as page text. This crate is that knowledge as one
//! [`Dataset`]: typed, versioned ([`FORMAT_VERSION`]) and serialisable, so it can be built
//! once and shipped as a file (decision: the app gets wiki data as a published data file,
//! built by a scheduled generator, never by querying the wiki itself).
//!
//! The dataset keeps the wiki's own names (page titles) and resolves them to game ids
//! through [`Dataset::items`]; it records what the wiki says and leaves valuing it to the
//! caller. Its parts:
//!
//! - [`Offer`]: everything any vendor sells, with every cost, limit and requirement.
//! - [`Container`]: what an item container can hold (guaranteed, a choice or a chance).
//! - [`DropTable`]: measured openings from the wiki's drop rate pages, the only public
//!   source of how often a container gives what.
//! - [`WorldObject`]: chests in the world that a key (a wallet currency) opens.
//! - [`TrackReward`], [`AchievementReward`]: other ways an item is obtained.
//!
//! The `generate-wiki-data` binary (feature `generate`) builds it; [`parse`] holds the
//! page-text parsers it uses, kept here so they are tested without the network.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub mod parse;

/// Version of the dataset format. Bumped on any breaking change to the types below.
pub const FORMAT_VERSION: u32 = 1;

/// Everything the dataset holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dataset {
    /// [`FORMAT_VERSION`] of the writer.
    pub format: u32,
    pub source: Source,
    /// Every item page on the wiki with its game ids (a page can stand for several
    /// variants of one item). All item names elsewhere in the dataset are these pages.
    pub items: BTreeMap<String, Vec<u32>>,
    pub offers: Vec<Offer>,
    pub containers: Vec<Container>,
    pub drop_tables: Vec<DropTable>,
    pub objects: Vec<WorldObject>,
    pub track_rewards: Vec<TrackReward>,
    pub achievement_rewards: Vec<AchievementReward>,
}

/// Where and when the data came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// The wiki it was read from.
    pub url: String,
    /// Licence and attribution notice for the wiki data.
    pub license: String,
    /// When the generator finished, RFC 3339.
    pub fetched: String,
    /// The game build (`/v2/build`) at that time.
    pub game_build: u32,
}

/// One vendor offer: an item, what it costs, and the limits on buying it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    /// The wiki subobject (`"Miyani#vendor16"`), to find the offer again.
    pub wiki: String,
    /// The item page sold.
    pub item: String,
    /// How many items one purchase gives.
    pub quantity: u32,
    pub costs: Vec<Cost>,
    pub vendors: Vec<String>,
    pub locations: Vec<String>,
    /// The offer no longer exists in the game (the wiki keeps it for reference).
    pub historical: bool,
    pub weekly_cap: Option<u32>,
    pub daily_cap: Option<u32>,
    /// Conditions as the wiki words them ("the festival [[Lunar New Year]]"), unchecked.
    pub requirements: Vec<String>,
}

/// One part of an offer's price.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cost {
    pub amount: u64,
    pub payment: Payment,
}

/// What a cost is paid in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Payment {
    /// Copper.
    Coin,
    /// A wallet currency, by its `/v2/currencies` id.
    Currency { id: u32, name: String },
    /// An item page (resolve with [`Dataset::items`]).
    Item { name: String },
    /// A name the generator could resolve to neither (kept, never dropped).
    Unresolved { name: String },
}

/// What an item container can hold, by the wiki's contents lists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    /// The container's item page.
    pub name: String,
    pub contents: Vec<Content>,
}

/// One entry of a container's contents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Content {
    /// An item page, or a reward that is no item ("World Experience"): check [`Dataset::items`].
    pub item: String,
    pub chance: Chance,
    pub amount: Amount,
}

/// How certain a content is. The wiki gives no rates here: see [`DropTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Chance {
    Guaranteed,
    /// The player picks one of the container's choices.
    Choice,
    Chance,
}

/// A quantity as the wiki gives it: one number or a range.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Amount {
    pub min: f64,
    pub max: f64,
}

impl Amount {
    pub const ONE: Amount = Amount { min: 1.0, max: 1.0 };

    /// The middle of the range.
    pub fn mean(&self) -> f64 {
        (self.min + self.max) / 2.0
    }
}

/// One table of a drop rate page: players' recorded openings, summed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropTable {
    /// The page (`"Heavy Crafting Bag/Drop rate"`).
    pub page: String,
    /// What was opened: the page's base name (`"Heavy Crafting Bag"`).
    pub container: String,
    /// The table's own title, when a page has several (variants, levels).
    pub title: String,
    /// How many were opened, over all recorded rows.
    pub opened: f64,
    /// Item page (or reward name) to the total received over those openings.
    pub received: BTreeMap<String, f64>,
}

impl DropTable {
    /// Expected amount of `item` per opening.
    pub fn per_opening(&self, item: &str) -> f64 {
        self.received.get(item).map_or(0.0, |n| n / self.opened)
    }
}

/// A chest or node in the world that a key opens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldObject {
    /// The object's page (`"Lost Bandit Chest"`).
    pub name: String,
    /// What opening it takes (`"Bandit Skeleton Key"`).
    pub tools: Vec<String>,
    /// From the page's free-form "Contents" list.
    pub contents: Vec<ObjectContent>,
}

/// One entry of a world object's contents list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectContent {
    pub item: String,
    pub amount: Amount,
    pub chance: ObjectChance,
}

/// How a world object's content is given. Pages give no rates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ObjectChance {
    Guaranteed,
    /// Listed under a "chance" line, without a rate.
    Chance,
    /// One of `count` drawn from the group `group` ("3 of the following"); the pages
    /// do not say how likely each member is.
    Pick {
        group: u32,
        count: Amount,
    },
}

/// An item on a reward track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackReward {
    pub track: String,
    pub item: String,
    pub game_modes: Vec<String>,
    /// Position on the track.
    pub position: Option<u32>,
    pub quantity: Option<u32>,
}

/// An item an achievement gives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AchievementReward {
    pub achievement: String,
    pub achievement_id: Option<u32>,
    pub item: String,
}

/// A dataset file could not be read.
#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
    /// Written by a different [`FORMAT_VERSION`].
    Format {
        found: u32,
        expected: u32,
    },
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "could not read the wiki data: {e}"),
            LoadError::Json(e) => write!(f, "the wiki data is damaged: {e}"),
            LoadError::Format { found, expected } => write!(
                f,
                "the wiki data has format {found}, this version reads format {expected}"
            ),
        }
    }
}

impl std::error::Error for LoadError {}

impl Dataset {
    /// Read a dataset written by the generator.
    pub fn from_slice(bytes: &[u8]) -> Result<Dataset, LoadError> {
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        let header: Header = serde_json::from_slice(bytes).map_err(LoadError::Json)?;
        if header.format != FORMAT_VERSION {
            return Err(LoadError::Format {
                found: header.format,
                expected: FORMAT_VERSION,
            });
        }
        serde_json::from_slice(bytes).map_err(LoadError::Json)
    }

    pub fn load(path: &Path) -> Result<Dataset, LoadError> {
        Dataset::from_slice(&std::fs::read(path).map_err(LoadError::Io)?)
    }

    /// Game ids of an item page; empty for a name that is no item.
    pub fn item_ids(&self, page: &str) -> &[u32] {
        self.items.get(page).map_or(&[], Vec::as_slice)
    }
}
