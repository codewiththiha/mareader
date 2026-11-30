#!/usr/bin/env python3
"""Flag comments that cost more than they say.

Consecutive comments are measured by kind against AGENTS.md. Rust item and
module docs have separate budgets; ordinary comments cannot use an allow marker.
Arguments may be tracked files or directories. Directories are resolved through
Git; outside a repository they are walked recursively.

  python3 tools/comment_check.py crates/ui-egui/src/titlebar.rs
  python3 tools/comment_check.py --json crates/settings/src/reader.rs
  python3 tools/comment_check.py --self-test

"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

# How each language marks a comment; rust's block comments nest.
LANGS = {
    ".rs": {"line": ["//"], "block": [("/*", "*/")], "nesting": True},
    ".ts": {"line": ["//"], "block": [("/*", "*/")], "nesting": False},
    ".tsx": {"line": ["//"], "block": [("/*", "*/")], "nesting": False},
    ".js": {"line": ["//"], "block": [("/*", "*/")], "nesting": False},
    ".mjs": {"line": ["//"], "block": [("/*", "*/")], "nesting": False},
    ".cjs": {"line": ["//"], "block": [("/*", "*/")], "nesting": False},
    ".css": {"line": [], "block": [("/*", "*/")], "nesting": False},
    ".html": {"line": [], "block": [("<!--", "-->")], "nesting": False},
    ".md": {"line": [], "block": [("<!--", "-->")], "nesting": False},
    ".py": {"line": ["#"], "block": [], "nesting": False},
    ".ps1": {"line": ["#"], "block": [], "nesting": False},
    ".sh": {"line": ["#"], "block": [], "nesting": False},
    ".svg": {"line": [], "block": [("<!--", "-->")], "nesting": False},
    ".wgsl": {"line": ["//"], "block": [], "nesting": False},
    ".toml": {"line": ["#"], "block": [], "nesting": False},
    ".yml": {"line": ["#"], "block": [], "nesting": False},
}
ALLOW = "comment-check: allow"
DOC_ITEM = (4, 140)
DOC_MODULE = (4, 240)
NARRATION = re.compile(r"\b(no longer|previously|used to|this round|as before|note that|simply|basically|todo|fixme)\b|^(now|we|just)\b", re.I)
SKIP_DIRS = {".git", "node_modules", "target", "dist", "build", "__pycache__",
             ".venv", "coverage", "out"}
RUST_RAW = re.compile(r'r(#*)"')


class Comment:
    """One comment block: the lines it spans, its bytes, its bare prose."""

    def __init__(self, start_line: int, end_line: int, start_byte: int,
                 end_byte: int, raw: str, strippable: bool, indent: int = 0):
        self.start_line = start_line
        self.end_line = end_line
        self.start_byte = start_byte
        self.end_byte = end_byte
        self.raw = raw
        self.strippable = strippable
        self.indent = indent

    def prose(self) -> str:
        out = []
        for line in self.raw.splitlines():
            text = line.strip()
            text = re.sub(r"^<!--", "", text)
            text = re.sub(r"-->$", "", text)
            text = re.sub(r"^//[/!]?/?", "", text)
            text = re.sub(r"^/\*+", "", text)
            text = re.sub(r"\*+/$", "", text)
            text = re.sub(r"^#+\s?", "", text)
            text = re.sub(r"^[*\s]+", "", text)
            out.append(text.strip(" */"))
        return "\n".join(out).strip()

    def words(self) -> int:
        return len(self.prose().split())

    def widest(self) -> int:
        # `raw` starts at the marker, so line 1 owes its indent back.
        lengths = [len(l) for l in self.raw.splitlines()]
        if lengths:
            lengths[0] += self.indent
        return max(lengths, default=0)

    def lines(self) -> int:
        return self.end_line - self.start_line + 1

    def kind(self) -> str:
        head = self.raw.lstrip()
        if head.startswith("//!"):
            return "module-doc"
        if head.startswith("///"):
            return "doc"
        return "comment"

    def to_dict(self, path: str, max_line: int, max_words: int, max_lines: int) -> dict:
        if self.kind() == "doc":
            max_lines, max_words = DOC_ITEM
        elif self.kind() == "module-doc":
            max_lines, max_words = DOC_MODULE
        reasons = []
        if self.widest() > max_line:
            reasons.append(f"a line here is {self.widest()} characters, over {max_line}")
        if self.lines() > max_lines:
            reasons.append(f"the block is {self.lines()} lines, over {max_lines}")
        if self.words() > max_words:
            reasons.append(f"the block runs {self.words()} words, over {max_words}")
        told = NARRATION.search(self.prose())
        if told:
            reasons.append(f"'{told.group(0)}' narrates or pads; state the constraint")
        return {
            "file": path,
            "line": self.start_line,
            "end_line": self.end_line,
            "start_byte": self.start_byte,
            "end_byte": self.end_byte,
            "lines": self.lines(),
            "words": self.words(),
            "widest": self.widest(),
            "reasons": reasons,
            "text": self.raw,
            "strippable": self.strippable,
            "indent": self.indent,
        }


def scan(text: str, lang: dict) -> list[Comment]:
    """Every comment block in `text`, with strings and escapes respected.

    Deliberately a small state machine rather than a parser: the only question
    is where comments are, and a grammar buys nothing that this does not get
    right — a `//` inside a string or a URL must not read as a comment.
    """
    line_markers = lang["line"]
    blocks = lang["block"]
    nesting = lang.get("nesting", False)
    comments: list[tuple[int, int, int, int, str]] = []  # start_line, end_line, bytes
    i = 0
    n = len(text)
    line = 1
    depth = 0
    block_open = ""
    block_close = ""
    start = 0
    start_line = 0
    in_line: tuple[int, int, int] | None = None  # start offset, start line, marker len
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            if in_line is not None:
                comments.append((in_line[1], line - 1, in_line[0], i))
                in_line = None
            i += 1
            continue
        if depth > 0:
            if text.startswith(block_close, i):
                i += len(block_close)
                depth -= 1
                if depth == 0:
                    comments.append((start_line, line, start, i))
                continue
            if nesting and text.startswith(block_open, i):
                depth += 1
                i += len(block_open)
                continue
            i += 1
            continue
        if in_line is not None:
            i += 1
            continue
        for marker in line_markers:
            if text.startswith(marker, i):
                in_line = (i, line, len(marker))
                start = i
                start_line = line
                break
        else:
            opened = False
            for opener, closer in blocks:
                if text.startswith(opener, i):
                    block_open, block_close = opener, closer
                    depth = 1
                    start = i
                    start_line = line
                    i += len(opener)
                    opened = True
                    break
            if opened:
                continue
            if ch == "\\":
                if i + 1 < n and text[i + 1] == "\n":
                    line += 1
                i += 2
                continue
            if text[i] in "\"'`":
                jump = _skip_string(text, i)
                line += text.count("\n", i, jump)
                i = jump
                continue
            raw = RUST_RAW.match(text, i) if lang is LANGS[".rs"] else None
            if raw:
                jump = _skip_raw(text, i, len(raw.group(1)))
                line += text.count("\n", i, jump)
                i = jump
                continue
            i += 1
    if in_line is not None:
        comments.append((in_line[1], line, in_line[0], n))
    return group(text, comments)


def _skip_string(text: str, i: int) -> int:
    quote = text[i]
    triple = quote in "\"'" and text.startswith(quote * 3, i)
    delimiter = quote * (3 if triple else 1)
    i += len(delimiter)
    n = len(text)
    while i < n:
        if text[i] == "\\":
            i += 2
            continue
        if text.startswith(delimiter, i):
            return i + len(delimiter)
        if quote == "`" and text.startswith("${", i):
            end = text.find("}", i)
            i = n if end == -1 else end + 1
            continue
        if quote == "'" and text[i] == "\n":
            return i  # a stray apostrophe is not a line-long string
        i += 1
    return i


def _skip_raw(text: str, i: int, hashes: int) -> int:
    close = '"' + "#" * hashes
    end = text.find(close, i + hashes + 2)
    return len(text) if end == -1 else end + len(close)


def group(text: str, found: list[tuple[int, int, int, int]]) -> list[Comment]:
    """`#!` on line 1 is a shebang, not prose, and does not belong to a block."""
    found = [f for f in found if not (f[0] == 1 and text.startswith("#!"))]
    """Merge adjacent same-style comments into one block: that is what a reader
    reads as one comment, and what the length rules have to judge."""
    lines = text.splitlines(keepends=True)
    offsets = [0]
    for line in lines:
        offsets.append(offsets[-1] + len(line))
    out: list[Comment] = []
    for start_line, end_line, start_byte, end_byte in found:
        head = lines[start_line - 1] if start_line - 1 < len(lines) else ""
        style = _style(head.lstrip())
        strippable = _owns_its_lines(text, start_byte, end_byte)
        if out:
            prev = out[-1]
            between = text[prev.end_byte:start_byte]
            if (prev.end_line == start_line - 1 and between.count("\n") == 1
                    and not between.strip() and _style(lines[prev.end_line - 1].lstrip()) == style):
                out[-1] = Comment(prev.start_line, end_line, prev.start_byte, end_byte,
                                  text[prev.start_byte:end_byte],
                                  prev.strippable and strippable, prev.indent)
                continue
        out.append(Comment(start_line, end_line, start_byte, end_byte,
                           text[start_byte:end_byte], strippable,
                           len(head) - len(head.lstrip())))
    return out


def _owns_its_lines(text: str, start_byte: int, end_byte: int) -> bool:
    """True when nothing but the comment shares its lines: removal then deletes
    whole lines instead of reaching into code."""
    before = text.rfind("\n", 0, start_byte) + 1
    after = text.find("\n", end_byte)
    after = len(text) if after == -1 else after
    return not text[before:start_byte].strip() and not text[end_byte:after].strip()


def _style(stripped: str) -> str:
    for marker in ("///", "//!", "//", "/*", "<!--", "#"):
        if stripped.startswith(marker):
            return marker
    return ""


def changed_lines(path: str, base: str) -> list[tuple[int, int]]:
    """New-line ranges in a file's diff; legacy comments stay out of scope."""
    diff = subprocess.run(
        ["git", "diff", "--unified=0", base, "--", path],
        capture_output=True, text=True, check=True,
    ).stdout
    ranges = []
    for line in diff.splitlines():
        match = re.match(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@", line)
        if match:
            start, count = int(match.group(1)), int(match.group(2) or "1")
            if count:
                ranges.append((start, start + count - 1))
    return ranges


def offending(comments: list[Comment], max_line: int, max_words: int,
              max_lines: int,
              changed: list[tuple[int, int]] | None = None) -> list[dict]:
    hits = []
    for c in comments:
        if changed is not None and not any(
            c.start_line <= end and start <= c.end_line for start, end in changed
        ):
            continue
        if ALLOW in c.raw and c.kind() != "comment":
            continue
        info = c.to_dict("", max_line, max_words, max_lines)
        if info["reasons"]:
            hits.append((c, info))
    return hits


def language_for(path: str) -> dict | None:
    ext = os.path.splitext(path)[1]
    if ext in LANGS:
        return LANGS[ext]
    normalized = path.replace(os.sep, "/")
    if normalized == "tools/hooks/pre-push" or normalized.endswith("/tools/hooks/pre-push"):
        return LANGS[".sh"]
    return None


def files_for(targets: list[str]) -> list[str]:
    """Track files through git when the target is inside a repository: generated
    output is untracked, so it drops out without a list of names to maintain."""
    out: list[str] = []
    for target in targets:
        if os.path.isfile(target):
            if language_for(target) is None:
                print(f"{target}: no comment grammar for it, skipped",
                      file=sys.stderr)
                continue
            out.append(target)
            continue
        listing = _git_files(target)
        if listing is None:
            listing = _walk(target)
        for path in listing:
            # Skip tracked paths removed from the working tree.
            if os.path.isfile(path) and language_for(path) is not None:
                out.append(path)
    seen, ordered = set(), []
    for path in out:
        norm = os.path.normpath(path)
        if norm not in seen:
            seen.add(norm)
            ordered.append(norm)
    return ordered


def _git_files(target: str) -> list[str] | None:
    try:
        r = subprocess.run(["git", "ls-files", "--", target], capture_output=True,
                           text=True)
    except OSError:
        return None
    if r.returncode != 0:
        return None
    return [p for p in r.stdout.splitlines() if p.strip()]


def _walk(target: str) -> list[str]:
    found = []
    for dirpath, names, files in os.walk(target):
        names[:] = [d for d in names if d not in SKIP_DIRS]
        found += [os.path.join(dirpath, f) for f in files]
    return found


def report(results: list[dict], as_json: bool) -> None:
    if as_json:
        print(json.dumps(results, indent=2))
        return
    for hit in results:
        where = f"{hit['file']}:{hit['line']}"
        print(f"[REFACTOR NEEDED] {where} — " + "; ".join(hit["reasons"]))
        # Re-pad the first line: the raw slice starts at the comment, not at 0.
        body = hit["text"].rstrip().splitlines()
        if body:
            body[0] = " " * hit["indent"] + body[0]
        pad = min((len(l) - len(l.lstrip()) for l in body if l.strip()), default=0)
        for line in body:
            print("    " + line[pad:])
        print(f"    bytes {hit['start_byte']}-{hit['end_byte']}"
              + ("" if hit["strippable"] else " (inline, not strippable)"))
        print()


def strip(path: str, hits: list[dict]) -> int:
    text = open(path, encoding="utf-8").read()
    removed = [h for h in hits if h["strippable"]]
    if not removed:
        return 0
    lines = text.splitlines(keepends=True)
    kill = set()
    for hit in removed:
        kill.update(range(hit["line"], hit["end_line"] + 1))
    kept = [l for idx, l in enumerate(lines, 1) if idx not in kill]
    open(path, "w", encoding="utf-8").write("".join(kept))
    return len(kill)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("targets", nargs="*", default=["."],
                    help="files or directories (directories recurse); default: the checkout")
    ap.add_argument("--max-line", type=int, default=80, help="widest comment line")
    ap.add_argument("--max-words", type=int, default=15, help="words per block")
    ap.add_argument("--max-lines", type=int, default=1, help="lines per ordinary comment")
    ap.add_argument("--diff-base", help="only check comment blocks touched by added diff lines")
    ap.add_argument("--json", action="store_true", help="emit the payload instead of prose")
    ap.add_argument("--strip", action="store_true",
                    help="delete the flagged blocks that own their lines")
    ap.add_argument("--self-test", action="store_true", help="check the scanner and stop")
    args = ap.parse_args()

    if args.self_test:
        from comment_check_selftest import self_test
        return self_test()
    paths = files_for(args.targets or ["."])
    if not paths:
        print("no files with a comment grammar matched", file=sys.stderr)
        return 1
    results: list[dict] = []
    per_file: dict[str, list[dict]] = {}
    read_errors = 0
    for path in paths:
        try:
            text = open(path, encoding="utf-8").read()
        except (OSError, UnicodeDecodeError) as exc:
            print(f"{path}: unreadable: {exc}", file=sys.stderr)
            read_errors += 1
            continue
        grammar = language_for(path)
        if grammar is None:
            continue
        comments = scan(text, grammar)
        changed = changed_lines(path, args.diff_base) if args.diff_base else None
        hits = offending(comments, args.max_line, args.max_words, args.max_lines, changed)
        for _, info in hits:
            info["file"] = path
            results.append(info)
        if hits:
            per_file[path] = [info for _, info in hits]
    removed = 0
    if args.strip:
        for path, hits in per_file.items():
            removed += strip(path, hits)
    report(results, args.json)
    if args.json:
        return 1 if read_errors else (0 if (args.strip or not results) else 1)
    if args.strip:
        print(f"stripped {removed} lines across {len(per_file)} file(s).")
    else:
        print(f"{len(paths)} file(s) read, {len(results)} comment block(s) over the limit "
              f"(--max-line {args.max_line}, --max-words {args.max_words}, "
              f"--max-lines {args.max_lines}).")
    return 1 if read_errors else (0 if (args.strip or not results) else 1)


if __name__ == "__main__":
    sys.exit(main())
