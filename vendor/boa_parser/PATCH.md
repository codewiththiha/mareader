# Local ICU 2.4 compatibility patch

Upstream: `boa_parser` 0.22.0, from crates.io and
https://github.com/boa-dev/boa (Unlicense OR MIT).

Boa Parser 0.22.0 requires `icu_properties ~2.3.0`, while parley 0.14 requires
the 2.4 line. This vendored copy changes only that requirement to `2.4`.
ICU 2.4 retains the `IdStart`, `IdContinue`, and `CodePointSetData` APIs used
by the lexer; JavaScript and Unicode-classification logic remain upstream's.
Mareader uses Boa with default features disabled, and GitLab CI validates it.
