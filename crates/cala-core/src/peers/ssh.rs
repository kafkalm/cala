//! User-owned OpenSSH targets. Only the alias is persisted; the socket is private
//! to this Core process and is recreated on restart.
use super::*;
use std::{path::PathBuf, process::Stdio};
use tokio::{
    process::Command,
    task::JoinHandle,
    time::{sleep, timeout},
};

fn command(target: &str) -> Result<Command> {
    ensure!(
        !target.is_empty()
            && target.len() <= 128
            && !target.starts_with('-')
            && target
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"@._:-[]".contains(&c)),
        "Enter an SSH alias or user@host"
    );
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-T",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=accept-new",
        "-oConnectTimeout=10",
        "-oServerAliveInterval=15",
        "-oServerAliveCountMax=2",
    ])
    .kill_on_drop(true);
    Ok(cmd)
}

async fn remote(target: &str, script: &str, input: Stdio) -> Result<String> {
    // OpenSSH passes remote commands to the account's login shell.
    let script = format!("sh -c '{}'", script.replace("'", "'\\''"));
    let output = timeout(
        Duration::from_secs(180),
        command(target)?
            .args(["--", target, &script])
            .stdin(input)
            .output(),
    )
    .await
    .context("SSH setup timed out")??;
    ensure!(
        output.status.success(),
        "SSH: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

const INSPECT: &str = r#"
set -e
command -v curl >/dev/null || { echo 'Remote host requires curl' >&2; exit 1; }
if curl --noproxy '*' -fsS --max-time 2 http://127.0.0.1:4318/v1/pairing/host >/dev/null 2>&1 ||
   command -v cala-core >/dev/null || test -x "$HOME/.cala/bin/cala-core"; then
    echo ready
else
    uname -sm
fi"#;

const INSTALL: &str = r#"
set -eu
umask 077
dir="$HOME/.cala/bin"
mkdir -p "$dir"
file=$(mktemp "$dir/.core.XXXXXX")
trap 'rm -f "$file"' EXIT
cat > "$file"
[ "$(wc -c < "$file")" -eq "$size" ] || { echo "Incomplete Core upload" >&2; exit 1; }
chmod 700 "$file"
mv "$file" "$dir/cala-core"
"#;

const INVITE: &str = r#"
set -eu
umask 077
base=http://127.0.0.1:4318
ready() { curl --noproxy '*' -fsS --max-time 2 "$base/v1/pairing/host" >/dev/null 2>&1; }
if ! ready; then
    dir="${CALA_DATA_DIR:-$HOME/.cala}"
    mkdir -p "$dir"
    bin=$(command -v cala-core || echo "$HOME/.cala/bin/cala-core")
    CALA_LISTEN=127.0.0.1:4318 nohup "$bin" </dev/null >>"$dir/ssh-core.log" 2>&1 &
    i=0
    until ready; do
        i=$((i+1))
        test "$i" -lt 15 || { echo "Core did not start; see $dir/ssh-core.log" >&2; exit 1; }
        sleep 1
    done
fi
token=${CALA_TOKEN:-$(cat "${CALA_DATA_DIR:-$HOME/.cala}/token")}
printf 'Authorization: Bearer %s\n' "$token" |
    curl --noproxy '*' -fsS --max-time 10 -H @- -H 'Content-Type: application/json' \
        -d '{"local_url":"http://127.0.0.1:4318"}' "$base/v1/pairing/invites"
"#;

pub(super) async fn invitation(target: &str) -> Result<Invitation> {
    let platform = remote(target, INSPECT, Stdio::null()).await?;
    if platform != "ready" {
        let (os, arch) = platform
            .split_once(' ')
            .context("Unknown remote platform")?;
        let os = match os {
            "Darwin" => "macos",
            "Linux" => "linux",
            _ => anyhow::bail!("Unsupported OS: {os}"),
        };
        let arch = match arch {
            "arm64" | "aarch64" => "aarch64",
            "x86_64" => "x86_64",
            _ => anyhow::bail!("Unsupported CPU: {arch}"),
        };
        let asset = format!("cala-core-{os}-{arch}");
        let version = env!("CARGO_PKG_VERSION");
        let download = format!(
            "VERSION={version} ASSET={asset}\n{}",
            include_str!("download-core.sh")
        );
        match remote(target, &download, Stdio::null()).await?.as_str() {
            "installed" => (),
            "unavailable" => upload_fallback(target, os, arch, &asset).await?,
            _ => anyhow::bail!("Unexpected remote install response"),
        }
    }
    #[derive(Deserialize)]
    struct Reply {
        qr_payload: Invitation,
    }
    Ok(serde_json::from_str::<Reply>(&remote(target, INVITE, Stdio::null()).await?)?.qr_payload)
}

async fn upload_fallback(target: &str, os: &str, arch: &str, asset: &str) -> Result<()> {
    let exe = std::env::current_exe()?;
    let binary = if os == std::env::consts::OS && arch == std::env::consts::ARCH {
        exe
    } else {
        std::env::var_os("CALA_SSH_BIN_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| exe.with_file_name("ssh-runtimes"))
            .join(asset)
    };
    let file = std::fs::File::open(&binary).with_context(|| {
        format!(
            "No installable Core for {os}-{arch}. Provide the matching binary at {}",
            binary.display()
        )
    })?;
    let install = format!("size={}\n{INSTALL}", file.metadata()?.len());
    remote(target, &install, file.into()).await?;
    Ok(())
}

pub(super) struct Tunnel {
    pub client: Client,
    pub url: Url,
    task: JoinHandle<()>,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Tunnel {
    pub fn start(target: &str) -> Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("cala-ssh-")
            .tempdir_in("/tmp")?;
        let socket = dir.path().join("core");
        let client = http_client().unix_socket(socket.clone()).build()?;
        let mut cmd = command(target)?;
        cmd.args([
            "-N",
            "-oExitOnForwardFailure=yes",
            "-oStreamLocalBindUnlink=yes",
            "-L",
        ])
        .arg(format!("{}:127.0.0.1:4318", socket.display()))
        .args(["--", target])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        let task = tokio::spawn(async move {
            let _dir = dir;
            loop {
                let _ = cmd.status().await;
                sleep(Duration::from_secs(2)).await;
            }
        });
        Ok(Self {
            client,
            url: Url::parse("http://localhost")?,
            task,
        })
    }
}
