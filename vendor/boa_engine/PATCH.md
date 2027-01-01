# Local ICU 2.4 compatibility patch

Upstream: `boa_engine` 0.22.0, from crates.io and
https://github.com/boa-dev/boa (Unlicense OR MIT).

Boa 0.22.0 requires `icu_normalizer ~2.3.0`, while parley 0.14 requires the
2.4 line. This vendored copy changes only that non-optional requirement to
`2.4`; JavaScript and normalization logic remain upstream's. Mareader disables
Boa's default features, and GitLab CI checks that configuration.
