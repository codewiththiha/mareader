use std::io::{self, BufRead, Write};

use super::MAX_RPC_BYTES;

/// Reads one line while retaining at most `MAX_RPC_BYTES + 1` bytes.
pub(super) fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut Vec<u8>,
) -> io::Result<Option<bool>> {
    out.clear();
    let mut saw_bytes = false;
    let mut too_long = false;
    loop {
        let (count, ended) = {
            let buf = reader.fill_buf()?;
            if buf.is_empty() {
                return Ok(saw_bytes.then_some(!too_long));
            }
            let newline = buf.iter().position(|b| *b == b'\n');
            let count = newline.map_or(buf.len(), |at| at + 1);
            saw_bytes = true;
            if !too_long {
                let room = (MAX_RPC_BYTES + 1).saturating_sub(out.len());
                if let Some(part) = buf.get(..count.min(room)) {
                    out.extend_from_slice(part);
                }
                too_long = out.len() > MAX_RPC_BYTES;
            }
            (count, newline.is_some())
        };
        reader.consume(count);
        if ended {
            return Ok(Some(!too_long));
        }
    }
}

pub(super) fn write_reply(writer: &mut impl Write, reply: Option<String>) -> Result<(), String> {
    if let Some(encoded) = reply {
        writeln!(writer, "{encoded}").map_err(|e| format!("stdout write: {e}"))?;
        writer.flush().map_err(|e| format!("stdout flush: {e}"))?;
    }
    Ok(())
}
