use super::*;

mod cascade;

fn none() -> Vars {
    Arc::from([])
}

fn el(tag: &str, classes: &[&str]) -> El {
    El {
        tag: tag.to_owned(),
        classes: classes.iter().map(|c| (*c).to_owned()).collect(),
        index: 1,
        type_index: 1,
        ..El::default()
    }
}

fn cascade(css: &str, chain: &[El]) -> Decl {
    let sheet = Arc::new(Stylesheet::parse(css, "/s.css"));
    let path: Vec<Ctx<'_>> = chain.iter().map(|el| Ctx { el, before: &[] }).collect();
    declared(&[sheet], &path, &Decl::default(), (None, ""), &none())
}

fn styled(css: &str, tag: &str, classes: &[&str], inherited: &Vars) -> Decl {
    let sheet = Arc::new(Stylesheet::parse(css, "/OEBPS/css/s.css"));
    let e = el(tag, classes);
    let path = [Ctx {
        el: &e,
        before: &[],
    }];
    let inline = (None, "/OEBPS/text/c.xhtml");
    declared(&[sheet], &path, &Decl::default(), inline, inherited)
}

#[test]
fn vertical_words_take_their_older_names() {
    assert_eq!(writing_words("vertical-rl"), Some(true));
    assert_eq!(writing_words("tb-rl"), Some(true));
    assert_eq!(writing_words("horizontal-tb"), Some(false));
    assert_eq!(writing_words("sideways"), None);
    assert_eq!(orient_words("upright"), Some(Orient::Upright));
    assert_eq!(orient_words("sideways-right"), Some(Orient::Sideways));
    assert_eq!(combine_words("horizontal"), Some(true));
    assert_eq!(combine_words("digits 2"), Some(true));
    assert_eq!(combine_words("none"), Some(false));
}

#[test]
fn pseudo_element_rules_style_only_their_boxes() {
    let css = "p::before { content: 'a' } p.x:before { content: 'b'; color: red } \
                   p { color: blue } p::selection { color: green } \
                   div::before span { color: red } li::marker { color: red }";
    let sheet = Arc::new(Stylesheet::parse(css, "/s.css"));
    let (plain, x) = (el("p", &[]), el("p", &["x"]));
    let content = |e: &El, which| {
        let path = [Ctx { el: e, before: &[] }];
        declared_pseudo(&[Arc::clone(&sheet)], &path, which, &none()).and_then(|d| d.content)
    };
    let text = |s: &str| Some(Content::Items(Arc::from([generated::Item::Text(s.into())])));
    assert_eq!(content(&plain, PseudoEl::Before), text("a"));
    assert_eq!(content(&x, PseudoEl::Before), text("b"));
    assert_eq!(content(&plain, PseudoEl::After), None);
    let own = cascade(css, &[x]);
    assert_eq!(own.content, None);
    assert_eq!(own.ink, colour("blue").flatten());
    assert_eq!(cascade(css, &[el("div", &[]), el("span", &[])]).ink, None);
    let marker = [Ctx {
        el: &el("li", &[]),
        before: &[],
    }];
    let red = declared_pseudo(&[Arc::clone(&sheet)], &marker, PseudoEl::Marker, &none());
    assert_eq!(red.and_then(|d| d.ink), colour("red").flatten());
    let q = [Ctx {
        el: &el("q", &[]),
        before: &[],
    }];
    let open = declared_pseudo(&[], &q, PseudoEl::Before, &none()).and_then(|d| d.content);
    assert_eq!(
        open,
        Some(Content::Items(Arc::from([generated::Item::OpenQuote])))
    );
}

#[test]
fn list_styles_counters_and_quotes_declare() {
    let d = Decl::parse(
        "list-style: upper-roman inside url(dot.png); counter-reset: ch 2 sec; \
             counter-increment: ch; quotes: '«' '»'",
    );
    assert_eq!(d.list_style, generated::list_style("upper-roman"));
    assert_eq!(d.list_image, Some(Some(Arc::from("dot.png"))));
    assert_eq!(d.unmarked, Some(false));
    let reset = d.counter_reset.as_deref().map(<[_]>::to_vec);
    assert_eq!(reset, Some(vec![("ch".into(), 2), ("sec".into(), 0)]));
    assert_eq!(d.counter_increment.as_deref().map(<[_]>::len), Some(1));
    assert_eq!(d.quotes.as_deref().map(<[_]>::len), Some(1));
    let none = Decl::parse("list-style: none");
    assert_eq!((none.unmarked, none.list_image), (Some(true), Some(None)));
    let parent = Computed::default().child(&d);
    let child = parent.child(&Decl::default());
    assert_eq!(child.list_style, generated::list_style("upper-roman"));
    assert!(child.quotes.is_some());
}

#[test]
fn type_features_join_their_groups_then_the_settings() {
    let d = Decl::parse(
        "font-variant-numeric: oldstyle-nums tabular-nums; font-variant-ligatures: none; \
             font-kerning: none; font-feature-settings: \"liga\" 1, 'zero', \"tnum\" off, \"wxyz\"",
    );
    let c = Computed::default().child(&d);
    let wanted = "\"liga\" 1, \"clig\" 0, \"dlig\" 0, \"hlig\" 0, \"calt\" 0, \
                      \"kern\" 0, \"onum\" 1, \"tnum\" 0, \"zero\" 1";
    assert_eq!(c.features().source(), wanted);
    let child = c.child(&Decl::parse("font-variant-numeric: lining-nums wide"));
    assert_eq!(child.features(), c.features());
    let shorthand = Decl::parse("font-variant: all-small-caps slashed-zero");
    let c = Computed::default().child(&shorthand);
    assert_eq!(
        (c.case(), c.features().source()),
        (Case::AllSmall, "\"zero\" 1".into())
    );
    let font = c.child(&Decl::parse("font: small-caps 1em serif"));
    assert_eq!(
        (font.case(), font.features()),
        (Case::Small, Features::default())
    );
    let lower = Decl::parse("text-transform: lowercase; font-variant-caps: small-caps");
    assert_eq!(Computed::default().child(&lower).case(), Case::AllSmall);
}

#[test]
fn last_lines_and_page_breaks_read_as_written() {
    let d = Decl::parse(
        "text-align-last: center; widows: 3; orphans: 0; break-inside: avoid; \
             page-break-after: avoid; break-before: avoid",
    );
    let c = Computed::default().child(&d);
    assert_eq!(
        (c.last, c.widows, c.orphans),
        (Some(LastLine::Center), 3, 0)
    );
    assert!(c.whole && c.keep_next && c.keep_last);
    let child = c.child(&Decl::default());
    assert_eq!((child.last, child.widows), (Some(LastLine::Center), 3));
    assert!(!child.whole && !child.keep_next && !child.keep_last);
    let auto = c.child(&Decl::parse("text-align-last: auto; widows: initial"));
    assert_eq!((auto.last, auto.widows), (None, 2));
    assert!(understood("font-kerning", "none") && !understood("widows", "lots"));
}

#[test]
fn declarations_read_the_supported_properties() {
    let d = Decl::parse("font-style: italic; FONT-WEIGHT: 700 !important; text-align:center");
    assert_eq!(d.italic, Some(true));
    assert_eq!(d.weight, Some(Weight::Abs(700)));
    assert_eq!(d.align, Some(TextAlign::Center));
    assert_eq!(Decl::parse("display: none").display, Some(Display::None));
    assert_eq!(
        Decl::parse("font: italic bold 1em serif").italic,
        Some(true)
    );
    let d = Decl::parse("margin: 1em 2px; border: #fff 1px double; letter-spacing: 0.2em");
    let (em, px) = (Some(Len::Em(1.0)), Some(Len::Px(2.0)));
    assert_eq!(d.margin, [em, px, em, px]);
    assert_eq!(d.border_style, [Some(BorderStyle::Double); 4]);
    assert_eq!(d.border_width, [Some(Len::Px(1.0)); 4]);
    assert_eq!(d.letter, Some(Len::Em(0.2)));
    let d = Decl::parse("border-top: solid 1px #FFF; font-family: \"Title A\", serif");
    assert_eq!(d.border_style[0], Some(BorderStyle::Solid));
    assert_eq!(d.border_style[1], None);
    assert_eq!(d.border_colour[0], Some(Some([255; 3])));
    let e = Decl::parse("border: 1px solid rgb(10, 20, 30); border-left-color: red");
    assert_eq!(e.border_colour[1], Some(Some([10, 20, 30])));
    assert_eq!(e.border_colour[3], Some(Some([255, 0, 0])));
    let e = Decl::parse("color: navy; border-bottom: thin dotted");
    let c = Computed::default().child(&e);
    assert_eq!(c.border_colour[2], Some([0, 0, 128]));
    let c = Computed::default().child(&Decl::parse("border-color: teal #fff"));
    assert_eq!(
        c.border_colour,
        [
            Some([0, 128, 128]),
            Some([255; 3]),
            Some([0, 128, 128]),
            Some([255; 3])
        ]
    );
    let family: Vec<String> = d.family.iter().flat_map(|f| f.iter().cloned()).collect();
    assert_eq!(family, ["Title A", "serif"]);
    assert_eq!(Decl::parse("color: red").ink, Some([255, 0, 0]));
    assert!(Decl::parse("color: currentcolor").is_empty());
}

#[test]
fn colours_read_every_form_and_inherit() {
    let c = |v: &str| colour(v).flatten();
    assert_eq!(c("teal"), Some([0, 128, 128]));
    assert_eq!(c("rebeccapurple"), Some([102, 51, 153]));
    assert_eq!(c("#0a0"), Some([0, 170, 0]));
    assert_eq!(c("rgb(10 20 30 / 50%)"), Some([10, 20, 30]));
    assert_eq!(c("hsl(120, 100%, 25%)"), Some([0, 128, 0]));
    assert_eq!(c("hsl(0.5turn 100% 50%)"), Some([0, 255, 255]));
    assert_eq!(c("nonsense"), None);
    let parent = Computed::default().child(&Decl::parse("color: navy"));
    let child = parent.child(&Decl::parse("font-weight: bold"));
    assert_eq!(child.ink, Some([0, 0, 128]));
    assert_eq!(Computed::default().ink, None);
}

#[test]
fn lengths_compute_from_every_unit() {
    let px = |v: &str| len(v).and_then(|l| l.px(10.0, 200.0));
    assert_eq!(px("12pt"), Some(16.0));
    assert_eq!(px("1.5em"), Some(15.0));
    assert_eq!(px("2rem"), Some(32.0));
    assert_eq!(px("50%"), Some(100.0));
    assert_eq!(px("1in"), Some(96.0));
    assert_eq!(px("0"), Some(0.0));
    assert_eq!(px("-0.5em"), Some(-5.0));
    assert_eq!(px("3"), None);
    assert_eq!(len("auto"), Some(Len::Auto));
}

#[test]
fn selectors_combine_and_specificity_orders_them() {
    let css = "p { text-align: right } div p { text-align: center }\n\
                   div > p.x { text-align: left } #me { font-style: italic }\n\
                   p:first-child { font-weight: bold } a:hover { font-weight: 900 }\n\
                   [epub|type~=\"note\"] { display: none } p::first-letter { font-size: 3em }";
    let div = el("div", &[]);
    let align = |chain: &[El]| cascade(css, chain).align;
    assert_eq!(align(&[el("p", &[])]), Some(TextAlign::Right));
    assert_eq!(
        align(&[div.clone(), el("span", &[]), el("p", &[])]),
        Some(TextAlign::Center)
    );
    assert_eq!(
        align(&[div.clone(), el("p", &["x"])]),
        Some(TextAlign::Left)
    );
    assert_eq!(
        align(&[el("section", &[]), el("p", &["x"])]),
        Some(TextAlign::Right)
    );
    let mut me = el("p", &[]);
    me.id = Some("me".to_owned());
    me.index = 2;
    let d = cascade(css, &[me]);
    assert_eq!((d.italic, d.weight), (Some(true), None));
    assert_eq!(cascade(css, &[el("p", &[])]).weight, Some(Weight::Abs(700)));
    assert_eq!(cascade(css, &[el("a", &[])]).weight, None);
    let mut note = el("aside", &[]);
    note.attrs
        .push(("epub:type".to_owned(), "foot note".to_owned()));
    assert_eq!(cascade(css, &[note]).display, Some(Display::None));
    assert_eq!(cascade(css, &[el("p", &[])]).size, None);
}

#[test]
fn siblings_match_by_what_came_before() {
    let sheet = Arc::new(Stylesheet::parse(
        "h1 + p { font-style: italic } h1 ~ ul { font-weight: bold }",
        "/s.css",
    ));
    let (body, h1, hr) = (el("body", &[]), el("h1", &[]), el("hr", &[]));
    let p = el("p", &[]);
    let decl = |before: &[El], subject: &El| {
        let path = [
            Ctx {
                el: &body,
                before: &[],
            },
            Ctx {
                el: subject,
                before,
            },
        ];
        declared(
            std::slice::from_ref(&sheet),
            &path,
            &Decl::default(),
            (None, ""),
            &none(),
        )
    };
    assert_eq!(decl(std::slice::from_ref(&h1), &p).italic, Some(true));
    assert_eq!(decl(&[h1.clone(), hr.clone()], &p).italic, None);
    assert_eq!(
        decl(&[h1, hr], &el("ul", &[])).weight,
        Some(Weight::Abs(700))
    );
}

#[test]
fn important_and_inline_styles_win_in_order() {
    let sheet = Arc::new(Stylesheet::parse(
        ".a { text-align: center !important } p.a { text-align: right }",
        "/s.css",
    ));
    let p = el("p", &["a"]);
    let path = [Ctx {
        el: &p,
        before: &[],
    }];
    let d = declared(
        std::slice::from_ref(&sheet),
        &path,
        &Decl::default(),
        (Some("text-align: left"), ""),
        &none(),
    );
    assert_eq!(d.align, Some(TextAlign::Center));
    let d = declared(
        &[sheet],
        &path,
        &Decl::default(),
        (Some("text-align: left !important"), ""),
        &none(),
    );
    assert_eq!(d.align, Some(TextAlign::Left));
}

#[test]
fn media_and_faces_are_read_and_print_is_not() {
    let sheet = Stylesheet::parse(
        "@media print { p { font-style: italic } }\n\
             @media screen and (min-width: 1px) { p { font-weight: bold } }\n\
             @font-face { font-family: \"title\"; src: url(../Fonts/title.ttf) format(\"truetype\") }\n\
             @font-face { font-family: broken }",
        "/OEBPS/Styles/main.css",
    );
    let p = el("p", &[]);
    let path = [Ctx {
        el: &p,
        before: &[],
    }];
    let d = declared(
        &[Arc::new(sheet)],
        &path,
        &Decl::default(),
        (None, ""),
        &none(),
    );
    assert_eq!((d.italic, d.weight), (None, Some(Weight::Abs(700))));
    let sheet = Stylesheet::parse(
        "@font-face { font-family: \"title\"; src: url(../Fonts/title.ttf) }",
        "/OEBPS/Styles/main.css",
    );
    let face = sheet.faces.first().cloned();
    assert_eq!(face.as_ref().map(|f| f.family.as_str()), Some("title"));
    assert_eq!(
        face.map(|f| f.src),
        Some(vec!["/OEBPS/Fonts/title.ttf".to_owned()])
    );
}

#[test]
fn computed_styles_inherit_and_resolve_lengths() {
    let root = Computed::default();
    let div = root.child(&Decl::parse("font-size: 0.9em; line-height: 130%"));
    assert!((div.size - 14.4).abs() < 0.01);
    assert!((div.line_px() - 14.4 * 1.3).abs() < 0.01);
    let p = div.child(&Decl::parse(
        "font-size: 0.5em; margin: 1em 0 -0.5em; border-top: 1px solid",
    ));
    assert!((p.size - 7.2).abs() < 0.01);
    assert_eq!(p.line, div.line);
    assert!((p.margin_px(0) - 7.2).abs() < 0.01);
    assert!((p.margin_px(2) + 3.6).abs() < 0.01);
    assert_eq!(p.border, [1.0, 0.0, 0.0, 0.0]);
    let lh = p.child(&Decl::parse("line-height: 1em; font-weight: bolder"));
    assert_eq!((lh.line, lh.weight), (Line::Px(p.size), 700));
    assert_eq!(
        p.child(&Decl::parse("line-height: 1.5")).line_px(),
        1.5 * p.size
    );
}

#[test]
fn junk_and_unclosed_rules_end_quietly() {
    let sheet = Stylesheet::parse("p { font-style: italic; } q { font-weight", "/s.css");
    assert_eq!(sheet.rules.len(), 1);
    let _ = Stylesheet::parse("}}}{{{ ; @ { /* ", "/s.css");
    let _ = Stylesheet::parse("a[ { x: y } :not( { } ::: {} p + { }", "/s.css");
}

#[test]
fn repeated_selectors_merge_so_each_element_meets_few_rules() {
    let sheet = Stylesheet::parse(
        "p { font-style: italic; text-align: center } .x { font-weight: bold }\n\
             p { text-align: right }",
        "/s.css",
    );
    assert_eq!(sheet.rules.len(), 2);
    let p = el("p", &["x"]);
    let path = [Ctx {
        el: &p,
        before: &[],
    }];
    let mut found = 0;
    sheet.matching((&path, None), &mut |_| found += 1);
    assert_eq!(found, 2);
    let mut css = "p { font-style: italic }".repeat(5000);
    css.extend((0..5000).map(|i| format!("t{i}.c {{ font-weight: bold }}")));
    let sheet = Stylesheet::parse(&css, "/s.css");
    let p = el("p", &["c"]);
    let path = [Ctx {
        el: &p,
        before: &[],
    }];
    let mut found = 0;
    sheet.matching((&path, None), &mut |_| found += 1);
    assert_eq!(found, 1);
}
