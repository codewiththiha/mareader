//! Cascade, specificity, inheritance, and shorthand overrides.

use super::*;

#[test]
fn var_reads_custom_properties_through_the_cascade() {
    let css = "p { --ink: #336699; --gap: 2em; color: var(--ink); \
                   margin: var(--gap) 0; text-indent: var(--none, 3em) } \
                   p.x { --ink: #ff0000 } p.y { color: #008000 } p.z { color: var(--nothing) } \
                   p.u { background-image: var(--art); --art: url(../img/a.png) } \
                   p.w { width: calc(100% - var(--gap)) } p.s { --Case: 1em; text-indent: var(--Case) }";
    let p = styled(css, "p", &[], &none());
    assert_eq!(p.ink, Some([0x33, 0x66, 0x99]));
    let (em2, zero) = (Some(Len::Em(2.0)), Some(Len::Px(0.0)));
    assert_eq!(p.margin, [em2, zero, em2, zero]);
    assert_eq!(p.indent, Some(Len::Em(3.0)));
    assert!(p.vars.as_ref().is_some_and(|v| v.len() == 2));
    assert_eq!(styled(css, "p", &["x"], &none()).ink, Some([255, 0, 0]));
    assert_eq!(styled(css, "p", &["y"], &none()).ink, Some([0, 128, 0]));
    assert_eq!(styled(css, "p", &["z"], &none()).ink, None);
    let u = styled(css, "p", &["u"], &none());
    assert_eq!(u.picture, Some(Some(Arc::from("/OEBPS/img/a.png"))));
    let w = styled(css, "p", &["w"], &none()).width;
    assert_eq!(
        w,
        Some(Len::Mix {
            px: 0.0,
            em: -2.0,
            pct: 100.0
        })
    );
    assert_eq!(styled(css, "p", &["s"], &none()).indent, Some(Len::Em(1.0)));
}

#[test]
fn custom_properties_reach_children_and_generated_boxes() {
    let div = styled("div { --ink: #112233 }", "div", &[], &none());
    let parent = Computed::default().child(&div);
    let p = styled("p { color: var(--ink) }", "p", &[], &parent.vars);
    assert_eq!(p.ink, Some([0x11, 0x22, 0x33]));
    let child = parent.child(&p);
    assert_eq!(child.vars.len(), 1);
    let sheet = Arc::new(Stylesheet::parse(
        "p::before { content: 'x'; color: var(--ink) }",
        "/s.css",
    ));
    let e = el("p", &[]);
    let path = [Ctx {
        el: &e,
        before: &[],
    }];
    let before = declared_pseudo(&[sheet], &path, PseudoEl::Before, &child.vars);
    assert_eq!(before.and_then(|d| d.ink), Some([0x11, 0x22, 0x33]));
}

#[test]
fn global_keywords_reset_what_lower_rules_set() {
    let css = "p { margin: 2em; color: #ff0000; font-weight: bold; display: none } \
                   p.i { margin: initial; color: inherit; display: revert } \
                   p.u { font-weight: unset; margin-top: unset } p.w { margin: inherit } \
                   p.v { color: var(--none, inherit) }";
    let i = styled(css, "p", &["i"], &none());
    assert_eq!(i.margin, [Some(Len::Px(0.0)); 4]);
    assert_eq!(i.ink, None);
    assert_eq!(i.display, Some(Display::None));
    let u = styled(css, "p", &["u"], &none());
    assert_eq!(u.weight, None);
    assert_eq!(
        (u.margin[0], u.margin[1]),
        (Some(Len::Px(0.0)), Some(Len::Em(2.0)))
    );
    assert_eq!(
        styled(css, "p", &["w"], &none()).margin[0],
        Some(Len::Em(2.0))
    );
    assert_eq!(styled(css, "p", &["v"], &none()).ink, None);
    let ink = styled("p { color: initial }", "p", &[], &none()).ink;
    assert_eq!(ink, Some([0, 0, 0]));
    let merged = Stylesheet::parse("p { color: #ff0000 } p { color: unset }", "/s.css");
    let e = el("p", &[]);
    let path = [Ctx {
        el: &e,
        before: &[],
    }];
    let d = declared(
        &[Arc::new(merged)],
        &path,
        &Decl::default(),
        (None, ""),
        &none(),
    );
    assert_eq!(d.ink, None);
}

#[test]
fn imports_layers_supports_and_media_read_as_css_says() {
    let css = "@charset \"utf-8\";\n@import url(\"base.css\");\n@import 'print.css' print;\n\
                   @import url(wide.css) (min-width: 2000px);\n\
                   @import \"grid.css\" layer(x) supports(display: grid) screen;\n\
                   @import url(\"../fonts.css\") supports(display: run-in);\n\
                   @import url(\"two.css\") supports((display: grid) and (color: red)) (color);\n\
                   @layer base { p.l { text-align: center !important; font-style: italic } }\n\
                   p { text-align: right; font-style: normal } \
                   p.l { text-align: left !important } \
                   @supports (display: grid) { p { font-weight: bold } }\n\
                   @supports not (display: grid) { p { color: #ff0000 } }\n\
                   @media (prefers-color-scheme: dark) { p { color: #ffffff } }\n\
                   @container (min-width: 1px) { p { text-indent: 1em } }";
    let sheet = Stylesheet::parse(css, "/OEBPS/css/s.css");
    assert_eq!(
        sheet.imports,
        [
            "/OEBPS/css/base.css",
            "/OEBPS/css/grid.css",
            "/OEBPS/css/two.css"
        ]
    );
    let p = styled(css, "p", &[], &none());
    assert_eq!(p.weight, Some(Weight::Abs(700)));
    assert_eq!((p.ink, p.indent), (None, Some(Len::Em(1.0))));
    let l = styled(css, "p", &["l"], &none());
    assert_eq!(l.italic, Some(false));
    assert_eq!(l.align, Some(TextAlign::Center));
    let order = "@layer base, theme; @layer theme { p { font-weight: bold; \
                     text-align: right !important } p.n { font-style: italic } } \
                     @layer base { p { font-weight: normal; text-align: center !important } \
                     @layer inner { p.n { font-style: normal } } } \
                     @layer { p { text-indent: 1em } } @layer { p { text-indent: 2em } }";
    let p = styled(order, "p", &[], &none());
    assert_eq!(p.weight, Some(Weight::Abs(700)));
    assert_eq!(p.align, Some(TextAlign::Center));
    assert_eq!(p.indent, Some(Len::Em(2.0)));
    assert_eq!(styled(order, "p", &["n"], &none()).italic, Some(true));
    let tail = Stylesheet::parse("p { color: red }\n@import url(late.css);", "/s.css");
    assert_eq!(tail.imports, ["/late.css"]);
}
