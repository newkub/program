//! MCP server — JSON-RPC 2.0 over stdio (newline-delimited messages).
//!
//! Same transport shape as `apps/files`' MCP server. Tool operations go
//! through the same `ToolsUseCase`/`ToolList` the CLI uses; the store
//! resolves to the default data dir unless `data_dir` is passed.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::adapters::tools::ToolList;
use crate::application::paths;
use crate::application::tools::ToolsUseCase;

const PROTOCOL_VERSION: &str = "2024-11-05";

/// Serve MCP on stdin/stdout until EOF. Blocking; returns on stdin close.
pub fn serve() -> std::result::Result<(), String> {
	let stdin = std::io::stdin();
	let mut out = std::io::stdout().lock();
	for line in stdin.lock().lines() {
		let line = line.map_err(|e| format!("stdin: {e}"))?;
		let line = line.trim();
		if line.is_empty() {
			continue;
		}
		match serde_json::from_str::<Value>(line) {
			Ok(req) => handle(&req, &mut out),
			Err(e) => respond_err(&mut out, Value::Null, -32700, &format!("parse error: {e}")),
		}
	}
	Ok(())
}

fn handle(req: &Value, out: &mut impl Write) {
	let id = req.get("id").cloned();
	let method = req.get("method").and_then(Value::as_str).unwrap_or("");
	let Some(id) = id else { return };

	let result = match method {
		"initialize" => Ok(json!({
			"protocolVersion": PROTOCOL_VERSION,
			"capabilities": { "tools": {} },
			"serverInfo": { "name": "program", "version": env!("CARGO_PKG_VERSION") },
		})),
		"ping" => Ok(json!({})),
		"tools/list" => Ok(json!({ "tools": tools() })),
		"tools/call" => {
			let params = req.get("params").cloned().unwrap_or(Value::Null);
			call_tool(&params)
		}
		_ => {
			respond_err(out, id, -32601, &format!("method not found: {method}"));
			return;
		}
	};
	match result {
		Ok(v) => respond_ok(out, id, v),
		Err(e) => respond_err(out, id, -32602, &e),
	}
}

fn respond_ok(out: &mut impl Write, id: Value, result: Value) {
	let msg = json!({ "jsonrpc": "2.0", "id": id, "result": result });
	let _ = writeln!(out, "{msg}");
	let _ = out.flush();
}

fn respond_err(out: &mut impl Write, id: Value, code: i64, message: &str) {
	let msg = json!({
		"jsonrpc": "2.0",
		"id": id,
		"error": { "code": code, "message": message },
	});
	let _ = writeln!(out, "{msg}");
	let _ = out.flush();
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
	args.get(key)
		.and_then(Value::as_str)
		.ok_or_else(|| format!("missing argument '{key}'"))
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
	args.get(key).and_then(Value::as_str)
}

fn tool_result(v: Value) -> Value {
	json!({
		"content": [{ "type": "text", "text": v.to_string() }],
	})
}

fn str_list(args: &Value, key: &str) -> Vec<String> {
	args.get(key)
		.and_then(Value::as_array)
		.map(|a| {
			a.iter()
				.filter_map(Value::as_str)
				.map(str::to_string)
				.collect()
		})
		.unwrap_or_default()
}

fn call_tool(params: &Value) -> std::result::Result<Value, String> {
	let name = params
		.get("name")
		.and_then(Value::as_str)
		.ok_or_else(|| "missing tool name".to_string())?;
	let args = params.get("arguments").cloned().unwrap_or(json!({}));
	let dir_arg = opt_str(&args, "data_dir").map(PathBuf::from);
	let dir = paths::data_dir(dir_arg.as_deref());
	let mut tools = ToolsUseCase::new(ToolList::load(&dir));

	let value = match name {
		"program_list" => {
			let list = tools.list();
			json!({ "tools": serde_json::to_value(&list).unwrap_or(Value::Null) })
		}
		"program_run" => {
			let target = str_arg(&args, "tool")?;
			let idx = tools
				.resolve(target)
				.ok_or_else(|| format!("no tool matching '{target}'"))?;
			tools.run(idx).map_err(|e| e.to_string())?;
			json!({ "ran": target })
		}
		"program_exec" => {
			let target = str_arg(&args, "tool")?;
			let idx = tools
				.resolve(target)
				.ok_or_else(|| format!("no tool matching '{target}'"))?;
			let argv = str_list(&args, "args");
			let tool = tools
				.list()
				.into_iter()
				.nth(idx)
				.ok_or_else(|| "tool index out of range".to_string())?;
			let out = tools
				.exec(&tool, &argv, true)
				.map_err(|e| e.to_string())?;
			json!({ "output": serde_json::to_value(&out).unwrap_or(Value::Null) })
		}
		"program_usage" => {
			let report = tools.usage();
			json!({ "usage": serde_json::to_value(&report).unwrap_or(Value::Null) })
		}
		_ => return Err(format!("unknown tool: {name}")),
	};
	Ok(tool_result(value))
}

fn tools() -> Vec<Value> {
	vec![
		json!({"name":"program_list","description":"List discovered dev tools","inputSchema":{"type":"object","properties":{"data_dir":{"type":"string"}}}}),
		json!({"name":"program_run","description":"Run a tool's default command","inputSchema":{"type":"object","properties":{"tool":{"type":"string","description":"Tool name or index"},"data_dir":{"type":"string"}},"required":["tool"]}}),
		json!({"name":"program_exec","description":"Run a tool with args, capturing output","inputSchema":{"type":"object","properties":{"tool":{"type":"string"},"args":{"type":"array","items":{"type":"string"}},"data_dir":{"type":"string"}},"required":["tool"]}}),
		json!({"name":"program_usage","description":"Tool usage statistics","inputSchema":{"type":"object","properties":{"data_dir":{"type":"string"}}}}),
	]
}
