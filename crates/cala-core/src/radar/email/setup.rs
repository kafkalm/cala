use super::{credentials, Mailbox};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
    sync::Mutex,
};

pub(super) fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<BTreeMap<String, T>> {
    match fs::read(path) {
        Ok(data) => serde_json::from_slice(&data).context("Invalid stored mailbox configuration"),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e).context("Could not read stored mailboxes"),
    }
}

pub(super) fn save<T: serde::Serialize + serde::de::DeserializeOwned>(
    path: &Path,
    address: &str,
    mailbox: T,
) -> Result<()> {
    // One Core owns this directory. Serialize just the read/modify/write, after network I/O.
    static WRITER: Mutex<()> = Mutex::new(());
    let _guard = WRITER.lock().unwrap();
    let mut accounts = load(path)?;
    accounts.insert(address.into(), mailbox);
    let data = serde_json::to_vec(&accounts)?;
    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

pub(crate) fn accounts(path: &Path) -> Result<Vec<String>> {
    Ok(load::<Mailbox>(path)?.into_keys().collect())
}

fn provider(address: &str) -> Result<(&'static str, Option<&'static str>)> {
    let (local, domain) = address
        .split_once('@')
        .context("Expected an email address")?;
    ensure!(
        !local.is_empty()
            && !domain.is_empty()
            && domain.len() <= 253
            && domain.split('.').all(|label| !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            && !address.chars().any(|c| c.is_control() || c.is_whitespace()),
        "Expected an email address"
    );
    Ok(match domain.to_ascii_lowercase().as_str() {
        "gmail.com" | "googlemail.com" => ("gmail", Some("imap.gmail.com")),
        "yahoo.com" | "ymail.com" | "rocketmail.com" => ("yahoo", Some("imap.mail.yahoo.com")),
        "qq.com" | "foxmail.com" => ("qq", Some("imap.qq.com")),
        "163.com" => ("netease", Some("imap.163.com")),
        "126.com" => ("netease", Some("imap.126.com")),
        "yeah.net" => ("netease", Some("imap.yeah.net")),
        "icloud.com" | "me.com" | "mac.com" => ("icloud", Some("imap.mail.me.com")),
        "fastmail.com" | "fastmail.fm" => ("fastmail", Some("imap.fastmail.com")),
        "aol.com" => ("aol", Some("imap.aol.com")),
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => {
            ("outlook", Some("outlook.office365.com"))
        }
        _ => ("custom", None),
    })
}

// Use the connector runtime's system-configured DNS resolver. Only the domain
// leaves the Core. A missing runtime or SRV record leaves manual setup available.
async fn imaps_srv(domain: &str) -> Option<(String, u16)> {
    use std::{process::Stdio, time::Duration};
    use tokio::{process::Command, time::timeout};
    let query = r#"
const dns = require('node:dns').promises;
dns.resolveSrv('_imaps._tcp.' + process.argv[1]).then(rows => {
  const eligible = rows.filter(r => r.name && r.name !== '.' && r.port > 0);
  if (!eligible.length) return;
  const priority = Math.min(...eligible.map(r => r.priority));
  const group = eligible.filter(r => r.priority === priority);
  let n = Math.random() * group.reduce((sum,r) => sum + r.weight, 0);
  const row = group.find(r => (n -= r.weight) < 0) || group[0];
  process.stdout.write(JSON.stringify([row.name.replace(/\.$/, ''), row.port]));
}).catch(() => {});"#;
    let output = timeout(
        Duration::from_secs(2),
        Command::new(crate::connectors::install::node(
            &cala_core::data_dir().ok()?,
        ))
        .args(["-e", query, "--", domain])
        .env_clear()
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output(),
    )
    .await
    .ok()?
    .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

pub(crate) async fn discover(address: &str) -> Result<Value> {
    let address = address.trim();
    let (provider, preset) = provider(address)?;
    let discovered = match preset {
        Some(host) => Some((host.to_owned(), 993)),
        None => imaps_srv(address.split_once('@').unwrap().1).await,
    };
    let (host, port) = discovered.map_or((None, 993), |(host, port)| (Some(host), port));
    let oauth = host
        .as_deref()
        .is_some_and(|h| h.eq_ignore_ascii_case("outlook.office365.com"));
    Ok(
        json!({"provider":provider,"host":host,"port":port,"auth":if oauth {"oauth2"} else {"password"},"supported":!oauth,"preferred_auth":if provider=="gmail" && super::gmail::configured() {"google_oauth"}else if oauth {"oauth2"}else{"password"}}),
    )
}

#[derive(Deserialize)]
pub(crate) struct Setup {
    address: String,
    host: Option<String>,
    port: Option<u16>,
    user: Option<String>,
    password: String,
}

fn verify_and_save(
    path: &Path,
    input: Setup,
    verify: impl FnOnce(&Mailbox, &str) -> Result<Vec<String>>,
) -> Result<Value> {
    let address = input.address.trim();
    let (name, preset) = provider(address)?;
    let host = preset.or(input.host.as_deref()).unwrap_or("").trim();
    ensure!(
        !host.is_empty() && !host.chars().any(char::is_whitespace),
        "Enter the IMAP server hostname"
    );
    ensure!(
        !host.eq_ignore_ascii_case("outlook.office365.com"),
        "Microsoft mailboxes require OAuth2, which this connector does not support yet"
    );
    ensure!(!input.password.is_empty(), "Enter the mailbox app password");
    let port = if preset.is_some() {
        993
    } else {
        input.port.unwrap_or(993)
    };
    ensure!(port != 0, "Invalid IMAP port");
    let mailbox = Mailbox {
        host: host.into(),
        port: Some(port),
        user: input
            .user
            .filter(|s| !s.is_empty())
            .or_else(|| (name == "icloud").then(|| address.split_once('@').unwrap().0.to_owned())),
        password: input.password,
    };
    let folders = verify(&mailbox, address)?;
    save(path, address, mailbox)?;
    Ok(json!({"address":address,"folders":folders}))
}

fn list_folders(account: &Mailbox, address: &str) -> Result<Vec<String>> {
    let mut session = account.login(address)?;
    let names = session.list(Some(""), Some("*"))?;
    let folders = names
        .iter()
        .filter(|n| {
            !n.attributes()
                .contains(&imap::types::NameAttribute::NoSelect)
        })
        .map(|n| n.name().to_owned())
        .collect();
    let _ = session.logout();
    Ok(folders)
}

pub(crate) fn connect(path: &Path, input: Setup) -> Result<Value> {
    verify_and_save(path, input, list_folders)
}

pub(crate) fn folders(path: &Path, address: &str) -> Result<Vec<String>> {
    provider(address)?;
    list_folders(&credentials(path, address)?, address)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mailbox_setup_verifies_before_upsert_and_redacts_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("imap.json");
        let input = |address, password| {
            serde_json::from_value(json!({"address":address,"password":password})).unwrap()
        };
        assert!(verify_and_save(
            &path,
            input("me@elsewhere.example", "a"),
            |_, _| unreachable!()
        )
        .is_err());
        for (address, host) in [
            ("me@GMAIL.com", "imap.gmail.com"),
            ("a@yahoo.com", "imap.mail.yahoo.com"),
        ] {
            let result = verify_and_save(&path, input(address, "original"), |account, _| {
                assert_eq!(account.host, host);
                Ok(vec!["INBOX".into()])
            })
            .unwrap();
            assert_eq!(result, json!({"address":address,"folders":["INBOX"]}));
            assert!(
                verify_and_save(&path, input(address, "wrong"), |_, _| anyhow::bail!(
                    "login failed"
                ))
                .is_err()
            );
            assert_eq!(credentials(&path, address).unwrap().password, "original");
        }
        let custom=serde_json::from_value(json!({"address":"feedback@example.com","password":"123","host":"mail.example.com","port":1993,"user":"feedback"})).unwrap();
        verify_and_save(&path, custom, |m, _| {
            assert_eq!(
                (m.host.as_str(), m.port, m.user.as_deref()),
                ("mail.example.com", Some(1993), Some("feedback"))
            );
            Ok(vec![])
        })
        .unwrap();
        assert_eq!(accounts(&path).unwrap().len(), 3);
    }
}
