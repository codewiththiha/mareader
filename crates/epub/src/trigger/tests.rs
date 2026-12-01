use super::*;
use mareader_reflow::Role;

#[test]
fn triggers_are_read_by_observer_with_any_prefix() {
    let xhtml = r#"<html xmlns:epub="http://www.idpf.org/2007/ops"
            xmlns:ev="http://www.w3.org/2001/xml-events"><head>
            <epub:trigger ev:observer="go" ev:event="click" action="play" ref="clip"/>
            <ops:trigger xev:observer="go" xev:event="click" action="hide" ref="hint"/>
            <epub:trigger ev:observer="go" ev:event="mouseover" action="show" ref="x"/>
            <epub:trigger ev:observer="go" ev:event="click" action="explode" ref="y"/>
            <trigger observer="go" event="click" action="show" ref="z"/>
            </head><body/></html>"#;
    let chapter = read(xhtml);
    let actions = chapter.observers.get("go").cloned().unwrap_or_default();
    assert_eq!(
        actions,
        [
            (Action::Play, "clip".to_owned()),
            (Action::Hide, "hint".to_owned())
        ]
    );
    assert_eq!(chapter.targets, HashSet::from(["hint".to_owned()]));
    assert!(read("<p>no triggers</p>").observers.is_empty());
}

fn words(s: &str) -> Block {
    Block::text(Role::Paragraph, s)
}

#[test]
fn only_changed_blocks_are_laid_again() {
    let base = [words("a"), words("b"), words("c"), words("d")];
    let new = vec![words("a"), words("B"), words("c"), words("d")];
    let laid = changes(&base, new, 10, None);
    assert_eq!(laid.len(), 1);
    let [one] = laid.as_slice() else {
        return;
    };
    assert_eq!((one.from.block, one.to.block), (11, 12));
    assert_eq!(one.blocks.len(), 1);
    assert_eq!(one.id, TRIGGERED | 11);
}

#[test]
fn a_new_block_takes_a_neighbour_and_runs_merge() {
    let base = [words("a"), words("c"), words("e")];
    let new = vec![words("a"), words("b"), words("c"), words("e"), words("f")];
    let laid = changes(&base, new, 0, None);
    let spans: Vec<_> = laid
        .iter()
        .map(|i| (i.from.block, i.to.block, i.blocks.len()))
        .collect();
    assert_eq!(spans, [(1, 3, 4)]);
    let gone = changes(&base, vec![words("a"), words("e")], 0, None);
    let spans: Vec<_> = gone
        .iter()
        .map(|i| (i.from.block, i.to.block, i.blocks.len()))
        .collect();
    assert_eq!(spans, [(1, 3, 1)]);
}

#[test]
fn runs_grow_to_the_whole_box() {
    let boxed = Arc::new(mareader_reflow::Boxed::default());
    let in_box = |s: &str, b: &Arc<mareader_reflow::Boxed>| {
        let mut block = words(s);
        block.frame.boxes = mareader_reflow::thin_vec![Arc::clone(b)];
        block
    };
    let base = [
        words("a"),
        in_box("b", &boxed),
        in_box("c", &boxed),
        words("d"),
    ];
    let other = Arc::new(mareader_reflow::Boxed::default());
    let new = vec![
        words("a"),
        in_box("b", &other),
        in_box("C", &other),
        words("d"),
    ];
    let laid = changes(&base, new, 0, None);
    let spans: Vec<_> = laid.iter().map(|i| (i.from.block, i.to.block)).collect();
    assert_eq!(spans, [(1, 3)]);
}
