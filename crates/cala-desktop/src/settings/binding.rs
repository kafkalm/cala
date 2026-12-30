//! The application menu binds a project to a chat.
//! Read the clipboard only after selecting the matching native menu command.
use super::*;
const PATH: &str = "connectors/feishu/bindings";

struct Row {
    name: String,
    id: String,
    space: String,
    linked: bool,
}
impl Row {
    fn entries(&self) -> Vec<String> {
        let mut out = vec![tr("bindFromClipboard").replace("{target}", &tr("projectGroup"))];
        if self.linked {
            out.push(tr("unlinkTarget").replace("{target}", &tr("projectGroup")))
        }
        out
    }
}
fn target(input: &str) -> Option<&str> {
    let value = input.trim();
    let id = value.strip_prefix("oc_")?;
    (!id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric())).then_some(value)
}
fn allowed(account: &Value, space: &Value) -> bool {
    space["feishu_connections"].is_null()
        || space["feishu_connections"]
            .items()
            .iter()
            .any(|id| id == account.s("id"))
}
struct Catalog {
    spaces: Value,
    accounts: Value,
    rows: Vec<Row>,
}
impl Catalog {
    fn read(core: Core) -> anyhow::Result<Self> {
        let projects = core.get("snapshot?projects_only=true")?;
        let links = core.get(PATH)?;
        let spaces = core.get("spaces")?;
        let accounts = core.get("connection-catalog")?;
        let mut rows = Vec::new();
        for item in projects["projects"].items() {
            let id = item.s("id");
            let space = item.s("space_id");
            let Some(s) = spaces.items().iter().find(|s| s.s("id") == space) else {
                continue;
            };
            let name = format!("{} / {}", s.s("name"), item.s("name"));
            let linked = links["bindings"]
                .items()
                .iter()
                .any(|v| v.s("kind") == "chat" && v.s("project_id") == id);
            rows.push(Row {
                name,
                id: id.into(),
                space: space.into(),
                linked,
            });
        }
        Ok(Self {
            accounts,
            spaces,
            rows,
        })
    }
}
#[cfg(target_os = "macos")]
fn show_menu(rows: &[Row], _: &mut Window, _: &mut Cx) -> async_channel::Receiver<usize> {
    use std::ffi::{CString, c_char, c_void};
    unsafe extern "C" {
        fn cala_submenu(
            json: *const c_char,
            context: *mut c_void,
            done: extern "C" fn(*mut c_void, i64),
        );
    }
    extern "C" fn selected(context: *mut c_void, index: i64) {
        // The menu calls once on both cancellation and selection.
        let tx = unsafe { Box::from_raw(context.cast::<async_channel::Sender<usize>>()) };
        if index >= 0 {
            let _ = tx.try_send(index as usize);
        }
    }
    let data = rows
        .iter()
        .map(|row| (&row.name, row.entries()))
        .collect::<Vec<_>>();
    let text = CString::new(serde_json::to_string(&data).unwrap()).unwrap();
    let (tx, rx) = async_channel::bounded(1);
    unsafe { cala_submenu(text.as_ptr(), Box::into_raw(Box::new(tx)).cast(), selected) }
    rx
}
#[cfg(not(target_os = "macos"))]
fn show_menu(rows: &[Row], w: &mut Window, cx: &mut Cx) -> async_channel::Receiver<usize> {
    let choices: Vec<_> = rows
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            r.entries().into_iter().enumerate().map(move |(j, name)| {
                (2 * i + j, PromptButton::new(format!("{} · {name}", r.name)))
            })
        })
        .collect();
    let mut buttons: Vec<_> = choices.iter().map(|(_, b)| b.clone()).collect();
    buttons.push(PromptButton::Cancel(tr("cancelEdit").into()));
    let result = w.prompt(PromptLevel::Info, &tr("manageBindings"), None, &buttons, cx);
    let (tx, rx) = async_channel::bounded(1);
    cx.spawn(async move |_, _| {
        if let Ok(i) = result.await
            && let Some((id, _)) = choices.get(i)
        {
            let _ = tx.try_send(*id);
        }
    })
    .detach();
    rx
}
impl Cala {
    pub(crate) fn open_binding_menu(&mut self, w: &mut Window, cx: &mut Cx) {
        self.job(w, cx, Catalog::read, |a, result, w, cx| {
            let catalog = match result {
                Ok(c) => c,
                Err(e) => {
                    a.error = e.to_string();
                    cx.notify();
                    return;
                }
            };
            let selected = show_menu(&catalog.rows, w, cx);
            cx.spawn_in(w, async move |weak, cx| {
                let Ok(index) = selected.recv().await else {
                    return;
                };
                let Some(row) = catalog.rows.get(index / 2) else {
                    return;
                };
                let route = format!("{PATH}/{}/chat", enc(&row.id));
                if index % 2 == 1 && row.linked {
                    let _ = weak.update_in(cx, |a, w, cx| {
                        a.mutate("DELETE", route, json!({}), w, cx, |_, _, _, _| {})
                    });
                    return;
                }
                let text = cx
                    .update(|_, cx| cx.read_from_clipboard().and_then(|v| v.text()))
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let Some(target) = target(&text) else {
                    let _ = weak.update(cx, |a, cx| {
                        a.error = tr("copyGroupId");
                        cx.notify()
                    });
                    return;
                };
                let Some(space) = catalog
                    .spaces
                    .items()
                    .iter()
                    .find(|v| v.s("id") == row.space)
                else {
                    return;
                };
                let available = catalog.accounts["feishu"]
                    .items()
                    .iter()
                    .filter(|a| allowed(a, space))
                    .collect::<Vec<_>>();
                let account = match available.as_slice() {
                    [] => {
                        let _ = weak.update(cx, |a, cx| {
                            a.error = tr("noConnectionEnabledInThisSpace");
                            cx.notify()
                        });
                        return;
                    }
                    [only] => *only,
                    many => {
                        let mut buttons = vec![PromptButton::Cancel(tr("cancelEdit").into())];
                        buttons.extend(many.iter().map(|v| {
                            PromptButton::new(format!(
                                "{} · {}",
                                if v.s("brand") == "lark" {
                                    "Lark".into()
                                } else {
                                    tr("feishu")
                                },
                                v.s("name")
                            ))
                        }));
                        let Ok(ask) = cx.update(|w, cx| {
                            w.prompt(PromptLevel::Info, &tr("connection"), None, &buttons, cx)
                        }) else {
                            return;
                        };
                        let Ok(i) = ask.await else { return };
                        if i == 0 {
                            return;
                        }
                        many[i - 1]
                    }
                };
                let title = tr("confirmBinding")
                    .replace("{name}", &row.name)
                    .replace("{target}", &tr("projectGroup"));
                let buttons = [
                    PromptButton::Cancel(tr("cancelEdit").into()),
                    PromptButton::new(tr("bindTarget")),
                ];
                let Ok(confirm) = cx.update(|w, cx| {
                    w.prompt(PromptLevel::Info, &title, Some(target), &buttons, cx)
                }) else {
                    return;
                };
                if confirm.await.ok() != Some(1) {
                    return;
                }
                let body = json!({
                    "project_id":row.id, "account":account.s("id"), "kind":"chat", "target":target
                });
                let _ = weak.update_in(cx, |a, w, cx| {
                    a.mutate("POST", PATH.into(), body, w, cx, |_, _, _, _| {})
                });
            })
            .detach();
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn clipboard_targets_and_space_scope() {
        assert_eq!(target("oc_Ab12\n"), Some("oc_Ab12"));
        assert_eq!(target("oc_"), None);
        assert_eq!(target("https://org.feishu.cn/base/table2"), None);
        let account = json!({"id":"work","brand":"lark"});
        assert!(allowed(&account, &json!({})));
        assert!(!allowed(&account, &json!({"feishu_connections":[]})));
        assert!(allowed(&account, &json!({"feishu_connections":["work"]})));
    }
}
