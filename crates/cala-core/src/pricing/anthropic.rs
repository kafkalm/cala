use super::{cells, price, Catalog, Plan, Rates};
use anyhow::{ensure, Context, Result};

pub(super) fn model(id: &str) -> String {
    // Dated snapshots and the CLI's [1m] suffix share the base model price.
    let id = id.trim_end_matches("[1m]");
    let base = id
        .rsplit_once('-')
        .filter(|(_, suffix)| suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_digit()))
        .map_or(id, |(base, _)| base);
    base.to_ascii_lowercase().replace([' ', '.'], "-")
}

pub(super) fn parse(doc: &str) -> Result<Catalog> {
    let mut plans = Catalog::new();
    let mut mode = "";
    for line in doc.lines().map(str::trim) {
        if line.starts_with('#') {
            mode = line;
        }
        if line.starts_with("| Model |") {
            let header = cells(line);
            match mode {
                "## Model pricing" => ensure!(
                    header
                        == [
                            "Model",
                            "Base input tokens",
                            "5m cache writes",
                            "1h cache writes",
                            "Cache hits and refreshes",
                            "Output tokens"
                        ],
                    "Unexpected Claude pricing columns"
                ),
                "### Fast mode pricing" => ensure!(
                    header == ["Model", "Input", "Output"],
                    "Unexpected Claude fast columns"
                ),
                _ => {}
            }
        }
        if !line.starts_with("| Claude ") {
            continue;
        }
        let row = cells(line);
        let id = model(row[0].split(" (").next().unwrap());
        let value = |i: usize| {
            row.get(i)
                .and_then(|v| price(v))
                .context("Invalid Claude rate")
        };
        match mode {
            "## Model pricing" => {
                ensure!(row.len() == 6, "Unexpected Claude price columns");
                let rates = Rates {
                    input: value(1)?,
                    output: value(5)?,
                    cached: value(4)?,
                    writes: Some([value(2)?, value(3)?]),
                };
                if let Some((_, limit)) = row[0].split_once("prompts over ") {
                    let threshold = limit
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .replace(',', "")
                        .parse()?;
                    plans
                        .get_mut(&id)
                        .context("Missing Claude base price")?
                        .long = Some((threshold, rates));
                } else {
                    plans.insert(id, Plan::from(rates));
                }
            }
            "### Fast mode pricing" => {
                let Some(plan) = plans.get(&id) else { continue };
                let mut rates = plan.base;
                let multiplier = value(1)? / rates.input;
                rates.input = value(1)?;
                rates.output = value(2)?;
                rates.cached *= multiplier;
                rates.writes = rates.writes.map(|w| w.map(|p| p * multiplier));
                plans.insert(format!("{id}@fast"), rates.into());
            }
            _ => {}
        }
    }
    ensure!(!plans.is_empty(), "Missing Claude model table");
    Ok(plans)
}
