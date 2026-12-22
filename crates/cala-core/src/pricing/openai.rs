use super::{cells, price, Catalog, Plan, Rates};
use anyhow::{ensure, Context, Result};

const CONTEXT_COLUMNS: &[&str] = &[
    "Model",
    "Short context input",
    "Short context output",
    "Short context cached input",
    "Short context 30m write",
    "Short context 12h write",
    "Long context input",
    "Long context output",
    "Long context cached input",
    "Long context 30m write",
    "Long context 12h write",
];

fn rates(row: &[&str]) -> Option<Rates> {
    let input = price(row.first()?)?;
    let cached = match *row.get(2)? {
        "-" => input,
        value => price(value)?,
    };
    let writes = match row.get(3..5) {
        Some([a, b]) if *a != "-" => Some([price(a)?, price(b)?]),
        _ => None,
    };
    Some(Rates {
        input,
        output: price(row.get(1)?)?,
        cached,
        writes,
    })
}

pub(super) fn parse(doc: &str) -> Result<Catalog> {
    let mut plans = Catalog::new();
    let mut tier = "";
    let mut header = Vec::new();
    for line in doc.lines().map(str::trim) {
        match line {
            "Standard" | "Fast" | "Ultrafast" | "Batch" | "Flex" => tier = line,
            _ => {}
        }
        if !line.starts_with('|') || !matches!(tier, "Standard" | "Fast" | "Ultrafast") {
            continue;
        }
        let row = cells(line);
        if row[0] == "Model" || row[0] == "Category" {
            header = row;
            continue;
        }
        if row.len() != header.len() {
            continue;
        }
        let (id, cols) = match header.as_slice() {
            CONTEXT_COLUMNS | ["Model", "Input", "Output", "Cached input"] => (row[0], &row[1..]),
            ["Category", "Model", "Input", "Output", "Cached input", ..] if row[0] == "Codex" => {
                (row[1], &row[2..])
            }
            _ => continue,
        };
        let id = id
            .split_whitespace()
            .next()
            .context("Missing OpenAI model")?;
        if id.starts_with('-') {
            continue;
        }
        let mut plan = Plan::from(rates(cols).context("Invalid OpenAI price")?);
        if let Some(long) = cols
            .get(5..)
            .filter(|values| values.first().is_some_and(|n| *n != "-"))
        {
            plan.long = Some((272_000, rates(long).context("Invalid OpenAI long price")?));
        }
        let key = if tier == "Standard" {
            id.to_owned()
        } else {
            format!("{id}@{}", tier.to_lowercase())
        };
        plans.insert(key, plan);
    }
    ensure!(
        plans
            .keys()
            .any(|key| key.starts_with("gpt-") && !key.contains('@')),
        "Missing OpenAI standard table"
    );
    Ok(plans)
}
