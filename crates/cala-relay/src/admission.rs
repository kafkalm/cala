//! Static self-hosting keys and opt-in, locally verified Cala Relay leases.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::time::Instant;

pub struct Admission {
    keys: HashSet<String>,
    issuer: Option<Issuer>,
}

struct Issuer {
    name: String,
    audience: String,
    key: VerifyingKey,
}

pub struct Grant {
    pub route: String,
    pub deadline: Option<Instant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    alg: String,
    typ: String,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    sub: String,
    iat: u64,
    exp: u64,
}

impl Admission {
    pub fn load() -> Result<Self> {
        let mut keys = HashSet::new();
        if let Ok(list) = env::var("CALA_RELAY_HOST_KEYS") {
            for key in list.split(',') {
                ensure!(
                    key.len() >= 32,
                    "Use independent host keys of at least 32 characters"
                );
                keys.insert(format!("{:x}", Sha256::digest(key)));
            }
        }
        let issuer = match (
            env::var("CALA_RELAY_ISSUER").ok(),
            env::var("CALA_RELAY_AUDIENCE").ok(),
            env::var("CALA_RELAY_PUBLIC_KEY").ok(),
        ) {
            (None, None, None) => None,
            (Some(name), Some(audience), Some(key)) if !name.is_empty() && !audience.is_empty() => {
                let bytes: [u8; 32] = B64
                    .decode(key)?
                    .try_into()
                    .ok()
                    .context("Invalid Relay issuer key length")?;
                let key = VerifyingKey::from_bytes(&bytes)
                    .ok()
                    .context("Invalid Relay issuer key")?;
                Some(Issuer {
                    name,
                    audience,
                    key,
                })
            }
            _ => anyhow::bail!(
                "Set CALA_RELAY_ISSUER, CALA_RELAY_AUDIENCE and CALA_RELAY_PUBLIC_KEY together"
            ),
        };
        ensure!(
            !keys.is_empty() || issuer.is_some(),
            "Configure host keys or a Relay issuer"
        );
        Ok(Self { keys, issuer })
    }

    pub fn authenticate(&self, token: &str) -> Option<Grant> {
        if !self.keys.is_empty() {
            let route = format!("{:x}", Sha256::digest(token));
            if self.keys.contains(&route) {
                return Some(Grant {
                    route,
                    deadline: None,
                });
            }
        }
        self.issuer.as_ref()?.verify(token, SystemTime::now())
    }
}

impl Issuer {
    fn verify(&self, token: &str, now: SystemTime) -> Option<Grant> {
        let (signed, sig) = token.rsplit_once('.')?;
        let (head, payload) = signed.split_once('.')?;
        let header: Header = serde_json::from_slice(&B64.decode(head).ok()?).ok()?;
        if header.alg != "Ed25519" || header.typ != "cala-relay+jwt" {
            return None;
        }
        let signature = Signature::from_slice(&B64.decode(sig).ok()?).ok()?;
        self.key.verify_strict(signed.as_bytes(), &signature).ok()?;
        let c: Claims = serde_json::from_slice(&B64.decode(payload).ok()?).ok()?;
        let elapsed = now.duration_since(UNIX_EPOCH).ok()?;
        if c.iss != self.name
            || c.aud != self.audience
            || c.sub.len() != 64
            || !c.sub.bytes().all(|b| matches!(b,b'0'..=b'9' | b'a'..=b'f'))
            || c.iat > elapsed.as_secs() + 5
            || c.exp <= elapsed.as_secs()
            || c.exp <= c.iat
            || c.exp - c.iat > 900
        {
            return None;
        }
        Some(Grant {
            route: c.sub,
            deadline: Some(Instant::now() + (Duration::from_secs(c.exp) - elapsed)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    #[test]
    fn only_accept_live_leases_for_this_relay() {
        let key = SigningKey::from_bytes(&[42; 32]);
        let issuer = Issuer {
            name: "cloud".into(),
            audience: "relay".into(),
            key: key.verifying_key(),
        };
        let route = "a".repeat(64);
        let claims = json!({"iss":"cloud","aud":"relay","sub":route,"iat":100,"exp":200});
        let header = json!({"alg":"Ed25519","typ":"cala-relay+jwt"});
        let sign = |h: &serde_json::Value, c: &serde_json::Value| {
            let data = format!(
                "{}.{}",
                B64.encode(h.to_string()),
                B64.encode(c.to_string())
            );
            format!(
                "{}.{}",
                data,
                B64.encode(key.sign(data.as_bytes()).to_bytes())
            )
        };
        let now = UNIX_EPOCH + Duration::from_secs(150);
        let valid = sign(&header, &claims);
        assert_eq!(issuer.verify(&valid, now).unwrap().route, route);
        for (field, value) in [
            ("iss", json!("other")),
            ("aud", json!("other")),
            ("sub", json!("x")),
            ("iat", json!(160)),
            ("exp", json!(150)),
            ("exp", json!(1001)),
        ] {
            let mut bad = claims.clone();
            bad[field] = value;
            assert!(issuer.verify(&sign(&header, &bad), now).is_none());
        }
        let mut wrong = header.clone();
        wrong["alg"] = json!("none");
        assert!(issuer.verify(&sign(&wrong, &claims), now).is_none());
        let forged = valid.replace(
            &B64.encode(claims.to_string()),
            &B64.encode(claims.to_string().replace(&route, &"b".repeat(64))),
        );
        assert!(issuer.verify(&forged, now).is_none());
    }
}
