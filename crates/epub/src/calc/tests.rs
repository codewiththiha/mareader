use super::*;

fn len(v: &str) -> Option<Len> {
    maths(v).and_then(Sum::length)
}

#[test]
fn calc_adds_scales_and_mixes_units() {
    assert_eq!(len("calc(10px + 2px * 3)"), Some(Len::Px(16.0)));
    assert_eq!(len("calc((1em + 1em) / 4)"), Some(Len::Em(0.5)));
    assert_eq!(len("CALC(1in - 48px)"), Some(Len::Px(48.0)));
    assert_eq!(
        len("calc(100% - 2em)"),
        Some(Len::Mix {
            px: 0.0,
            em: -2.0,
            pct: 100.0
        })
    );
    assert_eq!(len("-webkit-calc(50% + 0px)"), Some(Len::Percent(50.0)));
    assert_eq!(len("calc(1.5e1px)"), Some(Len::Px(15.0)));
    assert_eq!(len("calc(2ex)"), Some(Len::Em(1.0)));
}

#[test]
fn calc_refuses_what_css_refuses() {
    for bad in [
        "calc(1em+2px)",
        "calc(1em -2px)",
        "calc(2px * 3px)",
        "calc(1px / 0)",
        "calc(1px + 2)",
        "calc(1px",
        "calc(1px) x",
        "calc(3 furlongs)",
        "clamp(1px, 2px)",
    ] {
        assert_eq!(len(bad), None, "{bad}");
    }
    let deep = format!("{}1px{}", "calc(".repeat(40), ")".repeat(40));
    assert_eq!(len(&deep), None);
}

#[test]
fn min_max_and_clamp_pick_an_argument() {
    assert_eq!(len("min(10px, 2em)"), Some(Len::Px(10.0)));
    assert_eq!(len("max(10px, 2em)"), Some(Len::Em(2.0)));
    assert_eq!(len("clamp(1rem, 10px, 2rem)"), Some(Len::Px(16.0)));
    assert_eq!(len("clamp(1rem, 100px, 2rem)"), Some(Len::Px(32.0)));
    assert_eq!(len("min(100%, 30em)"), Some(Len::Em(30.0)));
    assert_eq!(len("calc(min(4px, 8px) * 2)"), Some(Len::Px(8.0)));
    assert_eq!(maths("calc(1.2 * 1.25)").map(|s| s.n), Some(1.5));
}

#[test]
fn var_fills_in_with_fallbacks() {
    let vars = vec![
        ("--gap".to_owned(), "2em".to_owned()),
        ("--ink".to_owned(), "#336".to_owned()),
    ];
    let s = |v: &str| substitute(v, &vars);
    assert_eq!(s("var(--gap) 0").as_deref(), Some("2em 0"));
    assert_eq!(s("1px solid VAR(--ink)").as_deref(), Some("1px solid #336"));
    assert_eq!(s("var(--none, red)").as_deref(), Some("red"));
    assert_eq!(s("var(--none, var(--gap))").as_deref(), Some("2em"));
    assert_eq!(s("var(--none,)").as_deref(), Some(""));
    assert_eq!(s("calc(var(--gap) * 2)").as_deref(), Some("calc(2em * 2)"));
    assert_eq!(s("var(--none)"), None);
    assert_eq!(s("var(--gap"), None);
    assert!(has_var("x var(--a)") && !has_var("somevar(--a)"));
}

#[test]
fn custom_properties_inherit_settle_and_drop_cycles() {
    let parent: Vars = vec![("--a".to_owned(), "1px".to_owned())].into();
    let own = [
        ("--b".to_owned(), "var(--c) var(--a)".to_owned()),
        ("--c".to_owned(), "2px".to_owned()),
        ("--x".to_owned(), "var(--y)".to_owned()),
        ("--y".to_owned(), "var(--x)".to_owned()),
        ("--gone".to_owned(), "var(--nothing)".to_owned()),
    ];
    let vars = resolve(&parent, &[&own]);
    let get = |n: &str| vars.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    assert_eq!(get("--a"), Some("1px"));
    assert_eq!(get("--b"), Some("2px 1px"));
    assert_eq!((get("--x"), get("--y"), get("--gone")), (None, None, None));
    assert!(Arc::ptr_eq(&resolve(&parent, &[&[]]), &parent));
    let reset = [("--a".to_owned(), "initial".to_owned())];
    assert!(resolve(&parent, &[&reset]).is_empty());
}

#[test]
fn doubling_values_stop_at_the_cap() {
    let mut own = vec![("--v0".to_owned(), "xxxxxxxxxxxxxxxx".to_owned())];
    for i in 1..20 {
        own.push((format!("--v{i}"), format!("var(--v{0}) var(--v{0})", i - 1)));
    }
    let vars = resolve(&Arc::from([]), &[&own]);
    assert!(vars.iter().all(|(_, v)| v.len() <= MAX_VALUE));
    assert!(vars.len() < own.len());
}
