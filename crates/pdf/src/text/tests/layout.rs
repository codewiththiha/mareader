use super::*;

fn glyph_page(lines: &[(&str, f32)], y: f32) -> PageText {
    let rows = lines.iter().enumerate();
    let glyphs = rows.flat_map(|(n, (text, x))| row(text, *x, y + 15.0 * n as f32));
    PageText::from_glyphs(glyphs.collect())
}

fn wrapped(text: &PageText) -> Vec<bool> {
    text.lines.iter().map(|l| l.wraps).collect()
}

fn page() -> PageText {
    let mut glyphs = row("Hello world", 0.0, 20.0);
    glyphs.extend(row("two", 0.0, 40.0));
    glyphs.extend(row("words", 50.0, 40.0));
    PageText::from_glyphs(glyphs)
}

#[test]
fn a_pdf_paragraph_wraps_where_the_next_word_would_not_fit() {
    let text = glyph_page(
        &[
            ("5.Question", 0.0),
            (
                "What is Crockford's view on the evolution of technologies",
                0.0,
            ),
            ("like JavaScript and the importance of simplicity in", 0.0),
            ("design?", 0.0),
            ("Answer: Crockford advocates simplicity.", 0.0),
        ],
        0.0,
    );
    assert_eq!(wrapped(&text), [false, false, true, true, false]);
    let mut linked = row("Every line of this paragraph runs to here", 0.0, 0.0);
    linked.extend(row("and goes on below.", 0.0, 15.0));
    linked.extend(row("Next chapter", 0.0, 30.0));
    linked.extend(row("github.com/codewiththiha/mareader2", 300.0, 30.0));
    assert_eq!(
        wrapped(&PageText::from_glyphs(linked)),
        [false, true, false]
    );
    assert_eq!(
        text.text(0..text.len()),
        "5.Question\nWhat is Crockford's view on the evolution of technologies \
         like JavaScript and the importance of simplicity in design?\n\
         Answer: Crockford advocates simplicity."
    );
}

#[test]
fn lines_beside_a_figure_wrap_at_its_edge() {
    let lines = [
        "My mistake was to answer a ",
        "thumbnail sketch of how to ",
        "implement a Merge Sort on ",
        "disk, than furthering his education, in a popular book ",
    ];
    let glyphs = || {
        let rows = lines.iter().enumerate();
        rows.flat_map(|(n, t)| row(t, 0.0, 15.0 * n as f32))
            .collect()
    };
    let cover = Bounds {
        x0: 300.0,
        y0: -20.0,
        x1: 500.0,
        y1: 40.0,
    };
    let text = PageText::beside(glyphs(), &[cover]);
    assert_eq!(wrapped(&text), [false, true, true, true]);
    let bare = PageText::from_glyphs(glyphs());
    assert_eq!(wrapped(&bare), [false, false, false, false]);
}

#[test]
fn short_lines_indents_gaps_and_headings_stay_apart() {
    let long = "A full line of running text reaches the right edge.";
    let list = glyph_page(
        &[
            (long, 0.0),
            ("1. Open the book", 0.0),
            ("2. Turn the page", 0.0),
        ],
        0.0,
    );
    assert_eq!(wrapped(&list), [false, false, false]);
    let indented = glyph_page(&[(long, 0.0), ("Indented, a new one begins.", 30.0)], 0.0);
    assert_eq!(wrapped(&indented), [false, false]);
    let mut cells = row("Rice", 0.0, 0.0);
    cells.extend(row("12", 400.0, 0.0));
    cells.extend(row("Timber", 0.0, 15.0));
    cells.extend(row("5", 400.0, 15.0));
    assert_eq!(wrapped(&PageText::from_glyphs(cells)), [false, false]);
    let mut heading: Vec<Placed> = row("Heading", 0.0, 0.0)
        .into_iter()
        .map(|g| Placed { size: 20.0, ..g })
        .collect();
    heading.extend(row(long, 0.0, 18.0));
    assert_eq!(wrapped(&PageText::from_glyphs(heading)), [false, false]);
    let mut apart = row(long, 0.0, 0.0);
    apart.extend(row("Far below.", 0.0, 60.0));
    assert_eq!(wrapped(&PageText::from_glyphs(apart)), [false, false]);
}

#[test]
fn a_hyphen_or_a_spaceless_script_joins_without_a_space() {
    let hyphen = glyph_page(
        &[
            ("The words of this line run out at exam-", 0.0),
            ("ple.", 0.0),
        ],
        0.0,
    );
    assert_eq!(wrapped(&hyphen), [false, true]);
    assert_eq!(
        hyphen.text(0..hyphen.len()),
        "The words of this line run out at exam-ple."
    );
    let chinese = glyph_page(&[("一二三四五六七八九十", 0.0), ("十一十二", 0.0)], 0.0);
    assert_eq!(wrapped(&chinese), [false, true]);
    assert_eq!(
        chinese.text(0..chinese.len()),
        "一二三四五六七八九十十一十二"
    );
}

#[test]
fn vertical_carets_read_columns_from_the_right() {
    let column = |text: &str, x0: f32| {
        let letters = text.chars().enumerate().map(|(i, ch)| {
            let y0 = 10.0 * i as f32;
            let bounds = Bounds {
                x0,
                y0,
                x1: x0 + 10.0,
                y1: y0 + 10.0,
            };
            (ch, bounds)
        });
        (false, letters.collect())
    };
    let mut p = PageText::from_lines([column("abc", 100.0), column("def", 80.0)]);
    p.set_vertical();
    assert_eq!(p.caret_at(200.0, 0.0), 0, "right of all");
    assert_eq!(p.caret_at(0.0, 0.0), p.len(), "left of all");
    assert_eq!(p.caret_at(105.0, 12.0), 1, "down the first");
    assert_eq!(p.caret_at(85.0, 26.0), 6, "low in the second");
    assert_eq!(
        p.text(p.caret_at(104.0, 1.0)..p.caret_at(84.0, 99.0)),
        "abc\ndef"
    );
}

#[test]
fn lines_are_text_and_the_space_around_them_is_not() {
    let p = set(&[(false, "ab cd"), (false, "ef")]);
    assert!(p.on_line(25.0, -4.0), "the gap between words");
    assert!(p.on_line(50.5, -4.0), "a point of slack");
    assert!(!p.on_line(55.0, -4.0), "past the line's end");
    assert!(!p.on_line(5.0, 6.0), "between the lines");
    assert!(!p.on_line(35.0, 16.0), "past a shorter line");
}

#[test]
fn lines_break_on_new_baselines_and_gaps_become_spaces() {
    let p = page();
    assert_eq!(p.text(0..p.len()), "Hello world\ntwo words");
    assert_eq!(p.lines.len(), 2);
    assert!(p.chars().get(14).is_some_and(|c| c.space_before));
}

#[test]
fn a_caret_lands_by_the_nearest_half_letter() {
    let p = page();
    assert_eq!(p.caret_at(-5.0, 15.0), 0);
    assert_eq!(p.caret_at(13.0, 15.0), 1);
    assert_eq!(p.caret_at(17.0, 15.0), 2);
    assert_eq!(p.caret_at(500.0, 15.0), 11);
    assert_eq!(p.caret_at(10.0, -50.0), 0);
    assert_eq!(p.caret_at(10.0, 900.0), p.len());
    assert_eq!(p.caret_at(0.0, 27.0), 11);
}

#[test]
fn words_stop_at_spaces_gaps_and_punctuation_and_lines_are_whole() {
    let p = PageText::from_glyphs(row("say: don't", 0.0, 10.0));
    assert_eq!(p.text(p.word_at(1)), "say");
    assert_eq!(p.text(p.word_at(3)), ":");
    assert_eq!(p.text(p.word_at(7)), "don't");
    let p = page();
    assert_eq!(p.text(p.word_at(15)), "words");
    assert_eq!(p.text(p.line_at(13)), "two words");
    assert_eq!(p.word_at(999), 999..999);
}

#[test]
fn a_selection_paints_one_box_per_line() {
    let p = page();
    let boxes = p.boxes(6..14);
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes.first().map(|b| (b.x0, b.x1)), Some((60.0, 110.0)));
    assert!(p.char_at(1.0, 15.0) == Some(0) && p.char_at(300.0, 300.0).is_none());
}

#[test]
fn a_ligature_splits_its_box_among_its_letters() {
    let mut c = Collector::default();
    let t = Affine::scale(0.012);
    c.add(t, 900.0, BfString::String("ffi".into()));
    c.add(t, 500.0, BfString::Char('\u{7}'));
    c.add(t, 600.0, BfString::Char('\u{FB02}'));
    let xs: Vec<_> = c.glyphs.iter().map(|g| (g.ch, g.bounds.x0)).collect();
    assert_eq!(xs.len(), 5);
    let letters: String = c.glyphs.iter().map(|g| g.ch).collect();
    assert_eq!(letters, "ffifl");
    assert!(
        xs.iter()
            .zip([0.0, 3.6, 7.2])
            .all(|(a, b)| (a.1 - b).abs() < 1e-4)
    );
}
