//! Synchronous stdio JSON-RPC 2.0 Model Context Protocol server.

use std::io;

mod input;
use input::{read_bounded_line, write_reply};

use mareader_engine::journal::Step;
use serde_json::{Value, json};

use crate::backend::Backend;
use crate::tools::{resource_definitions, tool_definitions};

const PROTOCOL_VERSION: &str = "2024-11-05";
const MAX_RPC_BYTES: usize = 1024 * 1024;

/// Stateful MCP JSON-RPC 2.0 handler backed by [`Backend`].
pub struct Server {
    backend: Backend,
}

impl Server {
    /// Wraps `backend` in an MCP JSON-RPC handler.
    pub fn new(backend: Backend) -> Self {
        Self { backend }
    }

    /// Handles one JSON-RPC line; returns `None` for notifications.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        if line.len() > MAX_RPC_BYTES {
            return encode(err_response(Value::Null, -32600, "JSON-RPC line too large"));
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(why) => {
                return encode(err_response(Value::Null, -32700, &format!("parse: {why}")));
            }
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        // Notifications carry no `id` and expect no reply.
        let id = id?;
        let live = self.backend.is_live();
        let response = match method {
            "initialize" => ok_response(id, initialize_result(&self.backend)),
            "ping" => ok_response(id, json!({})),
            "tools/list" => ok_response(id, json!({ "tools": tool_definitions(live) })),
            "tools/call" => self.handle_tool_call(id, &params),
            "resources/list" => ok_response(id, json!({ "resources": resource_definitions() })),
            "resources/read" => self.handle_resource_read(id, &params),
            other => err_response(id, -32601, &format!("method not found: {other}")),
        };
        encode(response)
    }

    fn handle_tool_call(&mut self, id: Value, params: &Value) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return err_response(id, -32602, "tools/call requires a string `name`");
        };
        let args = params.get("arguments").cloned().unwrap_or(Value::Null);
        match self.dispatch_tool(name, args) {
            Ok(payload) => ok_response(
                id,
                json!({
                    "content": format_tool_content(payload),
                    "isError": false,
                }),
            ),
            Err(why) => ok_response(
                id,
                json!({
                    "content": [{ "type": "text", "text": why }],
                    "isError": true,
                }),
            ),
        }
    }

    fn dispatch_tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            "open_document" | "read_pages" | "get_outline" | "search_document" | "list_marks"
            | "annotate_text" | "export_notes" | "list_library" | "render_page" => {
                self.dispatch_reader_tool(name, &args)
            }
            "list_commands" => {
                let kind = args.get("kind").and_then(Value::as_str);
                let query = args.get("query").and_then(Value::as_str);
                self.backend.list_commands(kind, query)
            }
            "get_state" => self.backend.get_state(),
            "run_command" => {
                let cmd_id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "run_command requires string `id`".to_owned())?;
                let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
                let coalesce = args
                    .get("coalesce")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                self.backend.run_command(cmd_id, params, coalesce)
            }
            "run_batch" => {
                let raw = args
                    .get("commands")
                    .cloned()
                    .ok_or_else(|| "run_batch requires `commands` array".to_owned())?;
                let steps: Vec<Step> =
                    serde_json::from_value(raw).map_err(|e| format!("invalid `commands`: {e}"))?;
                self.backend.run_batch(steps)
            }
            "get_journal" => {
                let clear = args.get("clear").and_then(Value::as_bool).unwrap_or(false);
                self.backend.journal(clear)
            }
            "replay_journal" => {
                let raw = args
                    .get("steps")
                    .cloned()
                    .ok_or_else(|| "replay_journal requires `steps` array".to_owned())?;
                let steps: Vec<Step> =
                    serde_json::from_value(raw).map_err(|e| format!("invalid `steps`: {e}"))?;
                self.backend.replay(steps)
            }
            "ui_input" => {
                let actions = args
                    .get("actions")
                    .cloned()
                    .ok_or_else(|| "ui_input requires `actions` array".to_owned())?;
                self.backend.ui_input(actions)
            }
            "ui_screenshot" => {
                let path = args.get("path").and_then(Value::as_str);
                self.backend.ui_screenshot(path)
            }
            other => Err(format!("unknown tool {other:?}")),
        }
    }

    fn dispatch_reader_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let pane = opt_u64(args, "pane");
        match name {
            "open_document" => {
                let path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "open_document requires string `path`".to_owned())?;
                self.backend
                    .open_document(path, pane, opt_usize(args, "page"))
            }
            "read_pages" => {
                let start = opt_usize(args, "start_page").or_else(|| opt_usize(args, "page"));
                let end = opt_usize(args, "end_page").or(start);
                self.backend.read_pages(pane, start, end)
            }
            "get_outline" => self.backend.get_outline(pane),
            "search_document" => {
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "search_document requires string `query`".to_owned())?;
                let max_hits = opt_usize(args, "max_hits").unwrap_or(100);
                self.backend.search_document(query, pane, max_hits)
            }
            "list_marks" => self.backend.list_marks(pane),
            "annotate_text" => {
                let page = opt_usize(args, "page")
                    .ok_or_else(|| "annotate_text requires integer `page`".to_owned())?;
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "annotate_text requires string `text`".to_owned())?;
                let pen = args.get("pen").and_then(Value::as_str);
                let note = args.get("note").and_then(Value::as_str);
                self.backend.annotate_text(page, text, pen, note, pane)
            }
            "export_notes" => {
                let format = args.get("format").and_then(Value::as_str);
                self.backend.export_notes(format, pane)
            }
            "list_library" => {
                let query = args.get("query").and_then(Value::as_str);
                let shelf = args.get("shelf").and_then(Value::as_str);
                self.backend.list_library(query, shelf)
            }
            "render_page" => {
                let page = opt_usize(args, "page");
                let scale = args
                    .get("scale")
                    .and_then(Value::as_f64)
                    .map_or(1.5, |s| s as f32);
                let path = args.get("path").and_then(Value::as_str);
                self.backend.render_page(pane, page, scale, path)
            }
            other => Err(format!("unknown reader tool {other:?}")),
        }
    }

    fn handle_resource_read(&mut self, id: Value, params: &Value) -> Value {
        let Some(uri) = params.get("uri").and_then(Value::as_str) else {
            return err_response(id, -32602, "resources/read requires string `uri`");
        };
        let payload = match uri {
            "mareader://commands" => self.backend.list_commands(None, None),
            "mareader://state" => self.backend.get_state(),
            "mareader://library" => self.backend.list_library(None, None),
            "mareader://document/outline" => self.backend.get_outline(None),
            "mareader://journal" => self.backend.journal(false),
            other => return err_response(id, -32602, &format!("unknown resource {other:?}")),
        };
        match payload {
            Ok(val) => {
                let text = serde_json::to_string_pretty(&val).unwrap_or_default();
                ok_response(
                    id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text,
                        }]
                    }),
                )
            }
            Err(why) => err_response(id, -32000, &why),
        }
    }
}

/// Runs the synchronous MCP server loop over stdin and stdout until EOF.
pub fn run_stdio(backend: Backend) -> Result<(), String> {
    let mut server = Server::new(backend);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut line = Vec::new();
    loop {
        let within_limit =
            read_bounded_line(&mut reader, &mut line).map_err(|e| format!("stdin read: {e}"))?;
        let Some(within_limit) = within_limit else {
            return Ok(());
        };
        if !within_limit {
            write_reply(
                &mut writer,
                encode(err_response(Value::Null, -32600, "JSON-RPC line too large")),
            )?;
            continue;
        }
        let line = String::from_utf8_lossy(&line);
        if let Some(reply) = server.handle_line(&line) {
            write_reply(&mut writer, Some(reply))?;
        }
    }
}

/// Emits an MCP `image` content block when `payload` contains `png_base64`.
fn format_tool_content(mut payload: Value) -> Vec<Value> {
    let png = payload
        .as_object_mut()
        .and_then(|obj| obj.remove("png_base64"))
        .and_then(|v| v.as_str().map(str::to_owned));
    let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
    match png {
        Some(data) => vec![
            json!({
                "type": "image",
                "data": data,
                "mimeType": "image/png",
            }),
            json!({ "type": "text", "text": text }),
        ],
        None => vec![json!({ "type": "text", "text": text })],
    }
}

fn initialize_result(backend: &Backend) -> Value {
    let mode = if backend.is_live() {
        "live"
    } else {
        "headless"
    };
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {
            "tools": {},
            "resources": {},
        },
        "serverInfo": {
            "name": "mareader-mcp",
            "version": env!("CARGO_PKG_VERSION"),
            "mode": mode,
        },
    })
}

fn opt_usize(args: &Value, key: &str) -> Option<usize> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
}

fn opt_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(Value::as_u64)
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err_response(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

fn encode(value: Value) -> Option<String> {
    serde_json::to_string(&value).ok()
}

#[cfg(test)]
mod tests;
