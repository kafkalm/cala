//! Wire format shared by Core and the native phone client.
use anyhow::{ensure, Result};
use serde::Deserialize;
use serde_json::Value;
use url::Url;

pub const PROTOCOL_VERSION: &str = "2";
const LINK_PREFIX: &str = "cala://pair#";

#[derive(Deserialize)]
pub struct Invitation<R> {
    version: u32,
    pub host_id: String,
    local_url: String,
    remote_url: Option<String>,
    pub code: String,
    pub relay: Option<R>,
}

impl<R> Invitation<R> {
    pub fn endpoints(&self) -> Result<(Url, Option<Url>)> {
        ensure!(
            matches!((self.version, self.relay.is_some()), (1, false) | (2, true))
                && !self.host_id.is_empty()
                && !self.code.is_empty(),
            "Invalid pairing invite"
        );
        Ok((
            origin(&self.local_url, false)?,
            self.remote_url
                .as_deref()
                .map(|url| origin(url, true))
                .transpose()?,
        ))
    }
}

pub fn origin(text: &str, remote: bool) -> Result<Url> {
    let url = Url::parse(text)?;
    ensure!(
        url.has_host()
            && (url.scheme() == "https" || !remote && url.scheme() == "http")
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Invalid host origin"
    );
    Ok(url)
}

pub fn link(invitation: &Value) -> String {
    format!("{LINK_PREFIX}{}", base64::encode(invitation.to_string()))
}

pub fn valid_code(code: &str) -> bool {
    code.len() == 8 && code.bytes().all(|c| c.is_ascii_digit())
}

pub enum PairInput {
    Lookup(String),
    Link(Value),
}

impl PairInput {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        if let Some(encoded) = text.trim().strip_prefix(LINK_PREFIX) {
            return base64::decode(encoded)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                .filter(|row| {
                    row["qr_payload"]["host_id"].is_string()
                        && row["qr_payload"]["code"].is_string()
                })
                .map(Self::Link)
                .ok_or("Invalid or expired pairing invite");
        }
        let code: String = text
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '–'))
            .collect();
        if valid_code(&code) {
            Ok(Self::Lookup(code))
        } else {
            Err("Enter an eight-digit code")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn link_and_code_are_distinct() {
        let invite = json!({"qr_payload":{"host_id":"A","code":"claim"}});
        assert!(matches!(PairInput::parse(&link(&invite)), Ok(PairInput::Link(v)) if v == invite));
        assert!(
            matches!(PairInput::parse(" 0123 – 4567 "), Ok(PairInput::Lookup(code)) if code == "01234567")
        );
        assert!(PairInput::parse("cala://pair#invalid").is_err());
        assert!(PairInput::parse("1234 567").is_err());
    }

    #[test]
    fn versions_pin_the_transport() {
        let mut invite: Invitation<Value> = serde_json::from_value(json!({"host_id":"a","version":1,
            "code":"secret","local_url":"http://mac.local:4318","remote_url":"https://mac.example"})).unwrap();
        assert!(invite.endpoints().is_ok());
        invite.version = 2;
        assert!(invite.endpoints().is_err());
        invite.relay = Some(json!({}));
        assert!(invite.endpoints().is_ok());
        invite.remote_url = Some("http://mac.example".into());
        assert!(invite.endpoints().is_err());
    }
}
