//! One encrypted HTTP byte stream, carried either directly over WebSocket or
//! through the broker. API handlers see the ordinary authenticated Core request.
pub(crate) mod cloud;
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
    auth: Auth,
    identity: Arc<Identity>,
    connected: AtomicBool,
}

enum Auth {
    Static(String),
    Cloud(Arc<cloud::Binding>),
}

pub(crate) struct Control {
    pub socket: Socket,
    pub lease: Option<cloud::Lease>,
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
        let route = format!("{:x}", Sha256::digest(&key));
        Self::create(identity, origin, route, Auth::Static(key))
    }

    pub fn hosted(identity: Arc<Identity>, binding: Arc<cloud::Binding>) -> Result<Arc<Self>> {
        cloud::origin(binding.url.as_str())?;
        Self::create(
            identity,
            binding.relay_url.clone(),
            binding.route.clone(),
            Auth::Cloud(binding),
        )
    }

    fn create(
        identity: Arc<Identity>,
        origin: Url,
        route: String,
        auth: Auth,
    ) -> Result<Arc<Self>> {
        let offer = Offer {
            origin,
            route,
            certificate: identity.certificate.clone(),
        };
        offer.validate()?;
        Ok(Arc::new(Self {
            offer,
            auth,
            identity,
            connected: AtomicBool::new(false),
        }))
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn binding(&self) -> Option<&cloud::Binding> {
        match &self.auth {
            Auth::Static(_) => None,
            Auth::Cloud(b) => Some(b),
        }
    }

    pub fn key(&self) -> Option<&str> {
        match &self.auth {
            Auth::Static(key) => Some(key),
            Auth::Cloud(_) => None,
        }
    }

    pub async fn control(&self) -> Result<Control> {
        let lease = match self.binding() {
            Some(b) => Some(b.lease().await?),
            None => None,
        };
        let key = lease
            .as_ref()
            .map(|l| l.token.as_str())
            .or_else(|| self.key());
        let socket = open(&self.offer.origin, "/control", key).await?;
        Ok(Control { socket, lease })
    }

    pub fn start(self: Arc<Self>, addr: SocketAddr, socket: Option<Control>) -> JoinHandle<()> {
        self.connected.store(socket.is_some(), Ordering::Relaxed);
        tokio::spawn(self.run(addr, socket))
    }

    async fn run(self: Arc<Self>, addr: SocketAddr, mut initial: Option<Control>) {
        let mut delay = 1;
        loop {
            let connection = match initial.take() {
                Some(socket) => Ok(socket),
                None => self.control().await,
            };
            if let Ok(control) = connection {
                self.connected.store(true, Ordering::Relaxed);
                delay = 1;
                let _ = self.serve(addr, control).await;
            }
            self.connected.store(false, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(delay)).await;
            delay = (delay * 2).min(30);
        }
    }

    async fn serve(self: &Arc<Self>, addr: SocketAddr, control: Control) -> Result<()> {
        let Control {
            mut socket,
            mut lease,
        } = control;
        loop {
            let expiry = lease.as_ref().map(|l| l.expires_at);
            let renew = async {
                if let (Some(b), Some(exp)) = (self.binding(), expiry) {
                    return b.renew(exp).await;
                }
                std::future::pending().await
            };
            tokio::pin!(renew);
            let next = loop {
                let frame = tokio::select! {
                    result = &mut renew => break result?,
                    msg = tokio::time::timeout(Duration::from_secs(65), socket.next()) => msg?.transpose()?,
                };
                match frame {
                    Some(Message::Text(id)) if uuid::Uuid::parse_str(&id).is_ok() => {
                        let host = self.clone();
                        let key = lease
                            .as_ref()
                            .map(|l| l.token.clone())
                            .or_else(|| self.key().map(String::from));
                        tokio::spawn(async move {
                            if let Ok(ws) =
                                open(&host.offer.origin, &format!("/attach/{id}"), key.as_deref())
                                    .await
                            {
                                let (encrypted, pipe) = tokio::io::duplex(65536);
                                tokio::select! {
                                    _ = copy_frames(ws,pipe) => {}
                                    _ = host.identity.serve(addr,encrypted) => {}
                                }
                            }
                        });
                    }
                    Some(Message::Ping(_)) => socket.flush().await?,
                    _ => return Ok(()),
                }
            };
            socket
                .send(Message::Text(next.token.clone().into()))
                .await?;
            lease = Some(next);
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
