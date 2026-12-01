# mareader-rar

Pure-Rust RAR4 (`Rar!\x1a\x07\x00`) and RAR5 (`Rar!\x1a\x07\x01\x00`) archive reader at L0 (`#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, decoder-only).

## Capabilities

- Scans RAR4 and RAR5 headers (including SFX prefixes, RAR4 dual-encoded UTF-16BE/UTF-8 filenames, and RAR5 VINT extra records) without decompressing member payloads.
- Extracts stored and compressed entries across RAR5 (LZ77 + canonical Huffman, solid dictionary growth, `Delta`/`E8`/`E8E9`/`ARM` filters) and RAR4/RAR3 (LZSS + Huffman, PPMd variant H with `0x00` escapes, solid multi-member state, and standard `Delta`/`E8`/`E8E9`/`RGB`/`Audio` filters).
- Supports bounded prefix reads (`read_entry_prefix`) so image header probes inspect the opening kilobytes of non-solid entries without unpacking full multi-megabyte payloads.
- Enforces untrusted-input limits (`Limits`: `MAX_ENTRIES`, `MAX_ENTRY_BYTES`, `MAX_DICT_BYTES`) and verifies member CRC-32 checksums on full reads.
- Provides `sample::rar5_stored` (`STORE` method `0`, uncompressed) for deterministic synthetic test and screenshot fixtures.

## Attribution

Ported cleanly to safe Rust from `libarchive`'s `BSD-2-Clause` RAR5/RAR4 readers and public-domain PPMd variant H (`CC0-1.0`); see [`NOTICE`](NOTICE).

## Related Docs

- [`docs/architecture.md`](../../docs/architecture.md)
- [`docs/reuse.md`](../../docs/reuse.md)
