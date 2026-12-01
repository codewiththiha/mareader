//! Uncompressed RAR 5.0 (`STORE`) container builder for test fixtures.

use crate::RAR5_MAGIC;

const HEAD_MAIN: u64 = 1;
const HEAD_FILE: u64 = 2;
const HEAD_ENDARC: u64 = 5;
const HFL_DATA: u64 = 0x0002;
const FFL_CRC32: u64 = 0x0004;
const HOST_UNIX: u64 = 1;
const UNIX_FILE_MODE: u64 = 0o100_644;

/// Packs `(name, bytes)` entries into an uncompressed RAR 5.0 `STORE` archive.
pub fn rar5_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(RAR5_MAGIC);

    // Main archive header (`HEAD_MAIN`, non-solid, single volume).
    let mut main_body = Vec::new();
    push_vint(&mut main_body, HEAD_MAIN);
    push_vint(&mut main_body, 0);
    push_vint(&mut main_body, 0);
    write_framed_header(&mut out, &main_body);

    for &(name, data) in files {
        let crc = crc32fast::hash(data);
        let clean = name.replace('\\', "/");
        let name_bytes = clean.as_bytes();
        let mut body = Vec::new();
        push_vint(&mut body, HEAD_FILE);
        push_vint(&mut body, HFL_DATA);
        push_vint(&mut body, data.len() as u64);
        push_vint(&mut body, FFL_CRC32);
        push_vint(&mut body, data.len() as u64);
        push_vint(&mut body, UNIX_FILE_MODE);
        body.extend_from_slice(&crc.to_le_bytes());
        // `comp_info = 0`: version 0 (RAR 5.0), non-solid, method 0 (`STORE`).
        push_vint(&mut body, 0);
        push_vint(&mut body, HOST_UNIX);
        push_vint(&mut body, name_bytes.len() as u64);
        body.extend_from_slice(name_bytes);
        write_framed_header(&mut out, &body);
        out.extend_from_slice(data);
    }

    // End-of-archive header (`HEAD_ENDARC`, flags = 0).
    let mut end_body = Vec::new();
    push_vint(&mut end_body, HEAD_ENDARC);
    push_vint(&mut end_body, 0);
    push_vint(&mut end_body, 0);
    write_framed_header(&mut out, &end_body);
    out
}

fn write_framed_header(out: &mut Vec<u8>, body: &[u8]) {
    let mut size_vint = Vec::with_capacity(10);
    push_vint(&mut size_vint, body.len() as u64);
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&size_vint);
    hasher.update(body);
    let crc = hasher.finalize();
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&size_vint);
    out.extend_from_slice(body);
}

fn push_vint(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}
