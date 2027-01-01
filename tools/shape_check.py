#!/usr/bin/env python3
"""Check Rust files for duplicate bodies (blocking) and >800 prod lines (advisory)."""
from __future__ import annotations

import hashlib
import os
import re
import subprocess
import sys
from pathlib import Path

import doc_check

DUP_MIN, ADVISORY_PROD_LINES = 5, 800
FN = re.compile(
    r'^[ \t]*(?:pub(?:\([a-z:]+\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)',
    re.M,
)
MOD_TESTS = re.compile(
    r'\n#\[cfg\(test\)\](?:\s*\n#\[[^\]]+\])*\s*\n(?:pub(?:\([^)]*\))?\s+)?mod\s+tests\s*\{',
)
TEST_OR_TOOL = re.compile(r'/tests/|(^|/)tests\.rs$|_tests\.rs$|/examples/|^tools/')
DUP_SKIP = re.compile(r'/examples/|^tools/|^vendor/vello_cpu/')
EXEMPT = {'crates/animated-icons/src/source.rs', 'crates/epub/src/generated.rs'}
ROOT = Path(
    subprocess.run(
        ['git', 'rev-parse', '--show-toplevel'],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip(),
)


def git_lines(*args: str) -> list[str]:
    res = subprocess.run(
        ['git', '-C', str(ROOT), *args],
        capture_output=True,
        text=True,
        check=False,
    )
    return res.stdout.splitlines() if res.returncode == 0 else []


def touched_rs() -> set[str]:
    dirty = [line[3:].strip() for line in git_lines('status', '--porcelain', '--', '*.rs') if len(line) > 3]
    if dirty:
        return {p.split(' -> ')[-1] for p in dirty}
    before = os.environ.get('CI_COMMIT_BEFORE_SHA', '')
    rev = f'{before}..HEAD' if before and set(before) != {'0'} else 'HEAD~1..HEAD'
    files = git_lines('diff', '--name-only', '--diff-filter=AM', rev, '--', '*.rs')
    return set(files or git_lines('diff', '--name-only', '--diff-filter=AM', 'HEAD~1..HEAD', '--', '*.rs'))


def functions(text: str):
    for found in FN.finditer(text):
        brace, semi = text.find('{', found.end()), text.find(';', found.end())
        if brace < 0 or 0 <= semi < brace:
            continue
        depth, end = 0, brace
        for end in range(brace, len(text)):
            depth += (text[end] == '{') - (text[end] == '}')
            if depth == 0:
                break
        body = re.sub(r'//[^\n]*', '', text[brace : end + 1])
        yield text.count('\n', found.start(), end) + 1, ' '.join(body.split())


def split_prod_test(text: str) -> tuple[int, int]:
    total = len(text.splitlines())
    match = MOD_TESTS.search(text)
    prod = text[: match.start()].count('\n') + 1 if match else total
    return prod, total - prod


def main() -> int:
    args = set(sys.argv[1:])
    if args - {'--dups', '--review'}:
        print('usage: shape_check.py [--dups] [--review]')
        return 2
    paths = git_lines('ls-files', '--', '*.rs')
    touched = touched_rs()
    bodies: dict[str, set[str]] = {}
    large: list[tuple[str, int, int]] = []
    scanned = 0
    for path in paths:
        if path in EXEMPT or DUP_SKIP.search(path) or not (ROOT / path).is_file():
            continue
        scanned += 1
        text = (ROOT / path).read_text(encoding='utf-8', errors='replace')
        if not TEST_OR_TOOL.search(path):
            prod, test_lines = split_prod_test(text)
            if prod > ADVISORY_PROD_LINES:
                large.append((path, prod, test_lines))
        for lines, body in functions(text):
            if lines >= DUP_MIN:
                digest = hashlib.sha256(body.encode()).hexdigest()
                bodies.setdefault(digest, set()).add(path)

    shown = large if '--review' in args else [row for row in large if row[0] in touched]
    if shown:
        scope = 'repo-wide' if '--review' in args else 'touched'
        print(
            f'[MODULARITY REVIEW] {len(shown)} {scope} file(s) exceed {ADVISORY_PROD_LINES} '
            'production lines (advisory, non-blocking; inline #[cfg(test)] excluded):',
        )
        for path, prod, test_lines in sorted(shown, key=lambda r: -r[1]):
            extra = f' (+ {test_lines} inline test lines)' if test_lines else ''
            print(f'  {path}: {prod} prod lines{extra}')
        print(
            '  Guidance: inspect whether each listed file mixes multiple responsibilities.\n'
            '  - Keep intact if it owns one cohesive concern and splitting would leak internals or hurt unit tests.\n'
            '  - If it mixes distinct purposes, extract a concern TOGETHER WITH its related #[cfg(test)] unit tests\n'
            '    into a focused submodule (never evict unit tests alone or slice off arbitrary trailing lines).',
        )

    dup_errors = [
        'the same function body lives in: ' + ', '.join(sorted(found))
        for found in bodies.values()
        if len(found) > 1
    ]
    doc_errors = doc_check.check(ROOT)
    for line in sorted(dup_errors) + doc_errors:
        print(line)
    note = f' ({len(large)} > {ADVISORY_PROD_LINES} prod lines; --review lists all)'
    print(f'shape: {len(dup_errors)} duplicate(s)' if dup_errors else f'shape: {scanned} files ok{note}')
    return int(bool(dup_errors or doc_errors))


if __name__ == '__main__':
    sys.exit(main())
