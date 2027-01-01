# Local Rusqlite 0.44 compatibility patch

Upstream: `ai-pool` 0.4.0, from crates.io and
https://github.com/codewiththiha/ai-pool (MIT OR Apache-2.0).

The `sqlite` feature requires `rusqlite 0.40`, whose `libsqlite3-sys` links
against Mareader's direct `rusqlite 0.44`. This vendored copy changes only the
optional Rusqlite requirement to `0.44`, unifying the native SQLite library.
The connection, row, value, parameter, and optional-extension APIs used by
ai-pool remain available in Rusqlite 0.44; GitLab CI validates that feature.
