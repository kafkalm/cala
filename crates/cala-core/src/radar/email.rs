use anyhow::{ensure, Context, Result};
use mail_parser::MessageParser;
use std::{
    collections::BTreeSet,
    env,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};
use url::Url;

type Item = (String, String, Option<String>);

pub(crate) mod gmail;
mod setup;
pub(crate) use setup::{accounts, connect, discover, folders, Setup};

#[derive(serde::Deserialize, serde::Serialize)]
struct Mailbox {
    host: String,
    user: Option<String>,
    password: String,
    port: Option<u16>,
}

fn credentials(config: &std::path::Path, address: &str) -> Result<Mailbox> {
    // Keep polling sources created by older Cores with their original settings.
    if !address.contains('@') {
        let setting = |key| {
            env::var(format!("CALA_IMAP_{address}_{key}"))
                .with_context(|| format!("Missing legacy IMAP setting for {address}: {key}"))
        };
        return Ok(Mailbox {
            host: setting("HOST")?,
            user: Some(setting("USER")?),
            password: setting("PASSWORD")?,
            port: env::var(format!("CALA_IMAP_{address}_PORT"))
                .ok()
                .map(|p| p.parse())
                .transpose()
                .context("Invalid IMAP port")?,
        });
    }
    setup::load(config)?
        .remove(address)
        .with_context(|| format!("Configure {address} in {}", config.display()))
}

pub(super) fn read(
    config: &std::path::Path,
    account: &str,
    folder: &str,
    cursor: Option<&str>,
) -> Result<(Vec<Item>, Option<String>)> {
    let mailbox = credentials(config, account)?;
    let mut session = mailbox.login(account)?;
    let result = poll(&mut session, folder, cursor);
    let _ = session.logout();
    result
}

impl Mailbox {
    fn login(&self, account: &str) -> Result<imap::Session<native_tls::TlsStream<TcpStream>>> {
        let host = self.host.as_str();
        let user = self.user.as_deref().unwrap_or(account);
        let port = self.port.unwrap_or(993);
        let timeout = Duration::from_secs(15);
        let mut socket = None;
        for addr in (host, port).to_socket_addrs()? {
            if let Ok(stream) = TcpStream::connect_timeout(&addr, timeout) {
                socket = Some(stream);
                break;
            }
        }
        let stream = socket.context("Could not connect to IMAP host")?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        let tls = native_tls::TlsConnector::new()?.connect(host, stream)?;
        let mut client = imap::Client::new(tls);
        client.read_greeting()?;
        client.login(user, &self.password).map_err(|_| {
            anyhow::anyhow!("IMAP login failed. Check the mailbox username and app password")
        })
    }
}

fn poll<T: Read + Write>(
    session: &mut imap::Session<T>,
    folder: &str,
    cursor: Option<&str>,
) -> Result<(Vec<Item>, Option<String>)> {
    let mailbox = session.examine(folder)?;
    let validity = mailbox
        .uid_validity
        .context("IMAP folder has no UIDVALIDITY")?;
    let next = mailbox.uid_next.context("IMAP folder has no UIDNEXT")?;
    // First connection establishes the baseline. A rebuilt folder gets a new UID namespace.
    let start = match cursor {
        Some(raw) => {
            let (previous, first): (u32, u32) = serde_json::from_str(raw)?;
            if previous == validity {
                first
            } else {
                next
            }
        }
        None => next,
    };
    let mut items = Vec::new();
    let mut resume = next;
    if start < next {
        let mut ids: Vec<_> = session
            .uid_search(format!("UID {start}:{}", next - 1))?
            .into_iter()
            .collect();
        ids.sort_unstable();
        if let Some(&first_unread) = ids.get(16) {
            resume = first_unread;
            ids.truncate(16);
        }
        for uid in ids {
            let messages = session.uid_fetch(uid.to_string(), "(UID BODY.PEEK[]<0.262144>)")?;
            for message in messages.iter() {
                ensure!(message.uid == Some(uid), "Unexpected IMAP UID");
                let raw = message.body().context("Missing IMAP body")?;
                items.extend(decode(raw, &format!("{validity}:{uid}")));
            }
        }
    }
    Ok((items, Some(serde_json::to_string(&(validity, resume))?)))
}

fn x_post(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim_end_matches(['.', ',', ')', ']'])).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let url = if matches!(url.host_str(), Some("www.google.com" | "google.com"))
        && url.path() == "/url"
    {
        let (_, target) = url
            .query_pairs()
            .find(|(key, _)| key == "url" || key == "q")?;
        Url::parse(&target).ok()?
    } else {
        url
    };
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("x.com" | "twitter.com" | "www.x.com" | "www.twitter.com" | "mobile.twitter.com")
        )
    {
        return None;
    }
    let parts: Vec<_> = url.path_segments()?.collect();
    let id = match parts.as_slice() {
        [_, "status", id, ..] | ["i", "web", "status", id, ..] => *id,
        _ => return None,
    };
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("https://x.com/i/web/status/{id}"))
}

fn decode(raw: &[u8], fallback: &str) -> Vec<Item> {
    let Some(mail) = MessageParser::default().parse(raw) else {
        return Vec::new();
    };
    let body = mail.body_text(0).unwrap_or_default();
    let text = format!("{}\n{}", mail.subject().unwrap_or_default(), body.trim())
        .trim()
        .chars()
        .take(12000)
        .collect::<String>();
    if text.is_empty() {
        return Vec::new();
    }
    let html = mail.body_html(0).unwrap_or_default();
    let mut posts = BTreeSet::new();
    for part in [&*body, &*html] {
        for (offset, _) in part.match_indices("https://") {
            let raw = part[offset..]
                .split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
                .next()
                .unwrap_or("");
            if let Some(post) = x_post(&raw.replace("&amp;", "&")) {
                posts.insert(post);
            }
        }
    }
    if posts.is_empty() {
        return vec![(
            format!("mail:{}", mail.message_id().unwrap_or(fallback)),
            text,
            None,
        )];
    }
    posts
        .into_iter()
        .map(|url| (url.clone(), text.clone(), Some(url)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_generic_encoded_mail_and_keeps_identity() {
        let mail=b"Message-ID: <abc@test>\r\nSubject: Help\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHi=21";
        assert_eq!(
            decode(mail, "1:2"),
            vec![("mail:abc@test".into(), "Help\nHi!".into(), None)]
        );
    }
    #[test]
    fn extracts_original_from_notification_and_alert() {
        let mail=b"Content-Type: text/html\r\nSubject: Mention\r\n\r\n<a href=\"https://www.google.com/url?q=https%3A%2F%2Fx.com%2Ffoo%2Fstatus%2F123\">Update</a> https://twitter.com/foo/status/123?s=1";
        let items = decode(mail, "0");
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].2.as_deref(),
            Some("https://x.com/i/web/status/123")
        );
        assert!(x_post("https://x.com.example.org/foo/status/123").is_none());
    }
}

#[cfg(test)]
mod protocol_tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        thread,
    };

    #[test]
    fn read_only_poll_resumes_at_saved_uid_and_handles_a_rebuilt_folder() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let mut socket = BufReader::new(listener.accept().unwrap().0);
            socket.get_mut().write_all(b"* OK ready\r\n").unwrap();
            let mail = "Subject: Hello\r\n\r\nFeedback";
            for (command, reply) in [
                ("LOGIN", String::new()),
                (
                    "EXAMINE",
                    "* OK [UIDVALIDITY 9] ids\r\n* OK [UIDNEXT 42] next\r\n".into(),
                ),
                (
                    "EXAMINE",
                    "* OK [UIDVALIDITY 9] ids\r\n* OK [UIDNEXT 43] next\r\n".into(),
                ),
                ("UID SEARCH UID 42:42", "* SEARCH 42\r\n".into()),
                (
                    "UID FETCH 42 (UID BODY.PEEK[]<0.262144>)",
                    format!(
                        "* 1 FETCH (UID 42 BODY[]<0> {{{}}}\r\n{mail})\r\n",
                        mail.len()
                    ),
                ),
                (
                    "EXAMINE",
                    "* OK [UIDVALIDITY 10] ids\r\n* OK [UIDNEXT 2] next\r\n".into(),
                ),
            ] {
                let mut line = String::new();
                socket.read_line(&mut line).unwrap();
                let (tag, actual) = line.trim_end().split_once(' ').unwrap();
                assert!(actual.to_ascii_uppercase().starts_with(command), "{actual}");
                write!(socket.get_mut(), "{reply}{tag} OK done\r\n").unwrap();
            }
        });
        let mut client = imap::Client::new(TcpStream::connect(address).unwrap());
        client.read_greeting().unwrap();
        let mut session = client.login("fixture", "test").map_err(|(e, _)| e).unwrap();
        let (first, cursor) = poll(&mut session, "INBOX", None).unwrap();
        assert!(first.is_empty());
        let (items, cursor) = poll(&mut session, "INBOX", cursor.as_deref()).unwrap();
        assert_eq!(
            items,
            vec![("mail:9:42".into(), "Hello\nFeedback".into(), None)]
        );
        let (items, cursor) = poll(&mut session, "INBOX", cursor.as_deref()).unwrap();
        assert!(items.is_empty());
        assert_eq!(cursor.as_deref(), Some("[10,2]"));
        server.join().unwrap();
    }
}
