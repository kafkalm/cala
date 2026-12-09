//! A local unpair commits before contacting the host. The outbox contains
//! routing information and a release-only proof, never a usable access token.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
pub(super) struct Pending {
    profile: Profile,
    proof: String,
}

impl Pending {
    pub(super) fn new(active: &Profile) -> Result<Self> {
        let mut profile: Profile = serde_json::from_value(serde_json::to_value(active)?)?;
        let proof = format!("{:x}", Sha256::digest(profile.token.as_bytes()));
        profile.token.clear();
        Ok(Self { profile, proof })
    }

    pub(super) fn save(&self, db: &Connection) -> Result<()> {
        db.execute(
            "INSERT INTO pending_releases(grant_id, payload) VALUES(?,?)",
            params![self.profile.device_id, serde_json::to_string(self)?],
        )?;
        Ok(())
    }

    async fn send(&self, client: &Client, network: &watch::Receiver<Network>) -> bool {
        let profile = &self.profile;
        let route = format!("/v1/pairing/grants/{}", profile.device_id);
        for path in [Path::Lan, Path::Ssh, Path::Tunnel, Path::Relay] {
            let before = network.borrow().clone();
            if path == Path::Lan && !profile.trusts(&before) {
                continue;
            }
            let Some(base) = profile.url(path) else {
                continue;
            };
            let client = profile.route_client(client, path);
            if !route::identity(client, base, &profile.host_id, path).await {
                continue;
            }
            if path == Path::Lan && network.borrow().generation != before.generation {
                continue;
            }
            let Ok(url) = base.join(&route) else { continue };
            let Ok(response) = client
                .delete(url)
                .header("cala-release-proof", &self.proof)
                .timeout(path.request_timeout(Duration::from_secs(8)))
                .send()
                .await
            else {
                continue;
            };
            if response.status() == StatusCode::OK
                && response.json::<Value>().await.ok().is_some_and(|body| {
                    body["state"] == "released" && body["device_id"] == profile.device_id
                })
            {
                return true;
            }
        }
        false
    }
}

pub(super) fn load(db: &Connection) -> Result<Vec<Pending>> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS pending_releases(grant_id TEXT PRIMARY KEY, payload TEXT NOT NULL)")?;
    let mut q = db.prepare("SELECT payload FROM pending_releases")?;
    let rows = q.query_map([], |r| r.get::<_, String>(0))?;
    rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
}

impl Peers {
    pub(super) fn deliver_release(&self, mut pending: Pending) {
        let db = self.db.clone();
        let client = self.client.clone();
        let network = self.network.clone();
        tokio::spawn(async move {
            let mut prepared = false;
            let mut delay = 1;
            loop {
                if !prepared {
                    prepared = pending.profile.prepare().is_ok();
                }
                if prepared && pending.send(&client, &network).await {
                    if db
                        .lock()
                        .unwrap()
                        .execute(
                            "DELETE FROM pending_releases WHERE grant_id=?",
                            [&pending.profile.device_id],
                        )
                        .is_ok()
                    {
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_secs(delay)).await;
                delay = (delay * 2).min(300);
            }
        });
    }
}
