//! The application menu binds a space to a Base, or a project to a chat.
//! Read the clipboard only after selecting the matching native menu command.
use super::*;
const PATH: &str = "connectors/feishu/bindings";

struct Row {
    name: String,
    id: String,
    space: String,
    base: bool,
    linked: bool,
}
impl Row {
    fn label(&self) -> String {
        tr(if self.base {
            "feishuBase"
        } else {
            "projectGroup"
        })
    }
    fn kind(&self) -> &'static str {
        if self.base { "base" } else { "chat" }
    }
    fn entries(&self) -> Vec<String> {
        let mut out = vec![tr("bindFromClipboard").replace("{target}", &self.label())];
        if self.linked {
            out.push(tr("unlinkTarget").replace("{target}", &self.label()))
        }
        out
    }
}
fn target(input: &str, base: bool) -> Option<(&str, &str)> {
    let value = input.trim();
    if !base {
        let id = value.strip_prefix("oc_")?;
        return (!id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()))
            .then_some((value, ""));
    }
    let rest = value.strip_prefix("https://")?;
    let (domain, path) = rest.split_once("/base/")?;
    let brand = if domain.ends_with(".larksuite.com") {
        "lark"
    } else if domain.ends_with(".feishu.cn") {
        "feishu"
    } else {
        return None;
    };
    let subdomain = domain.split('.').next()?;
    if subdomain.is_empty()
        || domain.matches('.').count() != 2
        || !subdomain
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return None;
    }
    let token = path.split(['?', '#', '/']).next()?;
    (!token.is_empty() && token.bytes().all(|c| c.is_ascii_alphanumeric()))
        .then_some((token, brand))
}
fn allowed(account: &Value, space: &Value, brand: &str) -> bool {
    (brand.is_empty() || first(account.s("brand"), "feishu") == brand)
        && (space["feishu_connections"].is_null()
            || space["feishu_connections"]
                .items()
                .iter()
                .any(|id| id == account.s("id")))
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
        for (base, items) in [
            (true, spaces.items()),
            (false, projects["projects"].items()),
        ] {
            for item in items {
                let id = item.s("id");
                let space = if base { id } else { item.s("space_id") };
                let name = if base {
                    item.s("name").to_string()
                } else {
                    let Some(s) = spaces.items().iter().find(|s| s.s("id") == space) else {
                        continue;
                    };
                    format!("{} / {}", s.s("name"), item.s("name"))
                };
                let linked = links["bindings"].items().iter().any(|v| {
                    if base {
                        v.s("kind") == "base" && v.s("space_id") == id
                    } else {
                        v.s("kind") == "chat" && v.s("project_id") == id
                    }
                });
                rows.push(Row {
                    name,
                    id: id.to_string(),
                    space: space.into(),
                    base,
                    linked,
                })
            }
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
                let route = format!("{PATH}/{}/{}", enc(&row.id), row.kind());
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
                let Some((target, brand)) = target(&text, row.base) else {
                    let _ = weak.update(cx, |a, cx| {
                        a.error = tr(if row.base { "copyBase" } else { "copyGroupId" });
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
                    .filter(|a| allowed(a, space, brand))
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
                    .replace("{target}", &row.label());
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
                let mut body = json!({"account":account.s("id"),"kind":row.kind(),"target":target});
                body[if row.base { "space_id" } else { "project_id" }] = json!(row.id);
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
        assert_eq!(target("oc_Ab12\n", false), Some(("oc_Ab12", "")));
        assert_eq!(target("oc_", false), None);
        assert_eq!(
            target("https://org.feishu.cn/base/table2?view=1", true),
            Some(("table2", "feishu"))
        );
        assert_eq!(
            target("https://org.larksuite.com/base/table2#x", true),
            Some(("table2", "lark"))
        );
        assert_eq!(
            target("https://org.larksuite.com.evil/base/table2", true),
            None
        );
        let account = json!({"id":"work","brand":"lark"});
        assert!(allowed(&account, &json!({}), "lark"));
        assert!(!allowed(&account, &json!({}), "feishu"));
        assert!(!allowed(
            &account,
            &json!({"feishu_connections":[]}),
            "lark"
        ));
        assert!(allowed(
            &account,
            &json!({"feishu_connections":["work"]}),
            ""
        ));
    }
}
