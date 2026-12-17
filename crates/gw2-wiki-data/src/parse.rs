//! Parsers for the wiki's page text: what Semantic MediaWiki does not store as data.
//!
//! - [`drop_tables`]: a drop rate page's `{{SDRH}}` header (items and their column labels)
//!   and `{{SDRL}}` rows (one per contributor: how many were opened, how many of each item).
//! - [`object_contents`]: a world object's free-form "Contents" list of `{{gather|…}}` lines,
//!   with groups such as "3 of the following" and "Chance at the following".
//! - [`amount`]: a quantity as the wiki writes it ("2-4", "3-8, 50", "1").

use std::collections::BTreeMap;

use crate::{Amount, ObjectChance, ObjectContent};

/// One table of a drop rate page, summed over its rows.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTable {
    pub title: String,
    pub opened: f64,
    pub received: BTreeMap<String, f64>,
}

/// The tables of a drop rate page. Rows count toward the closest header above them; a
/// table without any opening is left out.
pub fn drop_tables(text: &str) -> Vec<ParsedTable> {
    let text = strip_comments(text);
    let heads = templates(&text, "sdrh");
    let rows = templates(&text, "sdrl");
    let mut tables = Vec::new();
    for (n, (pos, body)) in heads.iter().enumerate() {
        let end = heads.get(n + 1).map_or(text.len(), |h| h.0);
        let (mut items, mut labels, mut title) = (Vec::new(), BTreeMap::new(), String::new());
        for p in params(body) {
            match p.split_once('=') {
                Some((k, v)) => {
                    let (k, v) = (k.trim(), v.trim());
                    if let Some(i) = k.strip_prefix('s').and_then(|i| i.parse::<usize>().ok()) {
                        labels.insert(i, v.to_string());
                    } else if k == "title" {
                        title = v.to_string();
                    }
                }
                None => items.push(p.trim().to_string()),
            }
        }
        // A column is labelled `sN = Label`; without a label, the item name is the column.
        let label_of: Vec<(String, String)> = items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                (
                    labels.get(&(i + 1)).cloned().unwrap_or(item.clone()),
                    item.clone(),
                )
            })
            .collect();
        let mut opened = 0.0;
        let mut received: BTreeMap<String, f64> = items.iter().map(|i| (i.clone(), 0.0)).collect();
        for (rpos, rbody) in &rows {
            if !(*pos < *rpos && *rpos < end) {
                continue;
            }
            let values: BTreeMap<String, f64> = params(rbody)
                .into_iter()
                .filter_map(|p| {
                    let (k, v) = p.split_once('=')?;
                    Some((
                        k.trim().to_string(),
                        v.trim().replace(',', "").parse::<f64>().ok()?,
                    ))
                })
                .collect();
            let Some(total) = values.get("Total") else {
                continue;
            };
            opened += total;
            for (label, item) in &label_of {
                *received.entry(item.clone()).or_default() +=
                    values.get(label.as_str()).copied().unwrap_or(0.0);
            }
        }
        if opened > 0.0 {
            tables.push(ParsedTable {
                title,
                opened,
                received,
            });
        }
    }
    tables
}

/// The "Contents" section of a world object's page.
pub fn object_contents(text: &str) -> Vec<ObjectContent> {
    let text = strip_comments(text);
    let mut out = Vec::new();
    let mut in_section = false;
    let mut group: Option<ObjectChance> = None;
    let mut groups = 0u32;
    for line in text.lines() {
        let trimmed = line.trim();
        let level = trimmed.chars().take_while(|&c| c == '=').count();
        if level == 2 {
            in_section = trimmed
                .trim_matches('=')
                .trim()
                .eq_ignore_ascii_case("contents");
            continue;
        }
        if !in_section {
            continue;
        }
        let stars = trimmed.chars().take_while(|&c| c == '*').count();
        if stars == 0 {
            continue;
        }
        let low = trimmed.to_lowercase();
        let found = first_item_template(trimmed);
        if stars == 1 {
            group = None;
            if found.is_none() {
                if let (Some(count), false) = (of_the_following(&low), low.contains("chance")) {
                    groups += 1;
                    group = Some(ObjectChance::Pick {
                        group: groups,
                        count,
                    });
                } else if low.contains("chance") {
                    group = Some(ObjectChance::Chance);
                }
                continue;
            }
        }
        let Some((kind, item, params)) = found else {
            continue;
        };
        let mut qty = params
            .iter()
            .find_map(|(k, v)| (k == "qty").then(|| amount(v)))
            .unwrap_or(Amount::ONE);
        if kind == "item icon" {
            // "1 {{item icon|Piece of Unidentified Gear}} or better": the count leads the line.
            let lead: String = trimmed
                .trim_start_matches('*')
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            qty = lead
                .parse::<f64>()
                .map_or(Amount::ONE, |n| Amount { min: n, max: n });
        }
        let chance = if stars == 1 {
            let guaranteed = params
                .iter()
                .any(|(k, v)| k == "chance" && v.trim().eq_ignore_ascii_case("guaranteed"))
                || (kind == "item icon" && !low.contains("chance"));
            if guaranteed {
                ObjectChance::Guaranteed
            } else {
                ObjectChance::Chance
            }
        } else {
            group.unwrap_or(ObjectChance::Chance)
        };
        out.push(ObjectContent {
            item,
            amount: qty,
            chance,
        });
    }
    out
}

/// A quantity as the wiki writes it. Only the first of comma-separated alternatives counts
/// ("3-8, 50": usually 3 to 8, rarely 50); a missing number is one.
pub fn amount(text: &str) -> Amount {
    let first = text.split(',').next().unwrap_or("");
    let nums: Vec<f64> = numbers(first);
    let ranged = first.contains('-') || first.contains('\u{2013}') || first.contains(" to ");
    match nums.as_slice() {
        [] => Amount::ONE,
        [a, b, ..] if ranged => Amount {
            min: a.min(*b),
            max: a.max(*b),
        },
        [a, ..] => Amount { min: *a, max: *a },
    }
}

/// "3 of the following", "1-2 of the following", "0 to 5 of the following", "One of the following".
fn of_the_following(low: &str) -> Option<Amount> {
    let before = &low[..low.find("of the following")?];
    let words: Vec<&str> = before.split_whitespace().collect();
    let last = *words.last()?;
    let num = |w: &str| {
        if w == "one" {
            Some(1.0)
        } else {
            w.parse::<f64>().ok()
        }
    };
    if let Some((a, b)) = last.split_once('-') {
        return Some(Amount {
            min: num(a)?,
            max: num(b)?,
        });
    }
    if words.len() >= 3 && words[words.len() - 2] == "to" {
        return Some(Amount {
            min: num(words[words.len() - 3])?,
            max: num(last)?,
        });
    }
    num(last).map(|n| Amount { min: n, max: n })
}

/// A template naming an item: (template name, item, parameters).
type ItemTemplate = (String, String, Vec<(String, String)>);

/// The first `{{gather|Item|k=v…}}` or `{{item icon|Item}}` of a line: (template, item, params).
fn first_item_template(line: &str) -> Option<ItemTemplate> {
    for (_, body) in all_templates(line) {
        let parts = params(&body);
        let mut it = parts.into_iter();
        let name = it.next()?.trim().to_lowercase();
        if name != "gather" && name != "item icon" {
            continue;
        }
        let item = it.next()?.trim().to_string();
        let params = it
            .filter_map(|p| {
                p.split_once('=')
                    .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
            })
            .collect();
        return Some((name, item, params));
    }
    None
}

fn numbers(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (c == '.' && !cur.is_empty()) {
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse() {
                out.push(n);
            }
            cur.clear();
        }
    }
    out
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("-->")
            .map_or("", |end| &rest[start + end + 3..]);
    }
    out.push_str(rest);
    out
}

/// `{{name|…}}` templates (name compared case-insensitively): (start, body after the name's pipe).
fn templates(text: &str, name: &str) -> Vec<(usize, String)> {
    all_templates(text)
        .into_iter()
        .filter_map(|(pos, body)| {
            let (head, rest) = body.split_once('|')?;
            head.trim()
                .eq_ignore_ascii_case(name)
                .then(|| (pos, rest.to_string()))
        })
        .collect()
}

/// Every top-level `{{…}}` with its start and its inner text (nested templates kept whole).
fn all_templates(text: &str) -> Vec<(usize, String)> {
    let b = text.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + 1 < b.len() {
        if &b[i..i + 2] != b"{{" {
            i += 1;
            continue;
        }
        let (start, mut depth, mut j) = (i, 0usize, i);
        while j + 1 < b.len() {
            if &b[j..j + 2] == b"{{" {
                depth += 1;
                j += 2;
            } else if &b[j..j + 2] == b"}}" {
                depth -= 1;
                j += 2;
                if depth == 0 {
                    break;
                }
            } else {
                j += 1;
            }
        }
        if depth != 0 {
            break; // unclosed: the rest is not a template
        }
        out.push((start, text[start + 2..j - 2].to_string()));
        i = j;
    }
    out
}

/// A template's parameters, split on pipes outside links and nested templates.
fn params(body: &str) -> Vec<String> {
    let (mut out, mut cur, mut depth) = (Vec::new(), String::new(), 0i32);
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        match (c, next) {
            ('[', Some('[')) | ('{', Some('{')) => {
                depth += 1;
                cur.push(c);
                cur.push(chars.next().unwrap_or(c));
            }
            (']', Some(']')) | ('}', Some('}')) => {
                depth -= 1;
                cur.push(c);
                cur.push(chars.next().unwrap_or(c));
            }
            ('|', _) if depth == 0 => out.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out.retain(|p| !p.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAVY_BAG: &str = "{{SDRH
    | title = Heavy Crafting Bag | class = item | labels = yes | size = 50 | manual totals = yes
    | Ancient Bone | s1 = Bone
    | Armored Scale | s2 = Scale
}}
<!-- Data starts here: -->
{{SDRL | Total = 64  | Bone = 28 | Scale = 22 | [[User:A|A]] }}
{{SDRL | Total = 1,000 | Bone = 400 | Scale = 380 | [[User:B|<b><font face=\"Mono\">B</font></b>]] }}
<!-- {{SDRL | Total = 0 | Bone = 0 | Scale = 0 | ~~~ }} -->";

    #[test]
    fn drop_table_sums_rows_by_label() {
        let t = drop_tables(HEAVY_BAG);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].title, "Heavy Crafting Bag");
        assert_eq!(t[0].opened, 1064.0);
        assert_eq!(t[0].received["Ancient Bone"], 428.0);
        assert_eq!(t[0].received["Armored Scale"], 402.0);
    }

    #[test]
    fn rows_belong_to_the_header_above() {
        let text =
            "{{SDRH|title=A|X}}\n{{SDRL|Total=2|X=1}}\n{{SDRH|title=B|Y}}\n{{SDRL|Total=5|Y=10}}";
        let t = drop_tables(text);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].opened, t[0].received["X"]), (2.0, 1.0));
        assert_eq!((t[1].opened, t[1].received["Y"]), (5.0, 10.0));
    }

    const BANDIT_CHEST: &str = "Intro.
== Contents ==
* {{gather|Embroidered Coin Purse|chance=Guaranteed}}
* {{gather|Bandit Crest|qty=1, 3, 25}}
* {{gather|Pile of Silky Sand|qty=3-8, 50|chance=Guaranteed}}
* One of the following:
** {{gather|Dragonite Ore|qty=10-20}}
** {{gather|Empyreal Fragment|qty=7-13}}
* Chance at one of the following:
** {{gather|Silk Scrap}}
* 1 {{item icon|Piece of Unidentified Gear}} or better.
* 0 to 5 of the following:
** {{gather|Ruby Orb}}
=== Containers ===
* {{gather|Heavy Thorned Bag}}
== Related achievements ==
* {{gather|Not Contents}}";

    #[test]
    fn object_contents_reads_groups_and_kinds() {
        let c = object_contents(BANDIT_CHEST);
        let find = |n: &str| c.iter().find(|x| x.item == n).unwrap();
        assert_eq!(
            find("Embroidered Coin Purse").chance,
            ObjectChance::Guaranteed
        );
        assert_eq!(find("Bandit Crest").chance, ObjectChance::Chance);
        assert_eq!(
            find("Pile of Silky Sand").amount,
            Amount { min: 3.0, max: 8.0 }
        );
        let one = ObjectChance::Pick {
            group: 1,
            count: Amount::ONE,
        };
        assert_eq!(find("Dragonite Ore").chance, one);
        assert_eq!(
            find("Empyreal Fragment").amount,
            Amount {
                min: 7.0,
                max: 13.0
            }
        );
        assert_eq!(find("Silk Scrap").chance, ObjectChance::Chance);
        assert_eq!(
            find("Piece of Unidentified Gear").chance,
            ObjectChance::Guaranteed
        );
        let five = ObjectChance::Pick {
            group: 2,
            count: Amount { min: 0.0, max: 5.0 },
        };
        assert_eq!(find("Ruby Orb").chance, five);
        assert_eq!(find("Heavy Thorned Bag").chance, ObjectChance::Chance);
        assert!(c.iter().all(|x| x.item != "Not Contents"));
    }

    #[test]
    fn amounts() {
        assert_eq!(amount("1"), Amount::ONE);
        assert_eq!(amount("2-4"), Amount { min: 2.0, max: 4.0 });
        assert_eq!(amount("3-8, 50"), Amount { min: 3.0, max: 8.0 });
        assert_eq!(amount("1, 3, 25"), Amount::ONE);
        assert_eq!(amount("2\u{2013}3"), Amount { min: 2.0, max: 3.0 });
        assert_eq!(amount(""), Amount::ONE);
    }
}
