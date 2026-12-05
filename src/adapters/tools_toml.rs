//! `<data>/tools.toml` — custom tool definitions.
//!
//! Schema (real TOML via the `toml` crate):
//!
//! ```toml
//! [tools]
//! # legacy string form: "desc ;; cmd ;; update-cmd"
//! legacy = "my tool ;; mycmd --serve ;; mycmd --update"
//!
//! # table form (preferred — supports group + env)
//! [tools.mytool]
//! desc = "one line"
//! cmd = "mycmd --serve"
//! update = "mycmd --self-update"
//! group = "backend"
//! env = { API_URL = "http://localhost:8080", DEBUG = "1" }
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use crate::domain::Tool;
use crate::shared::kernel::{Error, Result};

/// Load all custom tools from `<data>/tools.toml` (missing/invalid = empty).
#[must_use]
pub fn load(data_dir: &Path) -> Vec<Tool> {
    let Ok(text) = std::fs::read_to_string(crate::application::paths::tools_toml(data_dir))
    else {
        return vec![];
    };
    let Ok(root) = toml::from_str::<toml::Value>(&text) else {
        return vec![];
    };
    let Some(tools) = root.get("tools").and_then(toml::Value::as_table) else {
        return vec![];
    };
    tools
        .iter()
        .filter_map(|(name, val)| match val {
            toml::Value::String(s) => Some(legacy_tool(name, s)),
            toml::Value::Table(_) => Some(table_tool(name, val.as_table().unwrap())),
            _ => None,
        })
        .collect()
}

/// Insert/replace `tool` under `[tools.<name>]` and persist the file.
/// Other tools and unrelated keys are preserved.
pub fn upsert(data_dir: &Path, tool: &Tool) -> Result<()> {
    let path = crate::application::paths::tools_toml(data_dir);
    let mut root = match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => {
            toml::from_str::<toml::Value>(&text).map_err(|e| Error::Tool(format!("tools.toml: {e}")))?
        }
        _ => toml::Value::Table(toml::map::Map::new()),
    };
    if !root.is_table() {
        return Err(Error::Tool("tools.toml root must be a table".into()));
    }
    let root_tbl = root.as_table_mut().unwrap();
    let tools = root_tbl
        .entry("tools".to_string())
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    if !tools.is_table() {
        return Err(Error::Tool("[tools] must be a table".into()));
    }
    let mut entry = toml::map::Map::new();
    entry.insert("desc".into(), toml::Value::String(tool.desc.clone()));
    let cmd = tool.commands.first().cloned().unwrap_or_default();
    entry.insert("cmd".into(), toml::Value::String(cmd));
    if !tool.update.is_empty() {
        entry.insert("update".into(), toml::Value::String(tool.update.clone()));
    }
    if !tool.group.is_empty() {
        entry.insert("group".into(), toml::Value::String(tool.group.clone()));
    }
    if !tool.env.is_empty() {
        let mut env = toml::map::Map::new();
        for (k, v) in &tool.env {
            env.insert(k.clone(), toml::Value::String(v.clone()));
        }
        entry.insert("env".into(), toml::Value::Table(env));
    }
    tools
        .as_table_mut()
        .unwrap()
        .insert(tool.name.clone(), toml::Value::Table(entry));
    let text = toml::to_string(&root).map_err(|e| Error::Tool(format!("tools.toml: {e}")))?;
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(&path, text).map_err(Error::Io)
}

/// Legacy `name = "desc ;; cmd ;; update"` string entry.
fn legacy_tool(name: &str, val: &str) -> Tool {
    let parts: Vec<&str> = val.split(";;").map(str::trim).collect();
    Tool {
        name: name.trim().to_string(),
        desc: parts.first().copied().unwrap_or("").to_string(),
        commands: parts
            .get(1)
            .filter(|c| !c.is_empty())
            .map(|c| vec![c.to_string()])
            .unwrap_or_default(),
        version: String::new(),
        source: "custom".into(),
        update: parts.get(2).copied().unwrap_or("").to_string(),
        location: String::new(),
        group: String::new(),
        env: BTreeMap::new(),
    }
}

/// `[tools.<name>]` table entry.
fn table_tool(name: &str, t: &toml::map::Map<String, toml::Value>) -> Tool {
    let get = |k: &str| t.get(k).and_then(toml::Value::as_str).unwrap_or("").to_string();
    let commands = t
        .get("commands")
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            let cmd = get("cmd");
            if cmd.is_empty() { vec![] } else { vec![cmd] }
        });
    let mut env = BTreeMap::new();
    if let Some(tbl) = t.get("env").and_then(toml::Value::as_table) {
        for (k, v) in tbl {
            if let Some(s) = v.as_str() {
                env.insert(k.clone(), s.to_string());
            }
        }
    }
    Tool {
        name: name.trim().to_string(),
        desc: get("desc"),
        commands,
        version: String::new(),
        source: "custom".into(),
        update: get("update"),
        location: String::new(),
        group: get("group"),
        env,
    }
}
