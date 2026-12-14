//! The dashboard: the account, its wallet and its material storage at a glance.

use std::collections::HashMap;

use gw2_api::Coin;
use gw2_api::endpoints::account::{Account, MaterialEntry, WalletEntry};
use gw2_api::endpoints::currencies::Currency;
use gw2_api::endpoints::materials::MaterialCategory;

#[derive(Clone, Debug, PartialEq)]
pub struct Dashboard {
    pub account: AccountSummary,
    pub wallet: Vec<WalletLine>,
    pub materials: MaterialsSummary,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountSummary {
    pub name: String,
    /// Daily plus monthly achievement points (`progression`).
    pub achievement_points: Option<u32>,
    pub wvw_rank: Option<u32>,
    pub fractal_level: Option<u32>,
    pub hours_played: u64,
    pub commander: bool,
}

impl AccountSummary {
    pub fn from_account(account: &Account) -> Self {
        let ap = match (account.daily_ap, account.monthly_ap) {
            (None, None) => None,
            (d, m) => Some(d.unwrap_or(0) + m.unwrap_or(0)),
        };
        Self {
            name: account.name.clone(),
            achievement_points: ap,
            wvw_rank: account.wvw.as_ref().and_then(|w| w.rank),
            fractal_level: account.fractal_level,
            hours_played: account.age / 3600,
            commander: account.commander,
        }
    }
}

/// One currency the account holds.
#[derive(Clone, Debug, PartialEq)]
pub struct WalletLine {
    pub name: String,
    pub value: i64,
    /// Currency 1 is coin: shown as gold, silver and copper.
    pub coin: Option<Coin>,
    order: u32,
}

impl WalletLine {
    /// The value as the game shows it: `12g 03s 07c` for coin, digits otherwise.
    pub fn display(&self) -> String {
        match self.coin {
            Some(coin) => coin.to_string(),
            None => group_thousands(self.value),
        }
    }
}

/// Held currencies in the game's wallet order; unknown ids keep their number as name.
pub fn wallet_lines(entries: &[WalletEntry], currencies: &[Currency]) -> Vec<WalletLine> {
    let by_id: HashMap<u32, &Currency> = currencies.iter().map(|c| (c.id.0, c)).collect();
    let mut lines: Vec<WalletLine> = entries
        .iter()
        .filter(|e| e.value != 0)
        .map(|e| {
            let currency = by_id.get(&e.id.0);
            WalletLine {
                name: currency.map_or_else(|| format!("Currency {}", e.id.0), |c| c.name.clone()),
                value: e.value,
                coin: (e.id.0 == 1).then_some(Coin(e.value)),
                order: currency.map_or(u32::MAX, |c| c.order),
            }
        })
        .collect();
    lines.sort_by_key(|l| (l.order, l.name.clone()));
    lines
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialsSummary {
    /// Items across all stacks.
    pub total: u64,
    /// Material kinds with at least one item.
    pub kinds: usize,
    /// Per storage category, in storage order.
    pub categories: Vec<CategoryLine>,
    /// The largest stacks, named.
    pub largest: Vec<MaterialLine>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CategoryLine {
    pub name: String,
    pub kinds: usize,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLine {
    pub name: String,
    pub count: u32,
}

/// How many of the largest stacks the dashboard names.
pub const LARGEST: usize = 10;

/// Summarise material storage; `names` maps item ids to names for the largest stacks.
pub fn materials_summary(
    entries: &[MaterialEntry],
    categories: &[MaterialCategory],
    names: &HashMap<u32, String>,
) -> MaterialsSummary {
    let held: Vec<&MaterialEntry> = entries.iter().filter(|e| e.count > 0).collect();
    let mut by_category: HashMap<u32, (usize, u64)> = HashMap::new();
    for entry in &held {
        let slot = by_category.entry(entry.category.0).or_default();
        slot.0 += 1;
        slot.1 += u64::from(entry.count);
    }
    let mut ordered: Vec<&MaterialCategory> = categories.iter().collect();
    ordered.sort_by_key(|c| c.order);
    let categories = ordered
        .into_iter()
        .filter_map(|c| {
            let (kinds, total) = by_category.get(&c.id.0).copied()?;
            Some(CategoryLine {
                name: c.name.clone(),
                kinds,
                total,
            })
        })
        .collect();
    MaterialsSummary {
        total: held.iter().map(|e| u64::from(e.count)).sum(),
        kinds: held.len(),
        categories,
        largest: largest_stacks(&held)
            .into_iter()
            .map(|e| MaterialLine {
                name: names
                    .get(&e.id.0)
                    .cloned()
                    .unwrap_or_else(|| format!("Item {}", e.id.0)),
                count: e.count,
            })
            .collect(),
    }
}

/// The item ids of the [`LARGEST`] biggest stacks, to look their names up.
pub fn largest_ids(entries: &[MaterialEntry]) -> Vec<gw2_api::endpoints::items::ItemId> {
    let held: Vec<&MaterialEntry> = entries.iter().filter(|e| e.count > 0).collect();
    largest_stacks(&held)
        .into_iter()
        .map(|e| gw2_api::endpoints::items::ItemId(e.id.0))
        .collect()
}

/// The [`LARGEST`] biggest stacks, biggest first.
pub fn largest_stacks<'a>(held: &[&'a MaterialEntry]) -> Vec<&'a MaterialEntry> {
    let mut stacks = held.to_vec();
    stacks.sort_by(|a, b| b.count.cmp(&a.count).then(a.id.0.cmp(&b.id.0)));
    stacks.truncate(LARGEST);
    stacks
}

/// `1234567` → `1,234,567`.
pub fn group_thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1_000), "1,000");
        assert_eq!(group_thousands(-1_234_567), "-1,234,567");
    }

    fn json<T: serde::de::DeserializeOwned>(s: &str) -> T {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn wallet_orders_by_the_game_and_formats_coin() {
        let entries: Vec<WalletEntry> =
            json(r#"[{"id":2,"value":5000},{"id":1,"value":120307},{"id":3,"value":0}]"#);
        let currencies: Vec<Currency> = json(
            r#"[{"id":1,"name":"Coin","description":"","icon":"","order":101},
                {"id":2,"name":"Karma","description":"","icon":"","order":102}]"#,
        );
        let lines = wallet_lines(&entries, &currencies);
        let shown: Vec<(String, String)> = lines
            .iter()
            .map(|l| (l.name.clone(), l.display()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Coin".into(), "12g 03s 07c".into()),
                ("Karma".into(), "5,000".into())
            ]
        );
    }

    #[test]
    fn materials_group_by_category_and_name_the_largest() {
        let entries: Vec<MaterialEntry> = json(
            r#"[{"id":10,"category":5,"count":250},{"id":11,"category":5,"count":0},
                {"id":12,"category":6,"count":1000},{"id":13,"category":6,"count":3}]"#,
        );
        let categories: Vec<MaterialCategory> = json(
            r#"[{"id":6,"name":"Basic Crafting","items":[12,13],"order":1},
                {"id":5,"name":"Cooking","items":[10,11],"order":0}]"#,
        );
        let names = HashMap::from([(12, "Mithril Ore".to_string())]);
        let summary = materials_summary(&entries, &categories, &names);
        assert_eq!(summary.total, 1253);
        assert_eq!(summary.kinds, 3);
        assert_eq!(
            summary.categories[0],
            CategoryLine {
                name: "Cooking".into(),
                kinds: 1,
                total: 250
            }
        );
        assert_eq!(
            summary.largest[0],
            MaterialLine {
                name: "Mithril Ore".into(),
                count: 1000
            }
        );
        assert_eq!(summary.largest[1].name, "Item 10");
    }
}
