//! Nonblocking Core PTY transport. Acknowledgement follows parsing, so the
//! Core's 32-packet window also bounds outstanding work on the UI thread.
use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub(crate) fn io() -> &'static tokio::runtime::Runtime {
    static IO: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    IO.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("cala-io")
            .enable_all()
            .build()
            .expect("start Core socket worker")
    })
}

#[derive(Default, Clone)]
pub struct Link(Option<async_channel::Sender<Message>>);
impl Link {
    fn send(&self, m: Message) {
        if let Some(tx) = &self.0 {
            let _ = tx.try_send(m);
        }
    }
    pub fn write(&self, bytes: &[u8]) {
        for part in bytes.chunks(32768) {
            self.send(Message::binary(part.to_vec()));
        }
    }
    pub fn resize(&self, cols: u16, rows: u16) {
        self.send(Message::text(
            json!({"resize":{"cols":cols,"rows":rows}}).to_string(),
        ))
    }
    pub fn ack(&self, seq: u32) {
        self.send(Message::text(json!({"ack":seq}).to_string()))
    }
}
pub enum Output {
    State(Value),
    Data(u32, tokio_tungstenite::tungstenite::Bytes),
    Failed(String),
}
pub fn connect(core: Core, task: String, hello: Value) -> (Link, async_channel::Receiver<Output>) {
    let (tx, rx) = async_channel::unbounded();
    let (out, events) = async_channel::bounded(34);
    io().spawn(async move {
        if let Err(e) = serve(core, task, hello, rx, &out).await {
            let _ = out.send(Output::Failed(e.to_string())).await;
        }
    });
    (Link(Some(tx)), events)
}
async fn serve(
    core: Core,
    task: String,
    hello: Value,
    rx: async_channel::Receiver<Message>,
    out: &async_channel::Sender<Output>,
) -> anyhow::Result<()> {
    let route = if task.is_empty() {
        "terminal".into()
    } else {
        resource("tasks", &task, "terminal")
    };
    let url = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        let t = core.request("POST", &route, json!({}))?;
        Ok(format!(
            "{}{}",
            core.base().replacen("http", "ws", 1),
            t.s("path")
        ))
    })
    .await??;
    if rx.is_closed() {
        return Ok(());
    }
    let (mut socket, _) =
        tokio::time::timeout(Duration::from_secs(15), connect_async(url)).await??;
    socket.send(Message::text(hello.to_string())).await?;
    loop {
        tokio::select! {
            input=rx.recv()=>match input{
                Ok(msg)=>socket.send(msg).await?,
                Err(_)=>break,
            },
            resp=socket.next()=>match resp.transpose()?{
                Some(Message::Text(msg))=>{
                    let data:Value=serde_json::from_str(&msg)?;
                    let end=data.s("id").is_empty();
                    if out.send(Output::State(data)).await.is_err()||end{break}
                },
                Some(Message::Binary(bytes))if bytes.len()>=4=>{
                    let seq=u32::from_be_bytes(bytes[..4].try_into()?);
                    if out.send(Output::Data(seq,bytes.slice(4..))).await.is_err(){break}
                },
                Some(Message::Close(_))|None=>break,
                _=>()
            }
        }
    }
    if rx.is_closed() {
        let _ = socket.send(Message::text("\"close\"")).await;
    }
    let _ = socket.close(None).await;
    Ok(())
}
