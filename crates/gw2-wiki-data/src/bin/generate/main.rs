//! Build the wiki dataset: `cargo run -p gw2-wiki-data --features generate --bin generate-wiki-data`
//!
//! Options: `--out <file>` (default `target/wiki-data/wiki-data.json`), `--cache <dir>`,
//! `--max-requests <n>` (new wiki questions before the run stops; default 15,000, a first
//! build needs about 4,000), `--refresh`
//! (ask again, overwriting cached answers).
//!
//! The cache lives outside `target/` (`%LOCALAPPDATA%\Veelume\gw2-wiki-data\cache`, beside
//! gw2-api's machine-wide store), so `cargo clean` does not throw away a build's questions and
//! every checkout shares it. CI passes its own `--cache`.
//!
//! A first build asks the wiki a few thousand questions (about half an hour, politely paced);
//! every answer is cached, so a rerun takes seconds and only new questions reach the wiki.
//! Names are checked against the wiki's item pages and the official API's currencies; what
//! resolves to neither is kept as [`Payment::Unresolved`] and counted in the summary.

mod wiki;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use gw2_api::Gw2Client;
use gw2_wiki_data::{
    AchievementReward, Chance, Container, Content, Cost, Dataset, DropTable, FORMAT_VERSION, Offer,
    Payment, Source, TrackReward, WorldObject, parse,
};

use wiki::{Wiki, flag, numbers, pages, texts};

const LICENSE: &str = "Data compiled by the contributors of the Guild Wars 2 Wiki \
(https://wiki.guildwars2.com), wiki content under GFDL 1.3. Game data \u{a9} ArenaNet.";

#[tokio::main]
async fn main() -> Result<()> {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/wiki-data");
    let cache_default = std::env::var_os("LOCALAPPDATA")
        .map(|d| {
            PathBuf::from(d)
                .join("Veelume")
                .join("gw2-wiki-data")
                .join("cache")
        })
        .unwrap_or_else(|| target.join("cache"));
    let (mut out, mut cache, mut refresh) = (target.join("wiki-data.json"), cache_default, false);
    let mut budget: u64 = 15_000;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = args.next().context("--out needs a file")?.into(),
            "--cache" => cache = args.next().context("--cache needs a folder")?.into(),
            "--refresh" => refresh = true,
            "--max-requests" => {
                budget = args
                    .next()
                    .context("--max-requests needs a number")?
                    .parse()
                    .context("--max-requests needs a number")?
            }
            other => bail!("unknown option {other}"),
        }
    }
    let mut wiki = Wiki::new(cache, refresh, budget)?;

    let api = Gw2Client::new();
    let game_build = api.build().get().await.context("GET /v2/build")?.id;
    let currencies: HashMap<String, u32> = api
        .currencies()
        .all()
        .await
        .context("GET /v2/currencies")?
        .into_iter()
        .map(|c| (c.name, c.id.0))
        .collect();
    eprintln!("api: build {game_build}, {} currencies", currencies.len());

    let items = items(&mut wiki).await?;
    eprintln!("items: {} pages", items.len());
    let offers = offers(&mut wiki, &items, &currencies).await?;
    eprintln!("offers: {}", offers.len());
    let containers = containers(&mut wiki).await?;
    eprintln!("containers: {}", containers.len());
    let drop_tables = drop_tables(&mut wiki).await?;
    eprintln!("drop tables: {}", drop_tables.len());
    let objects = objects(&mut wiki).await?;
    eprintln!("world objects: {}", objects.len());
    let track_rewards = track_rewards(&mut wiki).await?;
    eprintln!("reward track items: {}", track_rewards.len());
    let achievement_rewards = achievement_rewards(&mut wiki).await?;
    eprintln!("achievement rewards: {}", achievement_rewards.len());

    let dataset = Dataset {
        format: FORMAT_VERSION,
        source: Source {
            url: wiki::URL.to_string(),
            license: LICENSE.to_string(),
            fetched: chrono::Utc::now().to_rfc3339(),
            game_build,
        },
        items,
        offers,
        containers,
        drop_tables,
        objects,
        track_rewards,
        achievement_rewards,
    };
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&out, serde_json::to_vec(&dataset)?)
        .with_context(|| format!("write {}", out.display()))?;
    summary(&dataset);
    for gap in &wiki.gaps {
        eprintln!("incomplete: {gap}");
    }
    eprintln!(
        "wrote {} ({} KB); wiki: {} questions asked, {} from the cache",
        out.display(),
        std::fs::metadata(&out)?.len() / 1024,
        wiki.asked,
        wiki.from_cache
    );
    Ok(())
}

/// Every item page with its game ids.
async fn items(wiki: &mut Wiki) -> Result<BTreeMap<String, Vec<u32>>> {
    let r = wiki
        // Item ids stay below 200,000 (the highest was 110,965 in December 2026; the count check catches any beyond); a range of
        // 5,000 ids holds fewer pages than the wiki's 5,500-result cap.
        .ask_ranges(
            "[[Has context::Item]][[Has game id::+]]",
            "|?Has game id",
            "Has game id",
            5_000,
            200_000,
        )
        .await
        .context("item pages")?;
    Ok(r.into_iter()
        .map(|(page, p)| {
            let mut ids: Vec<u32> = numbers(&p, "Has game id")
                .into_iter()
                .map(|n| n as u32)
                .collect();
            ids.sort_unstable();
            ids.dedup();
            (page, ids)
        })
        .collect())
}

/// Every vendor offer, current and historical.
async fn offers(
    wiki: &mut Wiki,
    items: &BTreeMap<String, Vec<u32>>,
    currencies: &HashMap<String, u32>,
) -> Result<Vec<Offer>> {
    let printouts = "|?Sells item|?Has item cost|?Has vendor|?Located in|?Has item quantity|?Is historical\
|?Has availability|?Has weekly purchase cap|?Has daily purchase cap|?Has requirement";
    let r = wiki
        .ask_split("[[Has item cost::+]]", printouts, "Sells item")
        .await
        .context("vendor offers")?;
    let mut out = Vec::new();
    for (subject, p) in r {
        let costs: Vec<Cost> = p["Has item cost"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|rec| {
                let amount = numbers(&rec["Has item value"], "item").first().copied()?;
                let name = texts(&rec["Has item currency"], "item")
                    .into_iter()
                    .next()?;
                Some(Cost {
                    amount: amount as u64,
                    payment: payment(&name, items, currencies),
                })
            })
            .collect();
        let historical = flag(&p, "Is historical") == Some(true)
            || texts(&p, "Has availability")
                .iter()
                .any(|a| a == "Historical");
        let first = |k: &str| numbers(&p, k).first().map(|n| *n as u32);
        for item in pages(&p, "Sells item") {
            out.push(Offer {
                wiki: subject.clone(),
                item,
                quantity: first("Has item quantity").unwrap_or(1),
                costs: costs.clone(),
                vendors: pages(&p, "Has vendor"),
                locations: pages(&p, "Located in"),
                historical,
                weekly_cap: first("Has weekly purchase cap"),
                daily_cap: first("Has daily purchase cap"),
                requirements: texts(&p, "Has requirement"),
            });
        }
    }
    Ok(out)
}

/// What a cost names: coin, a wallet currency (also in the plural: "65 Trade Contracts"), an
/// item page, or neither.
fn payment(
    name: &str,
    items: &BTreeMap<String, Vec<u32>>,
    currencies: &HashMap<String, u32>,
) -> Payment {
    if name == "Coin" {
        return Payment::Coin;
    }
    let singular = [
        name,
        name.strip_suffix('s').unwrap_or(""),
        name.strip_suffix("es").unwrap_or(""),
    ];
    if let Some((n, id)) = singular
        .iter()
        .find_map(|n| currencies.get(*n).map(|id| (*n, *id)))
    {
        return Payment::Currency {
            id,
            name: n.to_string(),
        };
    }
    if items.contains_key(name) {
        return Payment::Item {
            name: name.to_string(),
        };
    }
    Payment::Unresolved {
        name: name.to_string(),
    }
}

/// What every item container can hold.
async fn containers(wiki: &mut Wiki) -> Result<Vec<Container>> {
    let printouts =
        "|?Contained in|?Contains item|?Has contained item chance|?Has contained item quantity";
    let r = wiki
        .ask_split("[[Contained in::+]]", printouts, "Contained in")
        .await
        .context("container contents")?;
    let mut by_box: BTreeMap<String, Vec<Content>> = BTreeMap::new();
    for p in r.values() {
        let chance = match texts(p, "Has contained item chance")
            .first()
            .map(String::as_str)
        {
            Some("Guaranteed") => Chance::Guaranteed,
            Some("Choice") => Chance::Choice,
            _ => Chance::Chance,
        };
        let amount = texts(p, "Has contained item quantity")
            .first()
            .map_or(gw2_wiki_data::Amount::ONE, |q| parse::amount(q));
        for container in pages(p, "Contained in") {
            for item in pages(p, "Contains item") {
                by_box.entry(container.clone()).or_default().push(Content {
                    item,
                    chance,
                    amount,
                });
            }
        }
    }
    Ok(by_box
        .into_iter()
        .map(|(name, contents)| Container { name, contents })
        .collect())
}

/// The drop rate pages' tables. The category lists them all; the grandtotal property is set on
/// about half. Archives and dated subpages are left out.
async fn drop_tables(wiki: &mut Wiki) -> Result<Vec<DropTable>> {
    let mut pages_: BTreeSet<String> = wiki.category("Drop rates").await?.into_iter().collect();
    pages_.extend(
        wiki.ask("[[Has drop rate grandtotal::+]]")
            .await?
            .into_keys(),
    );
    let mut out = Vec::new();
    for page in pages_ {
        let Some((base, sub)) = page.split_once('/') else {
            continue;
        };
        if !matches!(sub.to_lowercase().as_str(), "drop rate" | "drop research") {
            continue;
        }
        let Some(text) = wiki.wikitext(&page).await? else {
            continue;
        };
        for t in parse::drop_tables(&text) {
            out.push(DropTable {
                page: page.clone(),
                container: base.to_string(),
                title: t.title,
                opened: t.opened,
                received: t.received,
            });
        }
    }
    Ok(out)
}

/// World objects that need a tool or key, with their pages' contents lists.
async fn objects(wiki: &mut Wiki) -> Result<Vec<WorldObject>> {
    let r = wiki
        .ask("[[Has tool requirement::+]]|?Has tool requirement")
        .await
        .context("world objects")?;
    let mut out = Vec::new();
    for (name, p) in r {
        let tools = pages(&p, "Has tool requirement");
        let contents = match wiki.wikitext(&name).await? {
            Some(text) => parse::object_contents(&text),
            None => Vec::new(),
        };
        out.push(WorldObject {
            name,
            tools,
            contents,
        });
    }
    Ok(out)
}

async fn track_rewards(wiki: &mut Wiki) -> Result<Vec<TrackReward>> {
    let printouts = "|?Has reward track item|?Has reward track item game mode|?Has reward track item number\
|?Has reward track item quantity";
    let r = wiki
        .ask_split(
            "[[Has reward track item::+]]",
            printouts,
            "Has reward track item",
        )
        .await
        .context("reward tracks")?;
    let mut out = Vec::new();
    for (subject, p) in r {
        let track = subject.split('#').next().unwrap_or(&subject).to_string();
        let first = |k: &str| numbers(&p, k).first().map(|n| *n as u32);
        for item in pages(&p, "Has reward track item") {
            out.push(TrackReward {
                track: track.clone(),
                item,
                game_modes: texts(&p, "Has reward track item game mode"),
                position: first("Has reward track item number"),
                quantity: first("Has reward track item quantity"),
            });
        }
    }
    Ok(out)
}

async fn achievement_rewards(wiki: &mut Wiki) -> Result<Vec<AchievementReward>> {
    let r = wiki
        .ask("[[Gives item::+]][[Has context::Achievement]]|?Gives item|?Has game id|?Has canonical name")
        .await
        .context("achievement rewards")?;
    let mut out = Vec::new();
    for (subject, p) in r {
        let achievement = texts(&p, "Has canonical name")
            .into_iter()
            .next()
            .unwrap_or_else(|| subject.split('#').next().unwrap_or(&subject).to_string());
        let achievement_id = numbers(&p, "Has game id").first().map(|n| *n as u32);
        for item in pages(&p, "Gives item") {
            out.push(AchievementReward {
                achievement: achievement.clone(),
                achievement_id,
                item,
            });
        }
    }
    Ok(out)
}

/// What the dataset holds, and what did not resolve.
fn summary(d: &Dataset) {
    let current = d.offers.iter().filter(|o| !o.historical).count();
    let mut unresolved: BTreeMap<&str, usize> = BTreeMap::new();
    for c in d.offers.iter().flat_map(|o| &o.costs) {
        if let Payment::Unresolved { name } = &c.payment {
            *unresolved.entry(name).or_default() += 1;
        }
    }
    let rows: usize = d.containers.iter().map(|c| c.contents.len()).sum();
    let opened: f64 = d.drop_tables.iter().map(|t| t.opened).sum();
    let with_contents = d.objects.iter().filter(|o| !o.contents.is_empty()).count();
    eprintln!(
        "summary: {} item pages; {} offers ({current} current); {} containers ({rows} rows); {} drop tables \
({opened:.0} openings); {} objects ({with_contents} with contents); {} track items; {} achievement rewards",
        d.items.len(),
        d.offers.len(),
        d.containers.len(),
        d.drop_tables.len(),
        d.objects.len(),
        d.track_rewards.len(),
        d.achievement_rewards.len()
    );
    let mut top: Vec<_> = unresolved.into_iter().collect();
    top.sort_by_key(|t| std::cmp::Reverse(t.1));
    eprintln!(
        "unresolved cost names: {} (most used: {:?})",
        top.len(),
        &top[..top.len().min(10)]
    );
}
