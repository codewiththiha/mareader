#!/usr/bin/env python3
"""Verify lean Markdown doc caps, valid relative links, and back-link reachability."""
from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

LEAN_CAP, DOC_CAP = 150, 400
LEAN_EXACT = {'AGENTS.md', 'CLAUDE.md', 'ROADMAP.md', 'docs/README.md'}
LINK = re.compile(r'\[[^\]]+\]\(([^)\s]+)\)')
FENCE = re.compile(r'^```')
ROOT = Path(
    subprocess.run(
        ['git', 'rev-parse', '--show-toplevel'],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip(),
)


def strip_fences(text: str) -> str:
    kept, inside = [], False
    for line in text.splitlines():
        if FENCE.match(line.strip()):
            inside = not inside
            continue
        if not inside:
            kept.append(line)
    return '\n'.join(kept)


def check(root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    docs = ['AGENTS.md', 'CLAUDE.md', 'ROADMAP.md', 'README.md'] + sorted(
        p.relative_to(root).as_posix() for p in (root / 'docs').rglob('*.md')
    )
    graph: dict[str, set[str]] = {d: set() for d in docs}

    for rel in docs:
        path = root / rel
        if not path.is_file():
            errors.append(f'missing expected doc: {rel}')
            continue
        raw = path.read_text(encoding='utf-8')
        line_count = len(raw.splitlines())
        if rel in LEAN_EXACT or rel.startswith('docs/guides/'):
            if line_count > LEAN_CAP:
                errors.append(
                    f'{rel}: {line_count} lines exceeds lean entrypoint/guide cap ({LEAN_CAP}); '
                    'move detailed prose into a focused docs/guides/ or domain sub-doc',
                )
        elif rel.startswith('docs/') and line_count > DOC_CAP:
            errors.append(
                f'{rel}: {line_count} lines exceeds domain doc cap ({DOC_CAP}); '
                'split deep sub-topics or dated audits into a domain subfolder',
            )

        clean = strip_fences(raw)
        for match in LINK.finditer(clean):
            target = match.group(1).split('#', 1)[0]
            if not target or '://' in target or target.startswith('mailto:'):
                continue
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                errors.append(f'{rel}: broken link -> {match.group(1)}')
                continue
            try:
                rel_target = resolved.relative_to(root).as_posix()
            except ValueError:
                continue
            if rel_target in graph:
                graph[rel].add(rel_target)

        if rel.startswith('docs/') and rel != 'docs/README.md' and not rel.startswith('docs/releases/'):
            if not ({'AGENTS.md', 'docs/README.md'} & graph[rel]):
                errors.append(f'{rel}: missing back-link to AGENTS.md or docs/README.md')
            if len(graph[rel]) < 2:
                errors.append(f'{rel}: needs back-links to index + related docs')

    seen, stack = {'AGENTS.md'}, ['AGENTS.md']
    while stack:
        cur = stack.pop()
        for nxt in graph.get(cur, ()):
            if nxt not in seen:
                seen.add(nxt)
                stack.append(nxt)
    for rel in docs:
        if rel not in seen and rel != 'README.md' and not rel.startswith('docs/releases/'):
            errors.append(f'{rel}: unreachable from AGENTS.md routing graph')
    return errors


def main() -> int:
    errors = check()
    for err in errors:
        print(err)
    print(f'docs: {len(errors)} issue(s)' if errors else 'docs: lean caps, links, and reachability ok')
    return int(bool(errors))


if __name__ == '__main__':
    sys.exit(main())
