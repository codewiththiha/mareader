//! Hostile XHTML nesting, broken encodings, and block caps.

use super::*;

#[test]
fn broken_markup_still_reads() {
    let mut spec = Spec::new(&[
        "<p>unclosed <b>bold <i>both</p></div></span><p>after &bogus; &amp; \
         <x:y z>tag</x:y> <script>hidden()</script> end",
        "<h1>Second</h1><p>fi@ne</p>",
    ]);
    if let Some(c) = spec.chapters.get_mut(1)
        && let Some(at) = c.iter().position(|&b| b == b'@')
    {
        c.splice(at..=at, [0xff, 0xfe]);
    }
    let book = open(spec.build());
    let text = book.as_ref().map(words).unwrap_or_default();
    assert!(text.contains("unclosed bold both"), "{:?}", book.err());
    assert!(text.contains("after &bogus; & tag end"));
    assert!(!text.contains("hidden()"));
    assert!(text.contains("fi\u{fffd}\u{fffd}ne"));
}

#[test]
fn missing_and_escaping_paths_are_skipped() {
    let mut spec = Spec::new(&[
        "<p>Here.</p><img src=\"../../../etc/passwd\" alt=\"escaped\"/>\
         <img src=\"/abs.png\" alt=\"absolute\"/><img src=\"file:///etc/passwd\" alt=\"file\"/>",
    ]);
    spec.ghosts.push("ghost");
    let book = open(spec.build());
    let text = book.as_ref().map(words).unwrap_or_default();
    assert!(text.contains("Here."), "{:?}", book.err());
    for alt in ["escaped", "absolute", "file"] {
        assert!(text.contains(alt), "{alt} should show as text");
    }
    let mut empty = Spec::new(&["<p> </p><script>no()</script>"]);
    empty.ghosts.push("ghost");
    assert_eq!(open(empty.build()).err(), Some(OpenError::Empty));
}

#[test]
fn a_giant_picture_shows_its_alt_text() {
    let mut spec = Spec::new(&["<p>Before.</p><img src=\"giant.png\" alt=\"Too big to draw\"/>"]);
    let attributes = "id=\"giant\" media-type=\"image/png\"".to_owned();
    spec.extra.push((
        "giant.png".to_owned(),
        claimed_png(100_000, 100_000),
        attributes,
    ));
    let book = open(spec.build());
    let text = book.as_ref().map(words).unwrap_or_default();
    assert!(text.contains("Too big to draw"), "{:?}", book.err());
}

#[test]
fn deep_markup_and_costly_styles_open() {
    let deep = format!(
        "{}<p>Deep.</p>{}",
        "<div>".repeat(DEEP),
        "</div>".repeat(DEEP)
    );
    let rules = "p { font-style: italic }".repeat(5000);
    let sheet = format!("<style>{rules}</style>").repeat(100);
    let paragraphs = "<p class=\"c\">w</p>".repeat(20_000);
    let styled = chapter(&format!("{paragraphs}<p>Styled.</p>")).replacen(
        "<title>c</title>",
        &format!("<title>c</title>{sheet}"),
        1,
    );
    let mut spec = Spec::new(&[&deep]);
    spec.chapters.push(styled.into_bytes());
    let started = std::time::Instant::now();
    let book = open_on_worker(spec.build());
    let text = book.as_ref().map(words).unwrap_or_default();
    assert!(
        text.contains("Deep.") && text.contains("Styled."),
        "{:?}",
        book.err()
    );
    assert!(started.elapsed().as_secs() < 60);
}

#[test]
fn a_flood_of_paragraphs_opens_and_past_the_cap_is_refused() {
    let book = open(Spec::new(&[&"<p>w</p>".repeat(400_000)]).build());
    assert!(book.is_ok_and(|b| b.page_count() > 9000));
    let flood = "<p>w</p>".repeat(MAX_BLOCKS + 1);
    assert_eq!(
        open(Spec::new(&[&flood]).build()).err(),
        Some(OpenError::TooLarge)
    );
}

#[test]
fn mangled_copies_of_a_book_never_crash() {
    let book = sample::epub(2, "Sample");
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..48 {
        let mut copy = book.clone();
        if round % 4 == 0 {
            copy.truncate(next() as usize % copy.len());
        }
        for _ in 0..1 + round % 8 {
            let at = next() as usize % copy.len().max(1);
            if let Some(b) = copy.get_mut(at) {
                *b ^= 1 << (next() % 8);
            }
        }
        let _ = open(copy);
    }
}

#[test]
fn footnotes_open_in_place_and_cross_references_still_jump() {
    let one = "<h1>One</h1>\
        <p>Rice<a epub:type=\"noteref\" href=\"c2.xhtml#n1\">1</a>, \
        boats<a href=\"c2.xhtml#n2\">[2]</a>, \
        an aside<a href=\"#a\">*</a>, \
        <a href=\"c2.xhtml#two\">3</a> and <a href=\"c2.xhtml#n1\">the notes</a>.</p>\
        <aside id=\"a\" epub:type=\"footnote\"><p>First part.</p><p>Second ↩</p></aside>";
    let two = "<h1 id=\"two\">Two</h1>\
        <ol><li id=\"n1\">Grown in the delta.</li>\
        <li id=\"n2\"><p>Out at dawn.</p></li></ol>";
    let book = open(Spec::new(&[one, two]).build()).ok();
    let to = book.as_ref().map(destinations).unwrap_or_default();
    let note = |text: &str| {
        to.iter()
            .any(|d| matches!(d, Destination::Note { text: t, .. } if t == text))
    };
    assert!(note("Grown in the delta."), "a marked noteref: {to:?}");
    assert!(
        note("Out at dawn."),
        "a mark-like link to a list item: {to:?}"
    );
    assert!(
        note("First part.\n\nSecond"),
        "a semantic aside, arrow dropped"
    );
    let jumps = to
        .iter()
        .filter(|d| matches!(d, Destination::Page(_)))
        .count();
    assert_eq!(jumps, 2, "{to:?}");
}

#[test]
fn a_full_height_flex_page_centres_what_it_holds() {
    let page = |inner: &str| {
        format!(
            "<div style=\"display: flex; height: 94vh; justify-content: center; \
             align-items: center\"><div><p style=\"line-height: 1em\"><br/></p>{inner}\
             <p style=\"line-height: 1em\"><br/></p></div></div>"
        )
    };
    let table = "<table style=\"width: 17em; margin: 0 auto; border: 0.3em double\">\
                 <tr><td><p>Key</p><p>Word</p></td></tr></table>";
    for (name, inner) in [("plain", "<p>Key</p><p>Word</p>"), ("table", table)] {
        let book = open(Spec::new(&[&page(inner)]).build());
        let Ok(book) = book else {
            panic!("{name} didn't open");
        };
        let height = book.page_size().1;
        let tops: Vec<f32> = (book.text(0).iter())
            .filter_map(|l| l.chars.first().map(|c| c.rect[1]))
            .collect();
        let first = tops.first().copied().unwrap_or(0.0);
        assert!(first > height * 0.3, "{name}: {tops:?} of {height}");
    }
}
