"""Focused self-tests for the comment scanner and its language grammars."""

from comment_check import LANGS, language_for, offending, scan


RUST_FIXTURE = '''
fn process_data(data: Vec<i32>) {
    // NOTE: We are looping through the entire vector here to calculate the values,
    // and we need to make sure that we filter out anything that is below zero
    // because negative values will completely break the analytical pipeline.
    let filtered: Vec<i32> = data.into_iter().filter(|&x| x >= 0).collect();

    // Fast clear
    let result = filtered.len();
    let url = "https://example.com/a//b";  // not a comment inside the string
    /* nested /* rust */ block */
}
'''


def self_test() -> int:
    lang = LANGS[".rs"]
    comments = scan(RUST_FIXTURE, lang)
    texts = " ".join(c.raw for c in comments)
    assert "example.com" not in texts, "a URL inside a string read as a comment"
    assert any(c.raw.startswith("/* nested") for c in comments), "nested block missed"
    short = [c for c in comments if c.words() <= 3]
    assert any(c.raw.strip() == "// Fast clear" for c in short), "short comment mis-measured"
    hits = offending(comments, 80, 15, 3)
    assert len(hits) == 1, f"expected one offending block, got {[h[1]['reasons'] for h in hits]}"
    why = hits[0][1]["reasons"]
    assert any("words" in r for r in why) or any("lines" in r for r in why), why
    assert not scan("# Markdown prose, not a comment.\n", LANGS[".md"])
    assert scan("<!-- release marker -->\n", LANGS[".md"]), "Markdown HTML comment missed"
    assert scan("<!-- asset note -->\n", LANGS[".svg"]), "SVG comment missed"
    sh = scan("#!/usr/bin/env sh\n# one short line\n", LANGS[".sh"])
    assert [c.start_line for c in sh] == [2], "a shebang was read as a comment"
    py = scan('doc = """\n# not a comment\n"""\n# actual\n', LANGS[".py"])
    assert [c.start_line for c in py] == [4], "Python triple-string content read as comments"
    continued = scan("value = 1 \\\n    + 2\n# actual\n", LANGS[".py"])
    assert [c.start_line for c in continued] == [3], "line continuation shifted comment lines"
    html = scan("<!--\nbrief note\n-->\n", LANGS[".html"])
    assert html[0].words() == 2, "HTML comment delimiters counted as prose"
    assert scan("// one shader comment\n", LANGS[".wgsl"]), "WGSL line comment missed"
    assert scan("# one PowerShell comment\n", LANGS[".ps1"]), "PowerShell line comment missed"
    assert language_for("tools/hooks/pre-push") is LANGS[".sh"], "extensionless hook missed"
    doc = scan("/// comment-check: allow\n/// " + "word " * 150 + "\n", lang)
    assert not offending(doc, 80, 15, 1), "doc allow marker did not exempt"
    long_doc = scan("/// first\n/// second\n/// third\n/// fourth\n/// fifth\n", lang)
    assert offending(long_doc, 80, 15, 1), "doc blocks must stop at four lines"
    module_doc = scan("//! first\n//! second\n//! third\n//! fourth\n//! fifth\n", lang)
    assert offending(module_doc, 80, 15, 1), "module docs must stop at four lines"
    assert not offending(long_doc, 80, 15, 1, [(6, 6)]), "an unchanged block was checked"
    assert offending(long_doc, 80, 15, 1, [(2, 2)]), "a changed line in a block was skipped"
    ordinary = scan("// comment-check: allow\n// " + "word " * 20 + "\n", lang)
    assert offending(ordinary, 80, 15, 1), "ordinary comment was exempted"
    split = scan("/// documentation\n// ordinary\n", lang)
    assert len(split) == 2, "docs and comments were grouped"
    pad, mark = " " * 8, "/// "
    edge = pad + mark + "x" * (80 - len(pad) - len(mark))
    deep = scan(f"fn f() {{\n{edge}\n{pad}{mark}short\n{pad}let y = 1;\n}}\n",
                LANGS[".rs"])
    assert len(edge) == 80 and offending(deep, 80, 15, 3) == [], "80 col flagged"
    assert offending(deep, 79, 15, 3), "indent did not count toward the width"
    print(f"self-test passed: {len(comments)} blocks, {len(hits)} flagged, "
          "strings, nested blocks and the allow marker all handled")
    return 0
