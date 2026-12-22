//! Price data stays on the executor. Both usage reports use the same turn-start lookup.
mod anthropic;
mod google;
mod openai;
mod store;
mod sync;

pub(crate) use store::{init, save_catalog, Prices};
pub(crate) use sync::run;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) type Catalog = BTreeMap<String, Plan>;

struct Source {
    id: &'static str,
    url: &'static str,
    parse: fn(&str) -> anyhow::Result<Catalog>,
    model: fn(&str) -> String,
}

const SOURCES: &[Source] = &[
    Source {
        id: "openai",
        url: "https://developers.openai.com/api/docs/pricing.md",
        parse: openai::parse,
        model: str::to_owned,
    },
    Source {
        id: "anthropic",
        url: "https://platform.claude.com/docs/en/about-claude/pricing.md",
        parse: anthropic::parse,
        model: anthropic::model,
    },
    Source {
        id: "google",
        url: "https://aistudio.google.com/docs/pricing.md",
        parse: google::parse,
        model: |id| id.trim_start_matches("models/").to_owned(),
    },
];

// USD per million tokens. A plan can have a second rate for longer requests
// or a preannounced price change (also honored while the executor is offline).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub(crate) struct Rates {
    input: f64,
    output: f64,
    cached: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    writes: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(crate) struct Plan {
    #[serde(flatten)]
    base: Rates,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    long: Option<(u64, Rates)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next: Option<(i64, Rates)>,
}

impl From<Rates> for Plan {
    fn from(base: Rates) -> Self {
        Self {
            base,
            long: None,
            next: None,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Meter {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub writes: [u64; 2],
}

impl Plan {
    // A single Codex turn can include many separate short prompts. Prefer
    // request-level data when it reconciles with the cumulative counters.
    pub(crate) fn estimate(&self, at: i64, total: Meter, requests: &[Meter]) -> Option<f64> {
        if self.long.is_some() && !requests.is_empty() {
            let mut sum = Meter::default();
            for request in requests {
                sum.input += request.input;
                sum.output += request.output;
                sum.cached += request.cached;
            }
            if sum == total {
                return requests.iter().map(|request| self.cost(at, *request)).sum();
            }
        }
        self.cost(at, total)
    }

    fn cost(&self, at: i64, usage: Meter) -> Option<f64> {
        let rates = self
            .next
            .filter(|(start, _)| at >= *start)
            .map(|(_, rates)| rates)
            .or_else(|| {
                self.long
                    .filter(|(limit, _)| usage.input > *limit)
                    .map(|(_, rates)| rates)
            })
            .unwrap_or(self.base);
        let [short, long] = usage.writes;
        let input = usage
            .input
            .checked_sub(usage.cached)?
            .checked_sub(short)?
            .checked_sub(long)?;
        let [short_rate, long_rate] = rates.writes.unwrap_or([rates.input; 2]);
        let usd = (input as f64 * rates.input
            + usage.cached as f64 * rates.cached
            + short as f64 * short_rate
            + long as f64 * long_rate
            + usage.output as f64 * rates.output)
            / 1_000_000.;
        usd.is_finite().then_some(usd)
    }
}

pub(crate) fn dollars(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|v| v.is_finite() && *v >= 0.)
}

impl Rates {
    // API connection catalogs and the old on-disk cache quote USD per token.
    pub(crate) fn per_token(input: &Value, output: &Value, cached: &Value) -> Option<Self> {
        let input = dollars(input)?;
        Some(Self {
            input: input * 1e6,
            output: dollars(output)? * 1e6,
            cached: dollars(cached).unwrap_or(input) * 1e6,
            writes: None,
        })
    }
}

fn price(cell: &str) -> Option<f64> {
    let text = cell.trim().strip_prefix('$')?;
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

fn cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

#[cfg(test)]
mod tests;
