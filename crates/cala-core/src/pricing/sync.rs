use super::{store, Source, SOURCES};
use crate::App;
use anyhow::Result;
use reqwest::{header::ACCEPT, Client};
use std::{sync::Arc, time::Duration};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

async fn refresh(app: &App, client: &Client, source: &Source) -> Result<Duration> {
    let checked: i64 = app.db.0.lock().unwrap().query_row(
        "SELECT coalesce((SELECT checked_ms FROM price_sources WHERE id=?),0)",
        [source.id],
        |r| r.get(0),
    )?;
    let age = jiff::Timestamp::now().as_millisecond() - checked;
    if (0..DAY.as_millis() as i64).contains(&age) {
        return Ok(DAY - Duration::from_millis(age as u64));
    }

    let doc = client
        .get(source.url)
        .header(ACCEPT, "text/markdown")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let plans = (source.parse)(&doc)?;
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction()?;
    let now = jiff::Timestamp::now().as_millisecond();
    store::record(&tx, source.id, now, &plans)?;
    tx.execute(
        "INSERT INTO price_sources(id,adapter,checked_ms) VALUES(?1,'public',?2)
        ON CONFLICT(id) DO UPDATE SET checked_ms=excluded.checked_ms",
        rusqlite::params![source.id, now],
    )?;
    tx.commit()?;
    Ok(DAY)
}

pub(crate) async fn run(app: Arc<App>) {
    let Ok(client) = Client::builder().timeout(Duration::from_secs(25)).build() else {
        return;
    };
    let workers = SOURCES.iter().map(|source| async {
        loop {
            let delay = refresh(&app, &client, source).await.unwrap_or_else(|err| {
                eprintln!("Could not refresh {} pricing: {err}", source.id);
                Duration::from_secs(3600)
            });
            tokio::time::sleep(delay).await;
        }
    });
    futures_util::future::join_all(workers).await;
}
