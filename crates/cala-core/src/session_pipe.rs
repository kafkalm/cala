//! A per-process HTTP transport for Cala-launched agents. Named pipes work in a
//! workspace sandbox without opening network access or exporting bearer tokens.
//! Only the 16-byte connection ID is shared. Bodies stream over private pipes.
use anyhow::{Context, Result};
use hyper_util::{rt::TokioIo, service::TowerToHyperService};
use nix::{sys::stat::Mode, unistd::mkfifo};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{self, AsyncReadExt, AsyncWriteExt},
    net::unix::pipe::{self, Receiver, Sender},
    task::{JoinHandle, JoinSet},
};
use uuid::Uuid;

type Channel = io::Join<Receiver, Sender>;
const CONNECT: Duration = Duration::from_secs(5);

fn fifo(path: &Path) -> Result<()> {
    mkfifo(path, Mode::S_IRUSR | Mode::S_IWUSR)?;
    Ok(())
}

// Keep a writer until the peer connects, so opening the reader first never
// produces a spurious EOF. macOS does not support read_write() on Tokio pipes.
fn receiver(path: &Path) -> Result<(Receiver, Sender)> {
    let opts = pipe::OpenOptions::new();
    Ok((opts.open_receiver(path)?, opts.open_sender(path)?))
}

async fn accept(dir: PathBuf) -> Result<Channel> {
    let (mut rx, guard) = receiver(&dir.join("in"))?;
    let mut tx = pipe::OpenOptions::new().open_sender(dir.join("out"))?;
    tx.write_u8(1).await?;
    rx.read_u8().await?;
    drop(guard);
    Ok(io::join(rx, tx))
}

pub struct Server {
    dir: tempfile::TempDir,
    task: JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort()
    }
}

impl Server {
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
    pub fn start(router: axum::Router) -> Result<Self> {
        let dir = tempfile::Builder::new().prefix("cala-").tempdir()?;
        let root = dir.path().to_owned();
        let requests = root.join("connect");
        fifo(&requests)?;
        let (mut rx, guard) = receiver(&requests)?;
        let task = tokio::spawn(async move {
            let _guard = guard;
            let mut clients = JoinSet::new();
            let mut id = [0; 16];
            loop {
                tokio::select! {
                    res = rx.read_exact(&mut id) => {
                        if res.is_err() {
                            break;
                        }
                        let dir = root.join(Uuid::from_bytes(id).to_string());
                        clients.spawn(serve(dir, router.clone()));
                    }
                    Some(_) = clients.join_next() => {}
                }
            }
        });
        Ok(Self { dir, task })
    }
}

async fn serve(dir: PathBuf, router: axum::Router) {
    let Ok(Ok(io)) = tokio::time::timeout(CONNECT, accept(dir)).await else {
        return; // The caller may have cancelled during the handshake.
    };
    let _ = hyper::server::conn::http1::Builder::new()
        .keep_alive(false)
        .serve_connection(TokioIo::new(io), TowerToHyperService::new(router))
        .await;
}

async fn connect(root: &Path) -> Result<Channel> {
    let id = Uuid::new_v4();
    let dir = tempfile::Builder::new()
        .prefix(&id.to_string())
        .rand_bytes(0)
        .tempdir_in(root)?;
    let out = dir.path().join("out");
    let input = dir.path().join("in");
    fifo(&out)?;
    fifo(&input)?;
    let (mut rx, guard) = receiver(&out)?;
    let mut requests = pipe::OpenOptions::new().open_sender(root.join("connect"))?;
    requests.write_all(id.as_bytes()).await?;
    rx.read_u8().await?;
    drop(guard);
    let mut tx = pipe::OpenOptions::new().open_sender(input)?;
    tx.write_u8(1).await?;
    Ok(io::join(rx, tx))
}

pub(crate) async fn send(root: &Path, request: reqwest::Request) -> Result<reqwest::Response> {
    let io = tokio::time::timeout(CONNECT, connect(root))
        .await
        .context("Cala session did not respond")??;
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io)).await?;
    tokio::spawn(conn);
    let mut req = hyper::Request::<reqwest::Body>::try_from(request)?;
    *req.uri_mut() = req
        .uri()
        .path_and_query()
        .context("Invalid Cala route")?
        .as_str()
        .parse()?;
    let response = sender.send_request(req).await?;
    Ok(response.map(reqwest::Body::wrap).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::post, Router};

    #[tokio::test]
    async fn large_parallel_responses_are_isolated_and_expire_on_close() {
        let server =
            Server::start(Router::new().route("/echo", post(|body: String| async move { body })))
                .unwrap();
        let dir = server.path().to_owned();
        let client = reqwest::Client::new();
        let requests = (0..8).map(|index| {
            let dir = dir.clone();
            let data = format!("request-{index} {}", "x".repeat(90000));
            let req = client
                .post("http://localhost/echo")
                .body(data.clone())
                .build()
                .unwrap();
            async move {
                let response = send(&dir, req).await.unwrap();
                assert_eq!(response.text().await.unwrap(), data);
            }
        });
        tokio::time::timeout(
            Duration::from_secs(8),
            futures_util::future::join_all(requests),
        )
        .await
        .unwrap();
        drop(server);
        assert!(!dir.exists());
        assert!(connect(&dir).await.is_err());
    }
}
