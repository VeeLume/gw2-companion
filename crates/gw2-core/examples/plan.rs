//! Plan an item from the command line, with the app's saved key and database:
//!
//! ```text
//! cargo run -p gw2-core --example plan -- <item id> [--count <n>] [--wiki <wiki-data.json>] [--no-account] [--patient]
//! ```
//!
//! For checking the planner against real data (and against other calculators). The key is
//! read from the app's database and sent only to the official API; it is never printed.

use std::path::PathBuf;

use gw2_api::endpoints::items::ItemId;
use gw2_core::Companion;
use gw2_core::plan::{Buying, Planned};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut goal = None;
    let mut count = 1;
    let mut wiki = None;
    let mut account = true;
    let mut buying = Buying::Instant;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--count" => count = args.next().ok_or("--count needs a number")?.parse()?,
            "--wiki" => wiki = Some(PathBuf::from(args.next().ok_or("--wiki needs a file")?)),
            "--no-account" => account = false,
            "--patient" => buying = Buying::Patient,
            id => goal = Some(id.parse::<u32>()?),
        }
    }
    let goal =
        goal.ok_or("usage: plan <item id> [--count n] [--wiki file] [--no-account] [--patient]")?;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let core = if account {
        let data = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
        Companion::open(
            &PathBuf::from(data)
                .join("icu.veelume.gw2companion")
                .join("gw2-companion.db"),
        )?
    } else {
        Companion::in_memory()?
    };
    if let Some(path) = wiki {
        let source = runtime.block_on(core.load_wiki_data(path))?;
        eprintln!("wiki data fetched {}", source.fetched);
    }
    let planned = runtime.block_on(core.plan(ItemId(goal), count, buying))?;
    print(&planned, &ItemId(goal));
    Ok(())
}

fn print(p: &Planned, goal: &ItemId) {
    let name = |id: &ItemId| {
        p.names
            .get(id)
            .cloned()
            .unwrap_or_else(|| format!("item {}", id.0))
    };
    let t = &p.plan.totals;
    println!("{}", name(goal));
    println!("  account used: {}", p.account);
    if !p.unread.is_empty() {
        println!("  not readable with this key: {}", p.unread.join(", "));
    }
    println!("  vendor offers known: {}", p.wiki);
    println!("  coin: {}", t.coin);
    println!("  held items used, at sell value: {}", t.held);
    println!("  leftovers sell for: {}", t.sold);
    println!("  cost in all: {}", t.cost());
    let mut buy: Vec<_> = t.buy.iter().map(|(id, n)| (name(id), *n)).collect();
    buy.sort();
    println!("  buy ({}):", buy.len());
    for (item, n) in buy {
        println!("    {n:>7}  {item}");
    }
    let mut orders: Vec<_> = t.orders.iter().map(|(id, n)| (name(id), *n)).collect();
    orders.sort();
    if !orders.is_empty() {
        println!("  buy orders ({}):", orders.len());
        for (item, n) in orders {
            println!("    {n:>7}  {item}");
        }
    }
    let mut currencies: Vec<_> = t.currencies.iter().map(|(id, n)| (id.0, *n)).collect();
    currencies.sort();
    for (id, n) in currencies {
        println!("  currency {id}: {n}");
    }
    let mut short: Vec<_> = p.plan.short.iter().map(|(id, n)| (id.0, *n)).collect();
    short.sort();
    for (id, n) in short {
        if id == 1 {
            println!("  coin short by {}", gw2_api::Coin(n as i64));
        } else {
            println!("  currency {id} short by {n}");
        }
    }
    println!("  needs, neither bought nor made ({}):", p.plan.needs.len());
    for need in &p.plan.needs {
        println!(
            "    {:>7}  {}, {:?}, {} known sources",
            need.count,
            name(&need.item),
            need.why,
            need.sources.len()
        );
    }
    if !p.plan.leftovers.is_empty() {
        println!("  leftovers ({}):", p.plan.leftovers.len());
        for l in &p.plan.leftovers {
            match l.sell {
                Some(s) => println!(
                    "    {:>7}  {}, sell {} at {} for {}",
                    l.units,
                    name(&l.item),
                    s.units,
                    s.at,
                    s.coin
                ),
                None => println!("    {:>7}  {}, nobody buys it", l.units, name(&l.item)),
            }
        }
    }
    for c in &p.plan.cancels {
        println!(
            "  cancel the order for {} {} at {}",
            c.units,
            name(&c.item),
            c.unit
        );
    }
    if t.weeks > 0 || t.days > 0 {
        println!("  waits for caps: {} weeks, {} days", t.weeks, t.days);
    }
}
