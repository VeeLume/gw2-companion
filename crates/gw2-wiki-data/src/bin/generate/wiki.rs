//! A polite, cached client for the wiki's MediaWiki and Semantic MediaWiki API.
//!
//! What the spike learned the hard way, built in:
//! - `#ask` pages only to offset 5000 (5,500 results); past that the wiki silently starts
//!   again at 0. [`Wiki::ask`] refuses a cut-off result; [`Wiki::ask_split`] asks again by the
//!   first letters of a page or text property, and checks the parts against [`Wiki::count`].
//! - A request can hang without ever failing: every request has a total deadline and retries.
//! - A full build asks thousands of questions: every clean answer is kept on disk (one file per
//!   question, with its fetch time), so a rerun asks only what it has not asked before.
//! - Every loop has an end it does not take from the wiki: paging stops at the cap and on a
//!   repeated continuation, a split never adds a character the wiki collapses, and a run stops
//!   after a budget of new questions and of answers read, whatever the reason it keeps asking.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

pub const URL: &str = "https://wiki.guildwars2.com";
const API: &str = "https://wiki.guildwars2.com/api.php";
const USER_AGENT: &str = concat!(
    "gw2-wiki-data/",
    env!("CARGO_PKG_VERSION"),
    " (dataset generator; https://github.com/VeeLume/gw2-companion)"
);
/// Results per `#ask` page; the wiki pages no further than offset 5000.
const PAGE: u64 = 500;
const LAST_OFFSET: u64 = 5_000;
/// Answers read from the cache, as a multiple of the budget of new questions: a loop that
/// only ever reads the cache would otherwise never reach the budget.
const READS_PER_QUESTION: u64 = 20;

/// One `#ask` result: subject (page or subobject) to its printouts.
pub type Results = BTreeMap<String, Value>;

pub struct Wiki {
    http: reqwest::Client,
    cache: PathBuf,
    refresh: bool,
    pub asked: u64,
    pub from_cache: u64,
    /// New questions this run may send before it stops.
    budget: u64,
    /// Queries whose parts reached fewer results than the wiki counts.
    pub gaps: Vec<String>,
}

/// A query has more results than the wiki pages through.
#[derive(Debug)]
pub struct CutOff;

impl std::fmt::Display for CutOff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "more than 5,500 results")
    }
}

impl std::error::Error for CutOff {}

impl Wiki {
    pub fn new(cache: PathBuf, refresh: bool, budget: u64) -> Result<Wiki> {
        std::fs::create_dir_all(&cache)
            .with_context(|| format!("cache folder {}", cache.display()))?;
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(90))
            .build()?;
        Ok(Wiki {
            http,
            cache,
            refresh,
            asked: 0,
            from_cache: 0,
            budget,
            gaps: Vec::new(),
        })
    }

    /// The JSON answer to an API request, from the cache or the wiki.
    async fn get(&mut self, params: &[(&str, &str)]) -> Result<Value> {
        let key = params
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let path = self.cache.join(format!("{:016x}.json", fnv1a(&key)));
        if self.from_cache >= self.budget.saturating_mul(READS_PER_QUESTION) {
            bail!(
                "{} answers read from the cache: something keeps asking the same questions",
                self.from_cache
            );
        }
        if !self.refresh
            && let Ok(bytes) = std::fs::read(&path)
            && let Ok(cached) = serde_json::from_slice::<Value>(&bytes)
            && cached["request"] == key.as_str()
        {
            self.from_cache += 1;
            return Ok(cached["body"].clone());
        }
        if self.asked >= self.budget {
            bail!(
                "the budget of {} new wiki questions is used up (a first build needs about \
                 4,000); if the wiki really has grown, raise it with --max-requests",
                self.budget
            );
        }
        let mut wait = Duration::from_secs(5);
        let started = std::time::Instant::now();
        let body: Value = loop {
            let sent = self
                .http
                .get(API)
                .query(params)
                .query(&[("format", "json")])
                .send()
                .await;
            match sent.and_then(reqwest::Response::error_for_status) {
                Ok(response) => match response.json().await {
                    Ok(body) => break body,
                    Err(e) if wait < Duration::from_secs(40) => {
                        eprintln!("  wiki: retry after {e}")
                    }
                    Err(e) => return Err(e).context(key),
                },
                Err(e) if wait < Duration::from_secs(40) && retryable(&e) => {
                    eprintln!("  wiki: retry after {e}")
                }
                Err(e) => return Err(e).with_context(|| key.clone()),
            }
            tokio::time::sleep(wait).await;
            wait *= 2;
        };
        self.asked += 1;
        // Every question reaching the wiki is shown, so a slow or stuck wiki shows at once.
        // Conditions and offset say which part of a split a question is; printouts do not.
        let shown = params
            .iter()
            .map(|(_, v)| match v.split_once("|?") {
                Some((conditions, rest)) => {
                    let offset = rest.rsplit_once("|offset=").map_or("0", |(_, o)| o);
                    format!("{conditions} @{offset}")
                }
                None => v.chars().take(120).collect(),
            })
            .collect::<Vec<_>>()
            .join(" ");
        eprintln!(
            "  wiki {:>5.1}s #{:<5} {shown}",
            started.elapsed().as_secs_f64(),
            self.asked
        );
        if let Some(err) = body.get("error") {
            bail!("wiki error for {key}: {err}");
        }
        if let Some(errs) = body["query"].get("errors") {
            bail!("wiki query error for {key}: {errs}");
        }
        let fetched = chrono::Utc::now().to_rfc3339();
        let tmp = path.with_extension("tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec(&json!({"request": key, "fetched": fetched, "body": body}))?,
        )?;
        std::fs::rename(&tmp, &path)?;
        // A polite client of a community wiki.
        tokio::time::sleep(Duration::from_millis(700)).await;
        Ok(body)
    }

    /// Every result of an `#ask` query (conditions and printouts, without limit or offset).
    /// Fails with [`CutOff`] when the wiki has more than it pages through.
    pub async fn ask(&mut self, query: &str) -> Result<Results> {
        let mut out = Results::new();
        let mut offset = 0u64;
        loop {
            let q = format!("{query}|limit={PAGE}|offset={offset}");
            let body = self.get(&[("action", "ask"), ("query", &q)]).await?;
            let meta_offset = body["query"]["meta"]["offset"].as_u64();
            let next = body.get("query-continue-offset").and_then(Value::as_u64);
            if meta_offset.is_some_and(|o| o != offset)
                || next.is_some_and(|n| n <= offset || n > LAST_OFFSET)
            {
                return Err(CutOff.into());
            }
            // An empty result set is `[]`, a non-empty one an object.
            if let Some(results) = body["query"]["results"].as_object() {
                for (subject, rec) in results {
                    out.insert(subject.clone(), rec["printouts"].clone());
                }
            }
            match next {
                Some(n) => offset = n,
                None => return Ok(out),
            }
        }
    }

    /// Like [`Wiki::ask`], for queries past the cap: asked again in parts by the first
    /// letters of `split` (a page or text property every result has), as deep as needed,
    /// then checked against the wiki's own count.
    pub async fn ask_split(
        &mut self,
        conditions: &str,
        printouts: &str,
        split: &str,
    ) -> Result<Results> {
        // The count first: paging a query past the cap fetches 5,500 results only to throw
        // them away and fetch them again in parts.
        let total = self.count(conditions).await?;
        if total <= PAGE + LAST_OFFSET {
            return self.ask(&format!("{conditions}{printouts}")).await;
        }
        let firsts: Vec<String> = ('A'..='Z')
            .chain('0'..='9')
            .map(String::from)
            // Page names start with a capital or a sign ("+1 Agony Infusion"). `*`, `?` and
            // `~` are the wiki's pattern signs and `[`, `]`, `|`, `{`, `}` its query syntax:
            // `[[Sells item::~[*]]` matches nearly everything, which refetched every offer.
            .chain(
                [
                    "\"", "'", "(", "+", "-", "!", "#", "$", "%", "&", ".", "/", "@", ":",
                ]
                .map(String::from),
            )
            .collect();
        let nexts: Vec<String> = ('a'..='z')
            .chain('A'..='Z')
            .chain('0'..='9')
            .map(String::from)
            .chain([" ", "'", "-", ".", ",", ":", "("].map(String::from))
            .collect();
        let mut out = Results::new();
        let mut todo: Vec<String> = firsts.iter().rev().cloned().collect();
        while let Some(prefix) = todo.pop() {
            let part = format!("{conditions}[[{split}::~{prefix}*]]");
            // The count first: a prefix past the cap costs one question instead of eleven
            // pages that end in a cut-off.
            let n = self.count(&part).await?;
            if n == 0 {
                continue;
            }
            if n > PAGE + LAST_OFFSET {
                // Before going deeper, one result shows whether the wiki reads the prefix as
                // text: a sign it reads as syntax matches everything, and every level below
                // would fetch the same results again.
                if !self.reads_literally(conditions, split, &prefix).await? {
                    let gap =
                        format!("{part}: the wiki does not read this prefix as text, left out");
                    eprintln!("  warning: {gap}");
                    self.gaps.push(gap);
                    continue;
                }
                if prefix.chars().count() >= 40 {
                    let gap = format!("{part}: still {n} results at 40 characters, left out");
                    eprintln!("  warning: {gap}");
                    self.gaps.push(gap);
                    continue;
                }
                todo.extend(
                    nexts
                        .iter()
                        .rev()
                        .filter(|c| narrows(&prefix, c))
                        .map(|c| format!("{prefix}{c}")),
                );
                continue;
            }
            match self.ask(&format!("{part}{printouts}")).await {
                Ok(results) => out.extend(results),
                Err(e) if e.is::<CutOff>() => bail!("{part}: cut off at {n} results"),
                Err(e) => return Err(e),
            }
        }
        // The wiki refuses a "none of these prefixes" query (too many conditions), so values
        // starting with something not tried would be missed silently: the count says so.
        // A shortfall is kept and reported, not fatal: an hour of questions is not thrown
        // away for a few results the split could not name.
        if (out.len() as u64) < total {
            let gap = format!(
                "{conditions}: {} of {total} results reached by splitting on {split}",
                out.len()
            );
            eprintln!("  warning: {gap}");
            self.gaps.push(gap);
        }
        Ok(out)
    }

    /// Like [`Wiki::ask_split`], split by ranges of a number property every result has
    /// (`Has game id`): ranges of `step` values cannot leave anything out, as letters can when
    /// a result lacks the text property or starts with an untried character.
    pub async fn ask_ranges(
        &mut self,
        conditions: &str,
        printouts: &str,
        number: &str,
        step: u64,
        below: u64,
    ) -> Result<Results> {
        let total = self.count(conditions).await?;
        let mut out = Results::new();
        let mut from = 0;
        while from < below {
            // `>` and `<` include their bound on this wiki; a result on a bound is asked twice
            // and kept once.
            let q = format!(
                "{conditions}[[{number}::>{from}]][[{number}::<{}]]{printouts}",
                from + step
            );
            out.extend(
                self.ask(&q)
                    .await
                    .with_context(|| format!("range from {from}"))?,
            );
            from += step;
        }
        if (out.len() as u64) < total {
            let gap = format!(
                "{conditions}: {} of {total} results reached by ranges of {number}",
                out.len()
            );
            eprintln!("  warning: {gap}");
            self.gaps.push(gap);
        }
        Ok(out)
    }

    /// Whether a result of `[[split::~prefix*]]` really starts with `prefix` (ignoring case
    /// and blanks, as the wiki's matching does).
    async fn reads_literally(
        &mut self,
        conditions: &str,
        split: &str,
        prefix: &str,
    ) -> Result<bool> {
        let q = format!("{conditions}[[{split}::~{prefix}*]]|?{split}|limit=1");
        let body = self.get(&[("action", "ask"), ("query", &q)]).await?;
        let Some(results) = body["query"]["results"].as_object() else {
            return Ok(true);
        };
        let wanted = fold(prefix);
        Ok(results.values().all(|rec| {
            pages(&rec["printouts"], split)
                .iter()
                .chain(&texts(&rec["printouts"], split))
                .any(|v| fold(v).starts_with(&wanted))
        }))
    }

    /// How many results a query's conditions have (the wiki's own `#ask` count).
    pub async fn count(&mut self, conditions: &str) -> Result<u64> {
        let text = format!("{{{{#ask:{conditions}|format=count}}}}");
        let body = self
            .get(&[
                ("action", "parse"),
                ("contentmodel", "wikitext"),
                ("prop", "text"),
                ("disablelimitreport", "1"),
                ("text", &text),
            ])
            .await?;
        let html = body["parse"]["text"]["*"]
            .as_str()
            .ok_or_else(|| anyhow!("no count for {conditions}"))?;
        strip_tags(html)
            .trim()
            .replace(',', "")
            .parse()
            .with_context(|| format!("count for {conditions}: {html}"))
    }

    /// A page's wikitext; `None` when the page does not exist.
    pub async fn wikitext(&mut self, page: &str) -> Result<Option<String>> {
        let body = match self
            .get(&[
                ("action", "parse"),
                ("page", page),
                ("prop", "wikitext"),
                ("redirects", "1"),
            ])
            .await
        {
            Ok(body) => body,
            Err(e) if e.to_string().contains("missingtitle") => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(body["parse"]["wikitext"]["*"].as_str().map(str::to_string))
    }

    /// Titles of every page in a category.
    pub async fn category(&mut self, name: &str) -> Result<Vec<String>> {
        let title = format!("Category:{name}");
        let mut out = Vec::new();
        let mut cont: Option<String> = None;
        let mut seen = std::collections::HashSet::new();
        loop {
            let mut params = vec![
                ("action", "query"),
                ("list", "categorymembers"),
                ("cmtitle", title.as_str()),
                ("cmlimit", "500"),
            ];
            if let Some(c) = &cont {
                params.push(("cmcontinue", c.as_str()));
            }
            let body = self.get(&params).await?;
            for m in body["query"]["categorymembers"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(t) = m["title"].as_str() {
                    out.push(t.to_string());
                }
            }
            match body["continue"]["cmcontinue"].as_str() {
                Some(c) if !seen.insert(c.to_string()) => {
                    bail!("Category:{name}: the wiki repeated the continuation {c}")
                }
                Some(c) => cont = Some(c.to_string()),
                None => return Ok(out),
            }
        }
    }
}

/// A value as the wiki compares it: case and blanks folded.
fn fold(s: &str) -> String {
    s.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether adding `next` to a split prefix can narrow it. The wiki treats `_` as a space and
/// collapses repeated spaces, so a space or `_` after a space or `_` asks the same question
/// again: that loop ran for three hours before this check.
fn narrows(prefix: &str, next: &str) -> bool {
    let blank = |c: char| c == ' ' || c == '_';
    !(prefix.ends_with(blank) && next.chars().all(blank))
}

fn retryable(e: &reqwest::Error) -> bool {
    e.is_timeout()
        || e.is_connect()
        || e.is_request()
        || e.status()
            .is_some_and(|s| s.as_u16() == 429 || s.is_server_error())
}

fn strip_tags(html: &str) -> String {
    let (mut out, mut inside) = (String::new(), false);
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// A stable 64-bit hash for cache file names (std's hashers may change between releases).
fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

// ---------------------------------------------------------------- reading printouts

/// Page values of a printout (`fulltext` of each).
pub fn pages(p: &Value, key: &str) -> Vec<String> {
    p[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["fulltext"].as_str().or(v.as_str()).map(str::to_string))
        .collect()
}

/// Text values of a printout.
pub fn texts(p: &Value, key: &str) -> Vec<String> {
    p[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            other => other["fulltext"].as_str().map(str::to_string),
        })
        .collect()
}

/// Number values of a printout.
pub fn numbers(p: &Value, key: &str) -> Vec<f64> {
    p[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.replace(',', "").parse().ok()))
        })
        .collect()
}

/// A boolean printout (`"t"`/`"f"` or a JSON boolean, by SMW version).
pub fn flag(p: &Value, key: &str) -> Option<bool> {
    p[key].as_array()?.first().and_then(|v| {
        v.as_bool().or_else(|| match v.as_str() {
            Some("t" | "true" | "1") => Some(true),
            Some("f" | "false" | "0") => Some(false),
            _ => None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{fold, narrows};

    #[test]
    fn values_fold_as_the_wiki_compares_them() {
        assert_eq!(
            fold("Recipe:_Rune  of the Pack"),
            "recipe: rune of the pack"
        );
        assert!(!fold("Recipe: Rune").starts_with(&fold("[recipe")));
    }

    #[test]
    fn a_split_never_adds_a_blank_the_wiki_collapses() {
        assert!(narrows("Recipe:", " "));
        assert!(narrows("Recipe: ", "R"));
        assert!(!narrows("Recipe: ", " "));
        assert!(!narrows("Recipe: ", "_"));
        assert!(!narrows("Recipe_", " "));
    }
}
