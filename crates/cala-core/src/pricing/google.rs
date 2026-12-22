use super::{price, Catalog, Plan, Rates};
use anyhow::{ensure, Context, Result};
use chrono::NaiveDate;

// Gemini's Markdown embeds HTML tables. Only use the standard paid text columns.
// Other dollar amounts in a cell can refer to audio or hourly cache storage.
fn paid<'a>(table: &'a str, label: &str) -> Option<&'a str> {
    table.split("<tr>").find_map(|row| {
        let mut cells = row
            .split("<t")
            .filter_map(|s| s.strip_prefix("h>").or_else(|| s.strip_prefix("d>")))
            .filter_map(|s| s.split_once("</").map(|(text, _)| text.trim()));
        cells
            .next()?
            .starts_with(label)
            .then(|| cells.nth(1))
            .flatten()
    })
}

fn rates(columns: [&str; 3], matching: &str) -> Option<Rates> {
    let mut numbers = columns.into_iter().map(|column| {
        column
            .lines()
            .find(|line| line.contains(matching))
            .and_then(price)
    });
    Some(Rates {
        input: numbers.next()??,
        output: numbers.next()??,
        cached: numbers.next()??,
        writes: None,
    })
}

pub(super) fn parse(doc: &str) -> Result<Catalog> {
    let mut plans = Catalog::new();
    for section in doc.split("\n## ").skip(1) {
        let Some((intro, standard)) = section.split_once("\nStandard\n") else {
            continue;
        };
        let Some((table, _)) = standard.split_once("</table>") else {
            continue;
        };
        if !table.contains("Paid Tier, per 1M tokens in USD") {
            continue;
        }
        let (Some(input), Some(output), Some(cached)) = (
            paid(table, "Input price"),
            paid(table, "Output price"),
            paid(table, "Context caching price"),
        ) else {
            continue;
        };
        let columns = [input, output, cached];
        let Some(base) = rates(columns, "") else {
            continue;
        };
        let mut plan = Plan::from(base);
        if let Some((_, limit)) = input.split_once("prompts > ") {
            let threshold = limit
                .split_once('k')
                .context("Gemini prompt threshold")?
                .0
                .parse::<u64>()?
                * 1000;
            plan.long = Some((
                threshold,
                rates(columns, "prompts > ").context("Gemini long rate")?,
            ));
        }
        if let Some((_, date)) = input.split_once(" starting ") {
            let date = date.lines().next().unwrap_or("").trim_end_matches('.');
            let start = NaiveDate::parse_from_str(date, "%B %e, %Y")?
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp_millis();
            plan.next = Some((
                start,
                rates(columns, " starting ").context("Gemini scheduled rate")?,
            ));
        }
        for id in intro
            .split("[`")
            .skip(1)
            .filter_map(|s| s.split_once("`](/docs/models/").map(|v| v.0))
        {
            if id.starts_with("gemini-") {
                plans.insert(id.to_owned(), plan.clone());
            }
        }
    }
    ensure!(!plans.is_empty(), "Missing Gemini text pricing tables");
    Ok(plans)
}
