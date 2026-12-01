#!/usr/bin/env python3
"""Enforce lean Markdown limits, folder structure, valid links/anchors, and routing."""
from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

LEAN_CAP, SPEC_CAP = 150, 380
ROOT_ALLOWED = {'AGENTS.md', 'CLAUDE.md', 'ROADMAP.md', 'README.md'}
DOCS_SUBDIRS = {'guides', 'adr', 'design', 'epub', 'library', 'study', 'assist', 'verification', 'releases', 'showcase'}
TOP_HUBS = {
    'animation-performance.md', 'architecture.md', 'assist.md', 'design.md',
    'development.md', 'epub-layout.md', 'epub-support.md', 'epub.md', 'library.md',
    'memory.md', 'packaging.md', 'page-ai.md', 'pdf.md', 'porting.md',
    'release-notes.md', 'reuse.md', 'search.md', 'selection-ai.md',
    'study-mode.md', 'study.md', 'sync.md', 'thumbnails.md', 'ui-layers.md',
    'verification.md',
}
PARENT_HUBS = {
    'design': {'docs/design.md'},
    'epub': {'docs/epub.md', 'docs/epub-support.md'},
    'library': {'docs/library.md'},
    'study': {'docs/study.md', 'docs/study-mode.md'},
    'assist': {'docs/assist.md'},
    'verification': {'docs/verification.md'},
}
LINK = re.compile(r'\[[^\]]+\]\(([^)\s]+)\)')
HEADING = re.compile(r'^#{1,6}\s+(.+?)\s*$')
LEAK = re.compile(r'AGENT-NOTES\.md|agent-guides/|visual-round-report|00-STATUS\.md|\bgl\.py\b')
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
        if line.lstrip().startswith('```'):
            inside = not inside
            continue
        if not inside:
            kept.append(re.sub(r'`[^`]*`', 'code', line))
    return '\n'.join(kept)


def heading_slugs(text: str) -> set[str]:
    slugs: set[str] = set()
    counts: dict[str, int] = {}
    for line in strip_fences(text).splitlines():
        match = HEADING.match(line)
        if not match:
            continue
        raw = re.sub(r'[`*_~]', '', match.group(1)).lower()
        raw = re.sub(r'[^\w\s-]', '', raw)
        base = re.sub(r'\s+', '-', raw.strip())
        idx = counts.get(base, 0)
        counts[base] = idx + 1
        slugs.add(base if idx == 0 else f'{base}-{idx}')
    return slugs


def tracked_md(root: Path) -> list[str]:
    res = subprocess.run(
        ['git', '-C', str(root), 'ls-files', '--', '*.md'],
        capture_output=True,
        text=True,
        check=False,
    )
    if res.returncode == 0 and res.stdout.strip():
        return sorted(res.stdout.splitlines())
    return sorted(p.relative_to(root).as_posix() for p in root.rglob('*.md') if '.git' not in p.parts)


def check(root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    md_files = [rel for rel in tracked_md(root) if '/tests/books/' not in f'/{rel}']
    slug_cache: dict[str, set[str]] = {}
    graph: dict[str, set[str]] = {rel: set() for rel in md_files}

    for rel in md_files:
        path = root / rel
        if not path.is_file():
            continue
        raw = path.read_text(encoding='utf-8')
        slug_cache[rel] = heading_slugs(raw)

    for rel in md_files:
        path = root / rel
        if not path.is_file():
            errors.append(f'missing tracked markdown file: {rel}')
            continue
        raw = path.read_text(encoding='utf-8')
        line_count = len(raw.splitlines())
        parts = Path(rel).parts

        if len(parts) == 1 and rel not in ROOT_ALLOWED:
            errors.append(
                f'{rel}: stray root Markdown file; keep root to {sorted(ROOT_ALLOWED)} '
                'and place guides in docs/guides/ or specs in docs/<domain>/',
            )
        if parts[0] == 'docs':
            if len(parts) == 2 and parts[1] != 'README.md' and parts[1] not in TOP_HUBS:
                errors.append(
                    f'{rel}: new docs belong in docs/guides/ or a domain folder '
                    f'({sorted(DOCS_SUBDIRS)}), not loose at docs/ root',
                )
            elif len(parts) >= 3 and parts[1] not in DOCS_SUBDIRS:
                errors.append(f'{rel}: unknown docs subfolder {parts[1]!r}; use {sorted(DOCS_SUBDIRS)}')

        lean_target = (
            rel in ROOT_ALLOWED
            or rel == 'docs/README.md'
            or rel.startswith(('docs/guides/', 'docs/adr/', 'crates/', 'vendor/'))
        )
        cap = LEAN_CAP if lean_target else SPEC_CAP
        if line_count > cap:
            errors.append(
                f'{rel}: {line_count} lines exceeds {cap}-line cap; '
                'extract sub-topics into docs/guides/ or a docs/<domain>/ subfolder',
            )

        if not rel.startswith('vendor/') and LEAK.search(raw):
            errors.append(f'{rel}: references workspace-only harness notes outside the repository')

        clean = strip_fences(raw)
        for match in LINK.finditer(clean):
            href = match.group(1)
            if '://' in href or href.startswith('mailto:'):
                continue
            target_part, _, frag = href.partition('#')
            resolved = (path.parent / target_part).resolve() if target_part else path.resolve()
            if not resolved.exists():
                errors.append(f'{rel}: broken link -> {href}')
                continue
            try:
                rel_target = resolved.relative_to(root).as_posix()
            except ValueError:
                errors.append(f'{rel}: link escapes repository root -> {href}')
                continue
            if frag and rel_target in slug_cache and frag.lower() not in slug_cache[rel_target]:
                errors.append(f'{rel}: broken heading anchor #{frag} in {rel_target}')
            if rel_target in graph and rel_target != rel:
                graph[rel].add(rel_target)

        if parts[0] == 'docs' and rel != 'docs/README.md' and not rel.startswith('docs/releases/'):
            if not ({'AGENTS.md', 'docs/README.md'} & graph[rel]):
                errors.append(f'{rel}: must link back to AGENTS.md or docs/README.md')
            if len(graph[rel]) < 2:
                errors.append(f'{rel}: must link back to index AND related sibling/parent docs')
            if len(parts) >= 3 and parts[1] in PARENT_HUBS:
                parents = PARENT_HUBS[parts[1]]
                if not (parents & graph[rel]):
                    errors.append(f'{rel}: domain sub-doc must link back to parent hub {sorted(parents)}')

    agents_out = graph.get('AGENTS.md', set())
    map_out = graph.get('docs/README.md', set())
    for rel in md_files:
        parts = Path(rel).parts
        if rel.startswith('docs/guides/'):
            if rel not in agents_out or rel not in map_out:
                errors.append(f'{rel}: every docs/guides/ file must be linked from BOTH AGENTS.md and docs/README.md')
        elif parts[0] == 'docs' and len(parts) == 2 and parts[1] in TOP_HUBS:
            if rel not in agents_out or rel not in map_out:
                errors.append(f'{rel}: top-level hub must be routed from BOTH AGENTS.md and docs/README.md')
        elif rel.startswith('docs/adr/') or rel == 'docs/showcase/README.md':
            if rel not in map_out:
                errors.append(f'{rel}: must be indexed in docs/README.md')
        elif parts[0] == 'docs' and len(parts) >= 3 and parts[1] in PARENT_HUBS:
            parents = PARENT_HUBS[parts[1]]
            if not any(rel in graph.get(p, set()) for p in parents):
                errors.append(f'{rel}: domain sub-doc must be linked from parent hub {sorted(parents)}')

    seen, stack = {'AGENTS.md'}, ['AGENTS.md']
    while stack:
        cur = stack.pop()
        for nxt in graph.get(cur, ()):
            if nxt not in seen:
                seen.add(nxt)
                stack.append(nxt)
    for rel in md_files:
        if parts := Path(rel).parts:
            if parts[0] == 'docs' and not rel.startswith('docs/releases/') and rel not in seen:
                errors.append(f'{rel}: unreachable from AGENTS.md routing graph')
    return errors


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'docs/guides').mkdir(parents=True)
        (root / 'AGENTS.md').write_text('# AGENTS\n\n[Map](docs/README.md) [G](docs/guides/g.md)\n')
        (root / 'CLAUDE.md').write_text('# CLAUDE\n\n[A](AGENTS.md)\n')
        (root / 'ROADMAP.md').write_text('# ROADMAP\n\n[A](AGENTS.md)\n')
        (root / 'README.md').write_text('# README\n\n[A](AGENTS.md)\n')
        (root / 'docs/README.md').write_text('# Map\n\n[A](../AGENTS.md) [G](guides/g.md)\n')
        (root / 'docs/guides/g.md').write_text('# Guide\n\n[A](../../AGENTS.md) [M](../README.md)\n')
        assert not check(root), f'clean tree failed: {check(root)}'
        (root / 'STRAY.md').write_text('# Stray\n')
        assert any('stray root' in e for e in check(root))
        (root / 'STRAY.md').unlink()
        (root / 'docs/loose.md').write_text('# Loose\n\n[A](../AGENTS.md) [M](README.md)\n')
        assert any('not loose at docs/ root' in e for e in check(root))
        (root / 'docs/loose.md').unlink()
        (root / 'docs/guides/g.md').write_text('# Guide\n\n[A](../../AGENTS.md#nope) [M](../README.md)\n')
        assert any('broken heading anchor' in e for e in check(root))
    print('doc_check self-test passed')
    return 0


def main() -> int:
    if '--self-test' in sys.argv[1:]:
        return self_test()
    errors = check()
    for err in errors:
        print(err)
    print(f'docs: {len(errors)} issue(s)' if errors else 'docs: lean caps, folders, links/anchors, and routing ok')
    return int(bool(errors))


if __name__ == '__main__':
    sys.exit(main())
