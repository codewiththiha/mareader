use super::*;

#[test]
fn oversized_lines_are_drained_without_buffering_and_next_request_survives() {
    let mut bytes = vec![b'x'; MAX_RPC_BYTES + 9];
    bytes.push(b'\n');
    bytes.extend_from_slice(b"{}\n");
    let mut reader = io::BufReader::new(io::Cursor::new(bytes));
    let mut line = Vec::new();
    assert_eq!(
        read_bounded_line(&mut reader, &mut line).expect("read oversized line"),
        Some(false)
    );
    assert_eq!(line.len(), MAX_RPC_BYTES + 1);
    assert_eq!(
        read_bounded_line(&mut reader, &mut line).expect("read following line"),
        Some(true)
    );
    assert_eq!(line, b"{}\n");
}

#[test]
fn direct_handler_rejects_oversized_line_before_parsing() {
    let Ok(backend) = Backend::headless(None, None) else {
        return;
    };
    let mut server = Server::new(backend);
    let response = server.handle_line(&" ".repeat(MAX_RPC_BYTES + 1));
    let parsed: Value = serde_json::from_str(&response.unwrap_or_default()).unwrap_or(Value::Null);
    assert_eq!(
        parsed.pointer("/error/code").and_then(Value::as_i64),
        Some(-32600)
    );
}
