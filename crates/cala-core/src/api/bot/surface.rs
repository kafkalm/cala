use super::*;
use crate::agents::AgentKind;
use std::collections::HashSet;

fn string(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .context("Expected non-empty text")
}

fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&v["_1"])
}

fn question(v: &Value, index: usize) -> Result<Value> {
    let mode = v
        .get("kind")
        .or_else(|| v.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("single");
    ensure!(
        matches!(mode, "single" | "multiple" | "text"),
        "Unknown interaction"
    );
    let title = string(v.get("title").unwrap_or_else(|| field(v, "text")))?;
    let mut ids = HashSet::new();
    let mut options = vec![];
    for item in v
        .get("options")
        .unwrap_or(&v["_2"])
        .as_array()
        .into_iter()
        .flatten()
    {
        let (id, label) = if item.is_string() {
            (string(item)?, string(item)?)
        } else {
            (string(&item["id"])?, string(&item["label"])?)
        };
        ensure!(ids.insert(id), "Duplicate option");
        options.push(json!({"id":id,"label":label,"description":item["description"].as_str()}));
    }
    ensure!(
        (mode == "text") == options.is_empty(),
        "Expected choices for single/multiple only"
    );
    let id = v["id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("q{}", index + 1));
    Ok(
        json!({"id":id,"text":title,"mode":mode,"options":options,"secret":false,"allow_text":mode=="text" || v["allow_text"]==true}),
    )
}

pub(super) fn resolve_target(db: &Connection, kind: &str, ctx: &Value) -> Result<(String, Value)> {
    let (sql, key) = if kind == "TaskProgress" || ctx.get("taskId").is_some() {
        ("SELECT t.title||' · '||t.status,o.project_id,o.id,t.id FROM visible_tasks t JOIN topics o ON o.id=t.topic_id WHERE t.id=?","taskId")
    } else if kind == "TopicCard" || ctx.get("topicId").is_some() {
        (
            "SELECT title,project_id,id,NULL FROM topics WHERE id=?",
            "topicId",
        )
    } else {
        (
            "SELECT name,id,NULL,NULL FROM projects WHERE id=?",
            "projectId",
        )
    };
    let (label,mut target)=db.query_row(sql,[string(field(ctx,key))?],|r|Ok((r.get::<_,String>(0)?,json!({"projectId":r.get::<_,String>(1)?,"topicId":r.get::<_,Option<String>>(2)?,"taskId":r.get::<_,Option<String>>(3)?}))))?;
    target
        .as_object_mut()
        .unwrap()
        .retain(|_, value| !value.is_null());
    target["space"] = db
        .query_row(
            "SELECT space_id FROM space_projects WHERE project_id=?",
            [string(&target["projectId"])?],
            |r| r.get::<_, String>(0),
        )?
        .into();
    if let Some(request) = ctx["requestId"].as_str() {
        ensure!(
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM requests WHERE id=? AND task_id=?)",
                params![request, string(&target["taskId"])?],
                |r| r.get::<_, bool>(0)
            )?,
            "Unknown request"
        );
        target["requestId"] = request.into();
    }
    Ok((label, target))
}

struct Surface<'a> {
    db: &'a Connection,
    space: Option<&'a str>,
    components: Vec<Value>,
    questions: Vec<Value>,
    submit: Option<String>,
}

impl Surface<'_> {
    fn build(&mut self, v: &Value, depth: usize) -> Result<Option<String>> {
        ensure!(
            depth < 24 && self.components.len() + self.questions.len() < 128,
            "Surface is too large"
        );
        let kind = v["component"].as_str().context("Expected a component")?;
        let mut node = json!({"component":kind});
        match kind {
            "Column" | "Row" => {
                let mut children = vec![];
                for child in field(v, "children")
                    .as_array()
                    .context("Expected children")?
                {
                    if let Some(child) = self.build(child, depth + 1)? {
                        children.push(child);
                    }
                }
                if children.is_empty() {
                    return Ok(None);
                }
                node["children"] = children.into();
            }
            "Text" | "TopicPreview" => {
                node["component"] = "Text".into();
                node["text"] = string(v.get("title").unwrap_or_else(|| field(v, "text")))?.into();
                if kind == "TopicPreview" || v["variant"] == "heading" {
                    node["variant"] = "heading".into();
                }
            }
            "Button" if v["action"].is_null() || v["action"]["_1"] == "answer" => {
                ensure!(self.submit.is_none(), "Only one submit button is supported");
                self.submit = Some(string(field(v, "label"))?.to_owned());
                return Ok(None);
            }
            "Button" | "ObjectLink" | "TopicCard" | "TaskProgress" => {
                let ctx = if kind == "Button" {
                    ensure!(
                        v["action"]["component"] == "Event" && v["action"]["_1"] == "reveal",
                        "Expected Event(\"reveal\", ...)"
                    );
                    &v["action"]["_2"]
                } else {
                    v
                };
                let (label, target) = resolve_target(self.db, kind, ctx)?;
                let label = if kind == "Button" {
                    string(field(v, "label"))?
                } else {
                    &label
                };
                node = json!({"component":"Button","label":label,"action":{"event":{"name":"reveal","context":target}}});
            }
            "ProjectPicker" | "AgentPicker" => {
                let project = kind == "ProjectPicker";
                let options = if project {
                    self.db.prepare("SELECT p.id,p.name FROM projects p JOIN space_projects s ON s.project_id=p.id WHERE (?1 IS NULL OR s.space_id=?1) ORDER BY p.name COLLATE NOCASE")?
                    .query_map([self.space],|r|Ok(json!({"id":r.get::<_,String>(0)?,"label":r.get::<_,String>(1)?})))?.collect::<rusqlite::Result<Vec<_>>>()?
                } else {
                    AgentKind::all()
                        .iter()
                        .filter(|a| a.executables_installed())
                        .map(|a| json!({"id":a.name(),"label":a.name()}))
                        .collect()
                };
                let title =
                    field(v, "title")
                        .as_str()
                        .unwrap_or(if project { "Project" } else { "Agent" });
                let q = json!({"id":v["id"].as_str().unwrap_or(if project{"project_id"}else{"agent"}),"title":title,"options":options});
                let mut picker = question(&q, self.questions.len())?;
                picker["picker"] = kind.into();
                self.questions.push(picker);
                return Ok(None);
            }
            "RequestForm" | "ChoicePicker" | "Question" => {
                if let Some(questions) = v["questions"].as_array() {
                    for q in questions {
                        self.questions.push(question(q, self.questions.len())?);
                    }
                } else {
                    self.questions.push(question(v, self.questions.len())?);
                }
                return Ok(None);
            }
            _ => bail!("Unknown Cala component: {kind}"),
        }
        let id = format!("c{}", self.components.len());
        node["id"] = id.clone().into();
        self.components.push(node);
        Ok(Some(id))
    }
}

pub(super) fn compile(
    db: &Connection,
    id: &str,
    space: Option<&str>,
    content: &Value,
) -> Result<(Value, String, bool)> {
    let mut sheet = Surface {
        db,
        space,
        components: vec![],
        questions: vec![],
        submit: None,
    };
    let root = content;
    let mut children: Vec<_> = sheet.build(root, 0)?.into_iter().collect();
    let ask = !sheet.questions.is_empty();
    let mut data = json!({});
    if ask {
        let mut ids = HashSet::new();
        ensure!(
            sheet.questions.iter().all(|q| ids.insert(q["id"].as_str())),
            "Duplicate question ID"
        );
        data = json!({"question":{"id":id,"interaction":{"kind":"question","questions":sheet.questions,"blocking":true}},"selected":[],"submit":sheet.submit});
        children.push("ask".into());
        sheet.components.push(json!({"id":"ask","component":"RequestForm","request":{"@path":"/question"},"selection":{"@path":"/selected"},"action":{"event":{"name":"answer","context":{"questionId":id,"reply":{"@path":"/selected"}}}}}));
    } else {
        ensure!(
            sheet.submit.is_none() && !children.is_empty(),
            "Missing display components"
        );
    }
    sheet.components.insert(
        0,
        json!({"component":"Column","id":"root","children":children}),
    );
    let text = sheet
        .questions
        .iter()
        .filter_map(|q| q["text"].as_str())
        .chain(
            sheet
                .components
                .iter()
                .filter_map(|n| n["text"].as_str().or_else(|| n["label"].as_str())),
        )
        .collect::<Vec<_>>()
        .join(" · ");
    Ok((
        json!({"version":"1.0","createSurface":{"surfaceId":id,"catalogId":"urn:cala:workspace:v1","components":sheet.components,"dataModel":data}}),
        text,
        ask,
    ))
}
