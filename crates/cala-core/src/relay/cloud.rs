//! Only the local host keeps this binding. The account key is used once and
//! only short-lived grants go to the public relay.
use super::*;
use reqwest::Client;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Deserialize, Serialize)]
pub(crate) struct Binding {
    pub url: Url,
    pub relay_url: Url,
    pub route: String,
    host_token: String,
}

#[derive(Deserialize)]
struct Registered {
    relay_url: Url,
    route: String,
    host_token: String,
}

#[derive(Deserialize)]
pub(crate) struct Lease {
    pub token: String,
    pub expires_at: u64,
}

pub(crate) fn origin(value: &str) -> Result<Url> {
    let url = crate::peers::origin(value, false)?;
    ensure!(
        url.scheme() == "https" || crate::peers::is_loopback(&url),
        "Expected an HTTPS origin"
    );
    Ok(url)
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .build()?)
}

impl Binding {
    pub async fn enroll(url: Url, key: &str, name: &str) -> Result<Self> {
        let host: Registered = client()?
            .post(url.join("/v1/hosts")?)
            .bearer_auth(key)
            .json(&serde_json::json!({"name":name}))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Self {
            url,
            relay_url: host.relay_url,
            route: host.route,
            host_token: host.host_token,
        })
    }

    pub async fn release(&self) -> Result<()> {
        let response = client()?
            .delete(self.url.join("/v1/host")?)
            .bearer_auth(&self.host_token)
            .send()
            .await?;
        // An administrator may have already removed this host.
        if response.status() != reqwest::StatusCode::NOT_FOUND {
            response.error_for_status()?;
        }
        Ok(())
    }

    pub async fn lease(&self) -> Result<Lease> {
        let lease: Lease = client()?
            .post(self.url.join("/v1/lease")?)
            .bearer_auth(&self.host_token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        ensure!(
            lease.expires_at > now() && lease.expires_at <= now() + 905,
            "Invalid Relay lease"
        );
        Ok(lease)
    }

    // Renewal never blocks heartbeat or attachment processing. An unavailable
    // issuer does not discard a grant that still has time left.
    pub async fn renew(&self, expires_at: u64) -> Result<Lease> {
        let seconds = expires_at.saturating_sub(now());
        // Spread renewals after a fleet or broker restart.
        let percent = 60 + u64::from(uuid::Uuid::new_v4().as_bytes()[0] % 16);
        tokio::time::sleep(Duration::from_secs((seconds * percent / 100).max(1))).await;
        while now() < expires_at {
            if let Ok(next) = self.lease().await {
                return Ok(next);
            }
            let remaining = expires_at.saturating_sub(now());
            tokio::time::sleep(Duration::from_secs((remaining / 3).clamp(1, 15))).await;
        }
        anyhow::bail!("Relay lease expired")
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
