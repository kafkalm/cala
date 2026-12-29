//! The authenticated API issues one-use browser tickets. Only the executor owns the PTY.
mod kitty;
mod zsh;

use super::*;
use anyhow::{ensure, Context};
use axum::body::{Body, Bytes};
use futures_util::{SinkExt, StreamExt};
use hyper_util::rt::TokioIo;
use portable_pty::{CommandBuilder, MasterPty, PtySize};
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    tungstenite::{handshake::server::create_response_with_body, protocol::Role, Message},
    WebSocketStream,
};
use uuid::Uuid;

type Socket = WebSocketStream<TokioIo<hyper::upgrade::Upgraded>>;
type Owner = [u8; 32];
type SessionKey = (Owner, Option<Uuid>, Uuid);
struct Ticket {
    task: Option<Uuid>,
    host: Option<String>,
    owner: Owner,
    expires: Instant,
}
#[derive(Default)]
pub(crate) struct Terminals {
    tickets: Mutex<HashMap<Uuid, Ticket>>,
    sessions: Mutex<HashMap<SessionKey, mpsc::Sender<(Socket, Hello)>>>,
}

fn issue(app: &App, task: Option<Uuid>, host: Option<String>, req: &Request<Body>) -> ApiResult {
    let id = Uuid::new_v4();
    let now = Instant::now();
    let mut tickets = app.terminals.tickets.lock().unwrap();
    tickets.retain(|_, t| t.expires > now);
    tickets.insert(
        id,
        Ticket {
            task,
            host,
            owner: pairing::digest(bearer(req).unwrap()),
            expires: now + Duration::from_secs(30),
        },
    );
    Ok(Json(json!({"path":format!("/v1/terminal/{id}")})))
}

pub(super) async fn home_ticket(State(app): State<Arc<App>>, req: Request<Body>) -> ApiResult {
    issue(&app, None, None, &req)
}

pub(super) async fn ticket(
    State(app): State<Arc<App>>,
    Path(task): Path<Uuid>,
    req: Request<Body>,
) -> ApiResult {
    app.db.tasks().get_task(&task.to_string())?;
    issue(&app, Some(task), None, &req)
}
pub(super) async fn remote_ticket(
    State(app): State<Arc<App>>,
    Path((host, task)): Path<(String, Uuid)>,
    req: Request<Body>,
) -> ApiResult {
    issue(&app, Some(task), Some(host), &req)
}

pub(super) async fn connect(
    State(app): State<Arc<App>>,
    Path(id): Path<Uuid>,
    req: Request<Body>,
) -> Result<Response, ApiError> {
    let ticket = app
        .terminals
        .tickets
        .lock()
        .unwrap()
        .remove(&id)
        .filter(|t| t.expires > Instant::now())
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Expired terminal ticket".into()))?;
    upgrade(app, ticket, req)
}

pub(super) async fn executor(
    State(app): State<Arc<App>>,
    Path(task): Path<Uuid>,
    req: Request<Body>,
) -> Result<Response, ApiError> {
    let owner = pairing::digest(bearer(&req).unwrap());
    upgrade(
        app,
        Ticket {
            task: Some(task),
            host: None,
            owner,
            expires: Instant::now(),
        },
        req,
    )
}

fn upgrade(app: Arc<App>, ticket: Ticket, mut req: Request<Body>) -> Result<Response, ApiError> {
    let response = create_response_with_body(&req, Body::empty)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Expected WebSocket".into()))?;
    let upgrade = hyper::upgrade::on(&mut req);
    tokio::spawn(async move {
        let Ok(io) = upgrade.await else { return };
        let mut socket =
            WebSocketStream::from_raw_socket(TokioIo::new(io), Role::Server, None).await;
        let mut shutdown = app.shutdown.subscribe();
        if *shutdown.borrow() {
            return;
        }
        if let (Some(host), Some(task)) = (ticket.host, ticket.task) {
            tokio::select! {
                _=shutdown.changed()=>{},
                result=proxy(&app,&host,task,&mut socket)=>if let Err(err)=result {
                    let _=socket.send(event(json!({"error":err.to_string()}))).await;
                }
            }
            return;
        }
        let mut revoked = app.devices_revoked.subscribe();
        let owner = ticket.owner;
        let authorized = || {
            owner == pairing::digest(&app.token)
                || pairing::authorized_digest(&app.db, owner).unwrap_or(false)
        };
        if !authorized() {
            return;
        }
        let session = attach(&app, ticket.task, owner, socket);
        tokio::pin!(session);
        loop {
            tokio::select! {
                _=&mut session=>break,
                _=shutdown.changed()=>break,
                _=revoked.changed()=>if !authorized(){break},
            }
        }
    });
    Ok(response)
}

fn event(value: Value) -> Message {
    Message::text(value.to_string())
}
async fn proxy(app: &App, host: &str, task: Uuid, client: &mut Socket) -> Result<()> {
    let peer = app.peers.get(host).context("Unknown executor")?;
    let io = app
        .peers
        .upgrade(&peer, &format!("/v1/tasks/{task}/terminal"))
        .await?;
    let mut remote = WebSocketStream::from_raw_socket(io, Role::Client, None).await;
    loop {
        let (from_remote, msg) = tokio::select! {
            msg=remote.next()=>(true,msg),
            msg=client.next()=>(false,msg),
        };
        let Some(msg) = msg else { break };
        match msg? {
            Message::Close(_) => break,
            data @ (Message::Binary(_) | Message::Text(_)) => {
                if from_remote {
                    client.send(data).await?
                } else {
                    remote.send(data).await?
                }
            }
            _ => {}
        }
    }
    let _ = remote.close(None).await;
    let _ = client.close(None).await;
    Ok(())
}

#[derive(Deserialize)]
struct Size {
    cols: u16,
    rows: u16,
}
impl Size {
    fn pty(&self) -> PtySize {
        PtySize {
            cols: self.cols.clamp(2, 1000),
            rows: self.rows.clamp(1, 500),
            ..Default::default()
        }
    }
}
#[derive(Deserialize)]
struct Hello {
    #[serde(flatten)]
    size: Size,
    resume: Option<Uuid>,
    directory: Option<String>,
    #[serde(default)]
    after: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Control {
    Resize(Size),
    Ack(u32),
    Close,
}

struct Shell {
    master: Box<dyn MasterPty + Send>,
    child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
    input: mpsc::Sender<Bytes>,
    output: mpsc::Receiver<Bytes>,
    ready: Message,
    pin: Option<Arc<()>>,
    owner: Option<(std::sync::Weak<App>, String)>,
    _startup: Option<tempfile::TempDir>,
}
impl Drop for Shell {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        // portable-pty waits for a grace period after SIGHUP. Keep the checkout
        // pinned during that wait without blocking a Core worker.
        let pin = self.pin.take();
        let owner = self.owner.take();
        tokio::task::spawn_blocking(move || {
            if !matches!(child.try_wait(), Ok(Some(_))) {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some((app, task)) = owner {
                if let Some(app) = app.upgrade() {
                    let _ = app.touch_directory(&task);
                }
            }
            drop(pin);
        });
    }
}

fn spawn(cwd: PathBuf, size: PtySize, id: Uuid, pin: Option<Arc<()>>) -> Result<Shell> {
    let pair = portable_pty::native_pty_system().openpty(size)?;
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    #[cfg(windows)]
    let (mut cmd, shell) = (
        CommandBuilder::new("powershell.exe"),
        "powershell.exe".to_owned(),
    );
    #[cfg(not(windows))]
    let (mut cmd, shell) = {
        let c = CommandBuilder::new_default_prog();
        let s = c.get_shell();
        (c, s)
    };
    cmd.cwd(&cwd);
    for key in std::env::vars_os()
        .map(|(key, _)| key)
        .filter(|k| k.to_string_lossy().starts_with("CALA_"))
    {
        cmd.env_remove(key);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "Cala");
    cmd.env("CALA_IMAGE_PROTOCOL", "kitty");
    let name = std::path::Path::new(&shell)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let startup = if name == "zsh" {
        // If temporary storage is unavailable, keep the regular shell usable.
        zsh::prepare(&mut cmd).ok()
    } else {
        None
    };
    let child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);
    let (input, mut writes) = mpsc::channel::<Bytes>(32);
    let (reads, output) = mpsc::channel(32);
    std::thread::spawn(move || {
        while let Some(bytes) = writes.blocking_recv() {
            if writer.write_all(&bytes).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        let mut buf = [0; 16384];
        let mut files = kitty::FileTransfers::default();
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            for data in files.push(&buf[..n]) {
                let mut output = Bytes::from(data);
                while !output.is_empty() {
                    let chunk = output.split_to(output.len().min(buf.len()));
                    if reads.blocking_send(chunk).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let ready = event(
        json!({"id":id,"shell":name,"cwd":cwd,"home":std::env::home_dir(),"device":pair_code::device_name()}),
    );
    Ok(Shell {
        master: pair.master,
        child: Some(child),
        input,
        output,
        ready,
        pin,
        owner: None,
        _startup: startup,
    })
}

async fn start(
    app: &App,
    task: Option<Uuid>,
    size: PtySize,
    id: Uuid,
    directory: Option<String>,
) -> Result<Shell> {
    let Some(task) = task else {
        let cwd = std::env::home_dir().context("Missing home directory")?;
        return tokio::task::spawn_blocking(move || spawn(cwd, size, id, None)).await?;
    };
    let task = task.to_string();
    let (mut cwd, _, guard) = app.task_directory(&task).await?;
    if let Some(directory) = directory {
        let path = tokio::fs::canonicalize(cwd.join(directory)).await?;
        ensure!(
            path.starts_with(&cwd) && path.is_dir(),
            "Invalid terminal directory"
        );
        cwd = path;
    }
    let pin = app
        .db
        .tasks()
        .get_task(&task)?
        .worktree
        .map(|p| app.worktrees.pin_terminal(&p));
    drop(guard);
    tokio::task::spawn_blocking(move || spawn(cwd, size, id, pin)).await?
}

struct Registration<'a>(&'a Terminals, SessionKey);
impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.0.sessions.lock().unwrap().remove(&self.1);
    }
}

async fn attach(
    app: &Arc<App>,
    task: Option<Uuid>,
    owner: Owner,
    mut socket: Socket,
) -> Result<()> {
    let Some(Ok(Message::Text(text))) =
        tokio::time::timeout(Duration::from_secs(15), socket.next()).await?
    else {
        return Ok(());
    };
    let hello: Hello = serde_json::from_str(&text)?;
    if let Some(id) = hello.resume {
        let sender = app
            .terminals
            .sessions
            .lock()
            .unwrap()
            .get(&(owner, task, id))
            .cloned();
        if let Some(sender) = sender {
            let _ = sender.send((socket, hello)).await;
        } else {
            socket.send(event(json!({"expired":true}))).await?;
            socket.close(None).await?;
        }
        return Ok(());
    }
    let id = Uuid::new_v4();
    let mut shell = match start(app, task, hello.size.pty(), id, hello.directory).await {
        Ok(shell) => shell,
        Err(err) => {
            socket
                .send(event(json!({"error":format!("{err:#}")})))
                .await?;
            socket.close(None).await?;
            return Ok(());
        }
    };
    shell.owner = task.map(|t| (Arc::downgrade(app), t.to_string()));
    let _process = shell
        .child
        .as_ref()
        .and_then(|child| child.process_id())
        .map(|pid| {
            // Global PTYs have no task. Only the host resource panel sees this owner.
            let owner = task.map(|id| id.to_string()).unwrap_or_default();
            app.processes
                .register(&owner, crate::processes::Kind::Terminal, pid)
        });
    let (sender, mut reconnect) = mpsc::channel(1);
    let _registered = Registration(&app.terminals, (owner, task, id));
    app.terminals
        .sessions
        .lock()
        .unwrap()
        .insert(_registered.1, sender);
    let mut window = Window::default();
    loop {
        let next = tokio::select! {
            next=reconnect.recv()=>next,
            result=serve(&mut socket,&mut shell,&mut window)=>{
                let _=socket.close(None).await;
                drop(socket);
                if result.is_ok(){return Ok(())}
                tokio::time::timeout(Duration::from_secs(60),reconnect.recv()).await?
            }
        };
        let Some((new_socket, hello)) = next else {
            break;
        };
        socket = new_socket;
        window.ack(hello.after);
        shell.master.resize(hello.size.pty())?;
    }
    Ok(())
}

// Backpressure is tied to xterm's parser, not the speed of the browser's network queue.
#[derive(Default)]
struct Window {
    seq: u32,
    pending: VecDeque<(u32, Bytes)>,
}
impl Window {
    fn ack(&mut self, n: u32) {
        while self.pending.front().is_some_and(|(seq, _)| *seq <= n) {
            self.pending.pop_front();
        }
    }
}
async fn serve(socket: &mut Socket, shell: &mut Shell, window: &mut Window) -> Result<()> {
    socket.send(shell.ready.clone()).await?;
    for (_, data) in &window.pending {
        socket.send(Message::Binary(data.clone())).await?
    }
    loop {
        tokio::select! {
            data=shell.output.recv(),if window.pending.len()<32=>{
                let Some(bytes)=data else{
                    let status=shell.child.as_mut().unwrap().try_wait()?.map(|s|s.exit_code());
                    socket.send(event(json!({"exit":status}))).await?;
                    return Ok(())
                };
                window.seq+=1;
                let mut frame=Vec::with_capacity(bytes.len()+4);
                frame.extend_from_slice(&window.seq.to_be_bytes());
                frame.extend_from_slice(&bytes);
                let frame=Bytes::from(frame);
                window.pending.push_back((window.seq,frame.clone()));
                socket.send(Message::Binary(frame)).await?;
            }
            msg=socket.next()=>match msg.context("Disconnected")??{
                Message::Text(t)=>match serde_json::from_str(&t)?{
                    Control::Ack(n)=>window.ack(n),
                    Control::Resize(size)=>shell.master.resize(size.pty())?,
                    Control::Close=>return Ok(()),
                },
                Message::Binary(bytes)=>{
                    ensure!(bytes.len()<=65536,"Input frame too large");
                    shell.input.send(bytes).await?;
                },
                Message::Close(_)=>{socket.flush().await?;anyhow::bail!("Disconnected")},
                _=>{}
            }
        }
    }
}
