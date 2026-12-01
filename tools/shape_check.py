#!/usr/bin/env python3
"""Check tracked Rust files for duplicated function bodies."""
from __future__ import annotations

import hashlib
import re
import subprocess
import sys
from pathlib import Path

DUP_MIN = 5
FN = re.compile(r'^[ \t]*(?:pub(?:\([a-z:]+\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)', re.M)
DUP_SKIP = re.compile(r'/examples/|^tools/')
EXEMPT = {'crates/animated-icons/src/source.rs', 'crates/epub/src/generated.rs'}
ROOT = Path(subprocess.run(['git', 'rev-parse', '--show-toplevel'], capture_output=True, text=True, check=True).stdout.strip())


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
        body = re.sub(r'//[^\n]*', '', text[brace:end + 1])
        yield text.count('\n', found.start(), end) + 1, ' '.join(body.split())


def main() -> int:
    args = set(sys.argv[1:])
    if args - {'--dups'}:
        print('usage: shape_check.py [--dups]')
        return 2
    paths = subprocess.run(['git', '-C', str(ROOT), 'ls-files', '--', '*.rs'], capture_output=True, text=True, check=True).stdout.splitlines()
    bodies: dict[str, set[str]] = {}
    scanned = 0
    for path in paths:
        if path in EXEMPT or DUP_SKIP.search(path) or not (ROOT / path).is_file():
            continue
        scanned += 1
        text = (ROOT / path).read_text(encoding='utf-8', errors='replace')
        for lines, body in functions(text):
            if lines >= DUP_MIN:
                digest = hashlib.sha256(body.encode()).hexdigest()
                bodies.setdefault(digest, set()).add(path)
    errors = [
        'the same function body lives in: ' + ', '.join(sorted(found))
        for found in bodies.values()
        if len(found) > 1
    ]
    for line in sorted(errors):
        print(line)
    print(f'shape: {len(errors)} duplicate(s)' if errors else f'shape: {scanned} files ok')
    return int(bool(errors))


if __name__ == '__main__':
    sys.exit(main())
