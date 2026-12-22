//! One encrypted HTTP byte stream, carried either directly over WebSocket or
//! through the broker. API handlers see the ordinary authenticated Core request.
use crate::peers::stream::copy_frames;
use anyhow::{ensure, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    net::SocketAddr,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tokio_rustls::{
    rustls::{
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
        ServerConfig,
    },
    TlsAcceptor,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
    MaybeTlsStream, WebSocketStream,
};
use url::Url;

pub(crate) const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Offer {
    pub origin: Url,
    pub route: String,
    pub certificate: String,
}
impl Offer {
    pub fn validate(&self) -> Result<()> {
        super::peers::origin(
            self.origin.as_str(),
            !super::peers::is_loopback(&self.origin),
        )?;
        ensure!(
            self.route.len() == 64 && self.route.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid Relay route"
        );
        Ok(())
    }
}

pub(crate) struct Host {
    pub offer: Offer,
    pub key: String,
    identity: Arc<Identity>,
    connected: AtomicBool,
}

// Already-paired devices still use this identity on LAN after the relay is removed.
pub(crate) struct Identity {
    certificate: String,
    tls: TlsAcceptor,
}
impl Identity {
    pub fn load(dir: &Path) -> Result<Arc<Self>> {
        let path = dir.join("relay-identity.json");
        let (cert, private): (String, String) = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let identity = rcgen::generate_simple_self_signed(vec![
                    "localhost".into(),
                    "127.0.0.1".into(),
                ])?;
                let pair = (
                    base64::encode(identity.cert.der()),
                    base64::encode(identity.key_pair.serialize_der()),
                );
                use std::io::Write;
                let temp = dir.join("relay-identity.tmp");
                let mut options = std::fs::OpenOptions::new();
                options.create(true).truncate(true).write(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(&temp)?;
                file.write_all(&serde_json::to_vec(&pair)?)?;
                file.sync_all()?;
                std::fs::rename(temp, path)?;
                pair
            }
            Err(e) => return Err(e.into()),
        };
        let config =
            ServerConfig::builder_with_protocol_versions(&[&tokio_rustls::rustls::version::TLS13])
                .with_no_client_auth()
                .with_single_cert(
                    vec![CertificateDer::from(base64::decode(&cert)?)],
                    PrivatePkcs8KeyDer::from(base64::decode(private)?).into(),
                )?;
        Ok(Arc::new(Self {
            certificate: cert,
            tls: Arc::new(config).into(),
        }))
    }

    async fn serve(&self, addr: SocketAddr, encrypted: tokio::io::DuplexStream) -> Result<()> {
        let mut tls = tokio::time::timeout(HANDSHAKE_TIMEOUT, self.tls.accept(encrypted)).await??;
        let mut core = TcpStream::connect(addr).await?;
        tokio::io::copy_bidirectional(&mut tls, &mut core).await?;
        Ok(())
    }

    pub async fn direct(self: Arc<Self>, addr: SocketAddr, mut ws: axum::extract::ws::WebSocket) {
        use axum::extract::ws::Message as Frame;
        let (encrypted, mut pipe) = tokio::io::duplex(65536);
        let pump = async {
            let mut buf = [0u8; 16384];
            loop {
                tokio::select! {
                    read = pipe.read(&mut buf) => {
                        let n = read?;
                        if n == 0 { break; }
                        ws.send(Frame::binary(buf[..n].to_vec())).await?;
                    }
                    frame = ws.recv() => match frame.transpose()? {
                        Some(Frame::Binary(bytes)) => pipe.write_all(&bytes).await?,
                        Some(Frame::Ping(_) | Frame::Pong(_)) => {}
                        _ => break,
                    }
                }
            }
            Ok::<_, anyhow::Error>(())
        };
        tokio::select! {
            _ = self.serve(addr, encrypted) => {}
            _ = pump => {}
        }
    }
}

impl Host {
    pub fn new(identity: Arc<Identity>, origin: Url, key: String) -> Result<Arc<Self>> {
        ensure!(key.len() >= 32, "Invalid Relay registration key");
        let offer = Offer {
            origin,
            route: format!("{:x}", Sha256::digest(&key)),
            certificate: identity.certificate.clone(),
        };
        offer.validate()?;
        Ok(Arc::new(Self {
            offer,
            key,
            identity,
            connected: AtomicBool::new(false),
        }))
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub async fn control(&self) -> Result<Socket> {
        open(&self.offer.origin, "/control", Some(&self.key)).await
    }

    pub fn start(self: Arc<Self>, addr: SocketAddr, socket: Option<Socket>) -> JoinHandle<()> {
        self.connected.store(socket.is_some(), Ordering::Relaxed);
        tokio::spawn(self.run(addr, socket))
    }

    async fn run(self: Arc<Self>, addr: SocketAddr, mut initial: Option<Socket>) {
        let mut delay = 1;
        loop {
            let connection = match initial.take() {
                Some(socket) => Ok(socket),
                None => self.control().await,
            };
            if let Ok(mut ws) = connection {
                self.connected.store(true, Ordering::Relaxed);
                delay = 1;
                while let Ok(Some(Ok(msg))) =
                    tokio::time::timeout(Duration::from_secs(65), ws.next()).await
                {
                    match msg {
                        Message::Text(id) if uuid::Uuid::parse_str(&id).is_ok() => {
                            let host = self.clone();
                            tokio::spawn(async move {
                                if let Ok(ws) = open(
                                    &host.offer.origin,
                                    &format!("/attach/{id}"),
                                    Some(&host.key),
                                )
                                .await
                                {
                                    let (encrypted, pipe) = tokio::io::duplex(65536);
                                    tokio::select! {
                                        _ = copy_frames(ws, pipe) => {}
                                        _ = host.identity.serve(addr, encrypted) => {}
                                    }
                                }
                            });
                        }
                        Message::Ping(_) => {
                            if ws.flush().await.is_err() {
                                break;
                            }
                        }
                        _ => break,
                    }
                }
            }
            self.connected.store(false, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(delay)).await;
            delay = (delay * 2).min(30);
        }
    }
}

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
pub(crate) async fn open(origin: &Url, path: &str, key: Option<&str>) -> Result<Socket> {
    let mut url = origin.join(path)?;
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme)
        .map_err(|_| anyhow::anyhow!("Invalid WebSocket origin"))?;
    let mut req = url.as_str().into_client_request()?;
    if let Some(key) = key {
        req.headers_mut()
            .insert("authorization", format!("Bearer {key}").parse()?);
    }
    Ok(tokio::time::timeout(HANDSHAKE_TIMEOUT, connect_async(req))
        .await??
        .0)
}

// reqwest owns the inner TLS handshake, pooling, HTTP and upgrade. These
// loopback sockets transport ciphertext only, even before the host is verified.
pub(crate) struct Channel {
    pub url: Url,
    listener: JoinHandle<()>,
}
impl Channel {
    pub fn start(origin: Url, path: String) -> Result<Self> {
        let socket = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        socket.set_nonblocking(true)?;
        let url = format!("https://{}", socket.local_addr()?).parse()?;
        let listener = TcpListener::from_std(socket)?;
        let listener = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let (origin, path) = (origin.clone(), path.clone());
                tokio::spawn(async move {
                    if let Ok(ws) = open(&origin, &path, None).await {
                        let _ = copy_frames(ws, tcp).await;
                    }
                });
            }
        });
        Ok(Self { url, listener })
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        self.listener.abort();
    }
}
