mod reads;
mod receipts;
mod remote;
use anyhow::{Context, Result, anyhow, bail};
pub(crate) use receipts::{
    RetryKey, is_rejected, message_accepted, transient, unsupported_peer_route,
};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use url::Url;

pub fn data_dir() -> PathBuf {
    env::var_os("CALA_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".cala"))
}

pub fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

#[derive(Clone)]
pub struct Core(Arc<Connection>);
struct Connection {
    base: String,
    token: String,
    client: Client,
    remote: Mutex<remote::Remote>,
    directory_expiry: Mutex<Option<std::time::Instant>>,
}
impl Core {
    pub(crate) fn endpoint() -> String {
        env::var("CALA_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:4318".into())
            .trim_end_matches('/')
            .to_string()
    }

    pub fn connect(exited: &str, timeout: &str) -> Result<Self> {
        let base = Self::endpoint();
        let url = Url::parse(&base)?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(None);
        if local {
            builder = builder.no_proxy();
        }
        let client = builder.build()?;
        let ready = || {
            client
                .get(format!("{base}/health"))
                .timeout(Duration::from_secs(1))
                .send()
                .is_ok_and(|r| r.status().is_success() || r.status().as_u16() == 401)
        };
        if local && !ready() {
            let exe = env::current_exe()?.with_file_name("cala-core");
            let data = data_dir();
            fs::create_dir_all(&data)?;
            let log = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(data.join("core.log"))?;
            let mut command = Command::new(&exe);
            let worker = exe
                .parent()
                .unwrap()
                .join("../Resources/browser/worker.mjs");
            if worker.is_file() && env::var_os("CALA_BROWSER_WORKER").is_none() {
                command.env("CALA_BROWSER_WORKER", worker);
            }
            // Finder supplies only system directories. Preserve an explicit
            // shell's lookup order, then allow local Node and agent installs.
            #[cfg(target_os = "macos")]
            if let Some(path) = env::var_os("PATH") {
                let mut dirs = env::split_paths(&path).collect::<Vec<_>>();
                let mut tools = vec![
                    PathBuf::from("/opt/homebrew/bin"),
                    PathBuf::from("/usr/local/bin"),
                ];
                if let Some(home) = env::home_dir() {
                    tools.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
                }
                for dir in tools {
                    if !dirs.contains(&dir) {
                        dirs.push(dir);
                    }
                }
                command.env("PATH", env::join_paths(dirs)?);
            }
            #[cfg(target_os = "macos")]
            {
                use std::os::unix::process::CommandExt;
                // The dispatch worker blocks SIGCHLD. Inheriting its mask
                // leaves Core waiting forever for the first Git probe.
                // SAFETY: only async-signal-safe calls run after fork, and
                // only the child process's signal mask is changed.
                unsafe {
                    command.pre_exec(|| {
                        let empty: libc::sigset_t = 0;
                        if libc::sigprocmask(libc::SIG_SETMASK, &empty, std::ptr::null_mut()) == -1
                        {
                            return Err(std::io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
            }
            let mut child = command
                .env("CALA_LISTEN", url.authority())
                .env("CALA_DATA_DIR", &data)
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
                .with_context(|| exe.display().to_string())?;
            let log_path = data.join("core.log").display().to_string();
            let mut remaining = 100;
            while !ready() {
                if let Some(status) = child.try_wait()? {
                    let code = status
                        .code()
                        .map_or_else(|| status.to_string(), |n| n.to_string());
                    bail!(exited.replace("{code}", &code).replace("{path}", &log_path))
                }
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            // Core is shared by clients and outlives the window.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            if remaining == 0 {
                bail!(timeout.replace("{path}", &log_path))
            }
        }
        let token = match env::var("CALA_TOKEN") {
            Ok(token) => token,
            Err(_) => fs::read_to_string(data_dir().join("token"))?.trim().into(),
        };
        Ok(Self(Arc::new(Connection {
            base,
            token,
            client,
            remote: Mutex::default(),
            directory_expiry: Mutex::default(),
        })))
    }
    pub(crate) fn is_local(&self) -> bool {
        Url::parse(self.base())
            .is_ok_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
    }
    pub fn base(&self) -> &str {
        &self.0.base
    }
    pub fn content(&self, route: &str) -> Result<(String, Vec<u8>)> {
        let route = self.target(route);
        let response = self
            .0
            .client
            .get(format!("{}/v1/{route}", self.0.base))
            .bearer_auth(&self.0.token)
            .send()
            .map_err(|e| anyhow!(e.without_url()))?;
        let status = response.status();
        let mime = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/plain")
            .split(';')
            .next()
            .unwrap_or("text/plain")
            .to_string();
        let bytes = response.bytes()?;
        if !status.is_success() {
            let err = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
            bail!(
                "{}",
                err["error"]["message"]
                    .as_str()
                    .or(err["error"].as_str())
                    .unwrap_or(status.as_str())
            )
        }
        Ok((mime, bytes.to_vec()))
    }
    pub fn request(&self, method: &str, route: &str, body: Value) -> Result<Value> {
        self.send(method, route, body, None)
    }
    fn exchange(
        &self,
        method: &str,
        route: &str,
        body: &Value,
        key: Option<&str>,
    ) -> Result<(u16, Value)> {
        let url = format!("{}/v1/{route}", self.0.base);
        let mut req = self
            .0
            .client
            .request(method.parse()?, url)
            .bearer_auth(&self.0.token);
        // Core owns the idle deadline for active Git clones and remote
        // operations. A large repository can continue showing progress.
        if !body["clone_url"].is_string()
            && !route.starts_with("hosts/")
            && !route.starts_with("workspace/v2/hosts/")
            && !route.starts_with("extensions/")
            && !route.starts_with("peers/ssh")
            && route != "race-criteria"
        {
            req = req.timeout(Duration::from_secs(35))
        }
        if let Some(key) = key {
            req = req.header("Idempotency-Key", key);
        }
        // A PUT can explicitly clear a value, e.g. the project commander.
        if !body.is_null() || method == "PUT" {
            req = req.json(body);
        }
        let res = req.send().map_err(|e| anyhow!(e.without_url()))?;
        let status = res.status();
        let bytes = res.bytes()?;
        let value = if status.is_server_error() || matches!(status.as_u16(), 408 | 429) {
            // A gateway may return HTML. Preserve the transient status without
            // treating an unparseable client error as a definitive rejection.
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        } else if status.is_success() && bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).with_context(|| format!("Core · {status}"))?
        };
        Ok((status.as_u16(), value))
    }
}

pub fn routed(host: &str, route: &str) -> String {
    if host.is_empty() {
        route.to_owned()
    } else {
        format!("hosts/{}/{route}", enc(host))
    }
}

pub trait Fields {
    fn s(&self, name: &str) -> &str;
    fn n(&self, name: &str) -> i64;
    fn yes(&self, name: &str) -> bool;
    fn items(&self) -> &[Value];
}
impl Fields for Value {
    fn s(&self, name: &str) -> &str {
        self[name].as_str().unwrap_or_default()
    }
    fn n(&self, name: &str) -> i64 {
        self[name].as_i64().unwrap_or_default()
    }
    fn yes(&self, name: &str) -> bool {
        self[name].as_bool().unwrap_or_default()
    }
    fn items(&self) -> &[Value] {
        self.as_array().map(Vec::as_slice).unwrap_or_default()
    }
}

pub fn owner(id: &str) -> String {
    if id.starts_with('[')
        && let Ok([host, _]) = serde_json::from_str::<[String; 2]>(id)
    {
        return host;
    }
    String::new()
}
pub fn resource(kind: &str, id: &str, action: &str) -> String {
    let mut path = format!("{kind}/{}", enc(&super::forms::native_id(id)));
    if !action.is_empty() {
        path.push('/');
        path.push_str(action)
    }
    routed(&owner(id), &path)
}
