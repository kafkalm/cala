//! The Cala Express profile. Parse data and catalog constructors only. No evaluation.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

struct Parser<'a>(&'a str);

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(token) {
            self.0 = rest;
            return true;
        }
        false
    }

    fn name(&mut self) -> Result<&str> {
        self.0 = self.0.trim_start();
        let n = self
            .0
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || b"_-".contains(c))
            .count();
        ensure!(n > 0, "Expected an identifier");
        let (word, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(word)
    }

    fn path(&mut self) -> Result<String> {
        let n = self
            .0
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || b"/_-.~".contains(c))
            .count();
        let (word, rest) = self.0.split_at(n);
        ensure!(
            word.starts_with('/') && word.len() > 1,
            "Expected a data path like $/title"
        );
        self.0 = rest;
        Ok(word.to_owned())
    }

    fn literal(&mut self) -> Result<Value> {
        let mut it = serde_json::Deserializer::from_str(self.0).into_iter::<Value>();
        let v = it.next().context("Missing JSON value")??;
        self.0 = &self.0[it.byte_offset()..];
        Ok(v)
    }

    fn value(&mut self, data: &Value, depth: usize) -> Result<Value> {
        ensure!(depth < 24, "Expression is too deeply nested");
        if self.take("$") {
            let path = self.path()?;
            return Ok(data
                .pointer(&path)
                .with_context(|| format!("Unknown data path {path}"))?
                .clone());
        }
        if self.take("[") {
            let mut values = vec![];
            while !self.take("]") {
                values.push(self.value(data, depth + 1)?);
                if !self.take(",") {
                    ensure!(self.take("]"), "Expected ]");
                    break;
                }
            }
            return Ok(Value::Array(values));
        }
        let object = self.take("{");
        let mut out = json!({});
        if !object {
            if !self.0.starts_with(|c: char| c.is_ascii_uppercase()) {
                return self.literal();
            }
            let name = self.name()?.to_owned();
            ensure!(self.take("("), "Expected ( after {name}");
            out["component"] = name.into();
        }
        let end = if object { "}" } else { ")" };
        let mut i = 0;
        while !self.take(end) {
            let before = self.0;
            let key = if object {
                let name = if before.starts_with('"') {
                    self.literal()?.as_str().context("Expected key")?.to_owned()
                } else {
                    self.name()?.to_owned()
                };
                ensure!(self.take(":"), "Expected :");
                name
            } else if let Some(key) = self
                .name()
                .ok()
                .map(str::to_owned)
                .filter(|_| self.take("="))
            {
                key
            } else {
                self.0 = before;
                i += 1;
                format!("_{i}")
            };
            ensure!(out.get(&key).is_none(), "Duplicate argument {key}");
            out[key] = self.value(data, depth + 1)?;
            if !self.take(",") {
                ensure!(self.take(end), "Expected {end}");
                break;
            }
        }
        Ok(out)
    }
}

pub(super) fn parse(input: &str) -> Result<Value> {
    let mut p = Parser(input.trim());
    if p.take("<a2ui>") {
        p.0 = p.0.strip_suffix("</a2ui>").context("Missing </a2ui>")?;
    }
    let mut data = json!({});
    while p.take("$") {
        let path = p.path()?;
        ensure!(p.take("="), "Expected =");
        let mut slot = &mut data;
        for key in path[1..].split('/') {
            ensure!(
                slot.is_null() || slot.is_object(),
                "Invalid assignment to {path}"
            );
            slot = &mut slot[key];
        }
        *slot = p.literal()?;
    }
    if p.take("root") {
        ensure!(p.take("="), "Expected root =");
    }
    let root = p.value(&data, 0)?;
    ensure!(
        p.0.trim().is_empty(),
        "Unexpected text after the root component"
    );
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_catalog() -> Result<()> {
        let tree = parse(
            r#"<a2ui>
        $/topic/id = "abc"
        root = Column([Text("hello"), Row([Button("打开", action=Event("reveal",{topicId: $/topic/id}))])])
        </a2ui>"#,
        )?;
        assert_eq!(tree["_1"][1]["_1"][0]["action"]["_2"]["topicId"], "abc");
        assert!(parse("Column([Button(\"Go\")]) + run()").is_err());
        assert!(parse("Text($/missing)").is_err());
        assert!(parse("Text(text=\"a\",text=\"b\")").is_err());
        Ok(())
    }
}
