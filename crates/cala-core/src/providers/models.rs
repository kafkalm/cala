use super::{
    stdio::{Protocol, Rpc},
    Provider,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

pub(crate) async fn list(provider: Provider, codex: &str, dir: &Path) -> Result<Value> {
    let unsupported = || json!({"provider":provider.name(),"status":"unsupported","models":[]});
    let (bin, args, protocol) = match provider {
        Provider::Codex => (
            codex.to_owned(),
            vec!["app-server", "--listen", "stdio://"],
            Protocol::Codex,
        ),
        Provider::Claude => (
            std::env::var("CALA_CLAUDE_BIN").unwrap_or_else(|_| "claude".into()),
            vec![
                "--print",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
            ],
            Protocol::Claude,
        ),
        _ => return Ok(unsupported()),
    };
    let args = args.into_iter().map(String::from).collect::<Vec<_>>();
    let mut rpc = Rpc::spawn(
        &bin,
        dir.to_str().context("Invalid data path")?,
        &args,
        &[],
        protocol,
    )?;
    let mut models = Vec::new();
    if provider == Provider::Codex {
        rpc.request(
            "initialize",
            json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}}),
        )
        .await?;
        rpc.send(json!({"method":"initialized"})).await?;
        let mut cursor = None::<String>;
        let mut seen = HashSet::new();
        loop {
            let page = rpc.request("model/list", json!({"cursor":cursor})).await?;
            for model in page["data"].as_array().context("Invalid model list")? {
                let id = model["model"]
                    .as_str()
                    .context("Missing model identifier")?;
                models.push(json!({"id":id,"name":model["displayName"].as_str().unwrap_or(id)}));
            }
            let Some(next) = page["nextCursor"].as_str() else {
                break;
            };
            ensure!(seen.insert(next.to_owned()), "Repeated model cursor");
            cursor = Some(next.to_owned());
        }
    } else {
        let init = rpc.request("initialize", json!({})).await?;
        let Some(entries) = init["models"].as_array() else {
            return Ok(unsupported());
        };
        for model in entries {
            let id = model["value"]
                .as_str()
                .context("Missing model identifier")?;
            models.push(json!({"id":id,"name":model["displayName"].as_str().unwrap_or(id)}));
        }
    }
    Ok(json!({"provider":provider.name(),"status":"available","models":models}))
}
