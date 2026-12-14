//! A paired byte stream uses the same route supervisor and credentials as peer commands.
use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio_tungstenite::{
    tungstenite::{
        handshake::{client::generate_key, derive_accept_key},
        protocol::Role,
        Message,
    },
    WebSocketStream,
};

impl Peers {
    pub(crate) async fn open_stream(&self, peer: &Peer, route: &str) -> Result<DuplexStream> {
        let upgraded = self.upgrade(peer, route).await?;
        let (stream, pipe) = tokio::io::duplex(64 * 1024);
        tokio::spawn(bridge(upgraded, Role::Client, pipe));
        Ok(stream)
    }

    pub(crate) async fn upgrade(&self, peer: &Peer, route: &str) -> Result<reqwest::Upgraded> {
        let mut previous = None;
        loop {
            let lease = peer
                .lease(previous)
                .await
                .map_err(|_| anyhow::anyhow!("Executor offline"))?;
            let key = generate_key();
            let request = peer
                .request(&self.client, lease, Method::GET, route)
                .map_err(|_| anyhow::anyhow!("No endpoint for selected route"))?
                .version(reqwest::Version::HTTP_11)
                .header("connection", "upgrade")
                .header("upgrade", "websocket")
                .header("sec-websocket-version", "13")
                .header("sec-websocket-key", &key);
            let response = tokio::time::timeout(
                lease.path.request_timeout(Duration::from_secs(8)),
                request.send(),
            )
            .await;
            match response {
                Ok(Ok(res)) if res.status() == StatusCode::SWITCHING_PROTOCOLS => {
                    ensure!(
                        res.headers().get("sec-websocket-accept").is_some_and(
                            |v| v.as_bytes() == derive_accept_key(key.as_bytes()).as_bytes()
                        ),
                        "Invalid peer stream handshake"
                    );
                    return Ok(res.upgrade().await?);
                }
                Ok(Ok(res)) if !gateway_failure(&res) => {
                    if res.status() == StatusCode::UNAUTHORIZED {
                        peer.invalidate(lease);
                    }
                    anyhow::bail!("Peer stream rejected: {}", res.status())
                }
                _ => {
                    peer.invalidate(lease);
                    ensure!(previous.is_none(), "No reachable route");
                    previous = Some(lease.sequence);
                }
            }
        }
    }
}
pub(crate) async fn bridge<W, T>(io: W, role: Role, pipe: T) -> Result<()>
where
    W: AsyncRead + AsyncWrite + Unpin,
    T: AsyncRead + AsyncWrite + Unpin,
{
    copy_frames(WebSocketStream::from_raw_socket(io, role, None).await, pipe).await
}

pub(crate) async fn copy_frames<W, T>(mut ws: WebSocketStream<W>, mut pipe: T) -> Result<()>
where
    W: AsyncRead + AsyncWrite + Unpin,
    T: AsyncRead + AsyncWrite + Unpin,
{
    let mut buf = [0u8; 16384];
    loop {
        tokio::select! {
            read = pipe.read(&mut buf) => {
                let n = read?;
                if n == 0 {
                    ws.close(None).await?;
                    break;
                }
                ws.send(Message::binary(buf[..n].to_vec())).await?;
            }
            frame = ws.next() => match frame.transpose()? {
                Some(Message::Binary(bytes)) => pipe.write_all(&bytes).await?,
                Some(Message::Ping(_)) => ws.flush().await?,
                Some(Message::Pong(_)) => {}
                Some(Message::Close(_)) | None => break,
                _ => anyhow::bail!("Expected binary stream"),
            }
        }
    }
    Ok(())
}
