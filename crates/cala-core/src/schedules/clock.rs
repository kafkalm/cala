use super::*;
use jiff::{tz::TimeZone, Timestamp};
pub(super) fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

// Advance from the planned tick, so late polling and sleep never shift the cadence.
pub(super) fn interval_next(minutes: i32, anchor: i64, after: i64) -> Result<i64> {
    ensure!(minutes > 0, "Use a positive number of minutes");
    let period = i64::from(minutes) * 60_000;
    Ok(after + period - (after - anchor).rem_euclid(period))
}

pub(super) fn next(zone: &str, time: &str, days: &[u8], after: i64) -> Result<i64> {
    let zone = TimeZone::get(zone)?;
    let (hour, minute) = time.split_once(':').context("Use HH:MM")?;
    ensure!(
        hour.len() == 2
            && minute.len() == 2
            && hour
                .bytes()
                .chain(minute.bytes())
                .all(|b| b.is_ascii_digit()),
        "Use HH:MM"
    );
    let (h, m) = (hour.parse::<i8>()?, minute.parse::<i8>()?);
    ensure!(
        h < 24 && m < 60 && !days.is_empty() && days.iter().all(|i| (1..=7).contains(i)),
        "Choose weekdays (Monday=1) and a valid time"
    );
    let mut date = Timestamp::from_millisecond(after)?
        .to_zoned(zone.clone())
        .date();
    // Advance calendar days, not 24-hour offsets. Compatible DST resolution
    // runs once on a fold and moves through the gap on a spring transition.
    for _ in 0..8 {
        if days.contains(&(date.weekday().to_monday_one_offset() as u8)) {
            let t = date
                .at(h, m, 0, 0)
                .to_zoned(zone.clone())?
                .timestamp()
                .as_millisecond();
            if t > after {
                return Ok(t);
            }
        }
        date = date.tomorrow()?;
    }
    bail!("No next run")
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Rule {
    Every(i32),
    Cron(String),
    At(String),
}

// A missing rule is the original weekly schedule.
pub(super) fn occurrence(
    rule: Option<&Rule>,
    zone: &str,
    time: &str,
    days: &[u8],
    after: i64,
    anchor: i64,
) -> Result<i64> {
    let Some(rule) = rule else {
        return next(zone, time, days, after);
    };
    let zone = TimeZone::get(zone)?;
    match rule {
        Rule::Every(n) => interval_next(*n, anchor, after),
        Rule::Cron(pattern) => {
            ensure!(
                pattern.split_whitespace().count() == 5,
                "Expected five cron fields"
            );
            let cron = pattern.parse::<croner::Cron>()?;
            let from = Timestamp::from_millisecond(after)?.to_zoned(zone);
            Ok(cron
                .find_next_occurrence(&from, false)?
                .timestamp()
                .as_millisecond())
        }
        Rule::At(local) => {
            let date = jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M", local)?;
            Ok(date.to_zoned(zone)?.timestamp().as_millisecond())
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Preview {
    zone: String,
    time: Option<String>,
    days: Option<String>,
    every: Option<i32>,
    cron: Option<String>,
    at: Option<String>,
}

impl Preview {
    pub(crate) fn due(self, stamp: i64) -> Result<i64> {
        let rule = match (
            self.every,
            self.cron,
            self.at,
            self.time.as_ref(),
            self.days.as_ref(),
        ) {
            (Some(n), None, None, None, None) => Some(Rule::Every(n)),
            (None, Some(s), None, None, None) => Some(Rule::Cron(s)),
            (None, None, Some(s), None, None) => Some(Rule::At(s)),
            (None, None, None, Some(_), Some(_)) => None,
            _ => bail!("Choose one schedule"),
        };
        let days = self
            .days
            .iter()
            .flat_map(|s| s.split(','))
            .map(str::parse)
            .collect::<Result<Vec<u8>, _>>()?;
        let due = occurrence(
            rule.as_ref(),
            &self.zone,
            self.time.as_deref().unwrap_or_default(),
            &days,
            stamp,
            stamp,
        )?;
        ensure!(due > stamp, "Choose a future date and time");
        Ok(due)
    }
}

// Fixed intervals can be counted directly. For calendar schedules don't
// replay an unbounded outage under the writer lock. A missing count means
// the exact number is unknown, never that the deadline was moved.
pub(super) fn merged(
    rule: Option<&Rule>,
    zone: &str,
    time: &str,
    days: &[u8],
    planned: i64,
    stamp: i64,
) -> Result<Option<i64>> {
    if let Some(Rule::Every(n)) = rule {
        ensure!(*n > 0, "Use a positive number of minutes");
        return Ok(Some((stamp - planned) / (i64::from(*n) * 60_000) + 1));
    }
    if matches!(rule, Some(Rule::At(_))) || stamp - planned < 60_000 {
        return Ok(Some(1));
    }
    let mut tick = planned;
    for count in 1..=64 {
        tick = occurrence(rule, zone, time, days, tick, tick)?;
        if tick > stamp {
            return Ok(Some(count));
        }
    }
    Ok(None)
}
