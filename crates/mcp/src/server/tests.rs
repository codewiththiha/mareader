use std::error::Error;

use super::*;

type TestResult = Result<(), Box<dyn Error>>;

fn call_tool(server: &mut Server, id: u64, name: &str, arguments: Value) -> Value {
    let req = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    });
    let raw = server.handle_line(&req.to_string()).unwrap_or_default();
    serde_json::from_str(&raw).unwrap_or(Value::Null)
}

fn first_text(reply: &Value) -> &str {
    reply
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|item| item.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn is_error(reply: &Value) -> Option<bool> {
    reply
        .get("result")
        .and_then(|r| r.get("isError"))
        .and_then(Value::as_bool)
}

#[test]
fn oversized_lines_are_drained_without_buffering_and_next_request_survives() -> TestResult {
    let mut bytes = vec![b'x'; MAX_RPC_BYTES + 9];
    bytes.push(b'\n');
    bytes.extend_from_slice(b"{}\n");
    let mut reader = io::BufReader::new(io::Cursor::new(bytes));
    let mut line = Vec::new();
    assert_eq!(read_bounded_line(&mut reader, &mut line)?, Some(false));
    assert_eq!(line.len(), MAX_RPC_BYTES + 1);
    assert_eq!(read_bounded_line(&mut reader, &mut line)?, Some(true));
    assert_eq!(line, b"{}\n");
    Ok(())
}

#[test]
fn direct_handler_rejects_oversized_line_before_parsing() -> TestResult {
    let backend = Backend::headless(None, None)?;
    let mut server = Server::new(backend);
    let response = server.handle_line(&" ".repeat(MAX_RPC_BYTES + 1));
    let parsed: Value = serde_json::from_str(&response.unwrap_or_default())?;
    assert_eq!(
        parsed.pointer("/error/code").and_then(Value::as_i64),
        Some(-32600)
    );
    Ok(())
}

#[test]
fn headless_tools_omit_live_only_ui_tools() -> TestResult {
    let backend = Backend::headless(None, None)?;
    let mut server = Server::new(backend);
    let req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let raw = server.handle_line(req).unwrap_or_default();
    let parsed: Value = serde_json::from_str(&raw)?;
    let names: Vec<&str> = parsed
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|t| t.get("name").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    assert!(names.contains(&"open_document"));
    assert!(names.contains(&"read_pages"));
    assert!(names.contains(&"render_page"));
    assert!(!names.contains(&"ui_screenshot"));
    Ok(())
}

#[test]
fn real_pdf_open_read_search_annotate_export_and_render() -> TestResult {
    let dir = tempfile::tempdir()?;
    let pdf_path = dir.path().join("demo.pdf");
    let text = "The quick brown fox jumps over the lazy dog";
    std::fs::write(&pdf_path, mareader_pdf::sample::pdf(2, text))?;
    let backend = Backend::headless(None, Some(dir.path().to_path_buf()))?;
    let mut server = Server::new(backend);

    let opened = call_tool(
        &mut server,
        1,
        "open_document",
        json!({ "path": pdf_path.display().to_string() }),
    );
    assert_eq!(is_error(&opened), Some(false));

    let read = call_tool(&mut server, 2, "read_pages", json!({ "page": 0 }));
    assert!(first_text(&read).contains("quick brown fox"));

    let hits = call_tool(
        &mut server,
        3,
        "search_document",
        json!({ "query": "brown fox" }),
    );
    assert!(first_text(&hits).contains("brown fox"));

    let marked = call_tool(
        &mut server,
        4,
        "annotate_text",
        json!({ "page": 0, "text": "quick brown fox", "note": "Verified pangram" }),
    );
    assert_eq!(is_error(&marked), Some(false));

    let exported = call_tool(
        &mut server,
        5,
        "export_notes",
        json!({ "format": "markdown" }),
    );
    assert!(first_text(&exported).contains("Verified pangram"));

    let rendered = call_tool(
        &mut server,
        6,
        "render_page",
        json!({ "page": 0, "scale": 1.0 }),
    );
    let first = rendered
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(Value::as_array)
        .and_then(|c| c.first());
    assert_eq!(
        first.and_then(|c| c.get("type")).and_then(Value::as_str),
        Some("image")
    );
    assert_eq!(
        first
            .and_then(|c| c.get("mimeType"))
            .and_then(Value::as_str),
        Some("image/png")
    );
    let b64 = first
        .and_then(|c| c.get("data"))
        .and_then(Value::as_str)
        .unwrap_or("");
    assert!(b64.starts_with("iVBORw0KGgo"));
    Ok(())
}
