use super::*;

const AREA: Bounds = Bounds {
    x: 0.0,
    y: 0.0,
    w: 1600.0,
    h: 1000.0,
};

#[test]
fn without_a_pane_its_siblings_fill_the_space() {
    let mut t = PaneTree::new();
    let b = t
        .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    let c = t.split(b, SplitAxis::Vertical, Side::After, AREA).unwrap();
    let rest = t.without(b).layout(AREA);
    assert_eq!(rest.len(), 2);
    let (_, home_c) = t.layout(AREA).into_iter().find(|(p, _)| *p == c).unwrap();
    let (_, c_now) = rest.iter().copied().find(|(p, _)| *p == c).unwrap();
    assert_eq!((c_now.x, c_now.w), (home_c.x, home_c.w));
    assert_eq!((c_now.y, c_now.h), (0.0, AREA.h));
    assert_eq!(t.without(PaneId(99)), t);
    assert_eq!(PaneTree::new().without(PaneId(1)), PaneTree::new());
}

#[test]
fn splits_stop_at_four() {
    let mut t = PaneTree::new();
    let a = t
        .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    t.split(PaneId(1), SplitAxis::Vertical, Side::After, AREA)
        .unwrap();
    t.split(a, SplitAxis::Vertical, Side::After, AREA).unwrap();
    assert_eq!(t.len(), 4);
    assert_eq!(
        t.split(a, SplitAxis::Horizontal, Side::After, AREA),
        Err(TreeError::Full)
    );
}

#[test]
fn layout_tiles_the_area_exactly() {
    let mut t = PaneTree::new();
    t.split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    t.split(PaneId(2), SplitAxis::Vertical, Side::Before, AREA)
        .unwrap();
    let total: f32 = t.layout(AREA).iter().map(|(_, b)| b.w * b.h).sum();
    assert_eq!(total, AREA.w * AREA.h);
    assert_eq!(t.panes(), [PaneId(1), PaneId(3), PaneId(2)]);
}

#[test]
fn a_narrow_pane_refuses_to_split() {
    let mut t = PaneTree::new();
    let narrow = Bounds::new(0.0, 0.0, 300.0, 1000.0);
    assert_eq!(
        t.split(PaneId(1), SplitAxis::Horizontal, Side::After, narrow),
        Err(TreeError::NoRoom(PaneId(1)))
    );
    assert!(
        t.split(PaneId(1), SplitAxis::Vertical, Side::After, narrow)
            .is_ok()
    );
}

#[test]
fn closing_hands_the_space_to_the_sibling() {
    let mut t = PaneTree::new();
    let b = t
        .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    t.close(PaneId(1)).unwrap();
    assert_eq!(t.layout(AREA), [(b, AREA)]);
    assert_eq!(t.close(b), Err(TreeError::LastPane));
    assert_eq!(t.close(PaneId(99)), Err(TreeError::Missing(PaneId(99))));
}

#[test]
fn dividers_resize_within_limits() {
    let mut t = PaneTree::new();
    t.split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    let d = t.dividers(AREA);
    assert_eq!(d.len(), 1);
    assert_eq!(d.first().map(|d| d.at), Some(800.0));
    assert!(t.set_ratio(&[], 0.01));
    assert_eq!(t.dividers(AREA).first().map(|d| d.at), Some(240.0));
    assert!(!t.set_ratio(&[true], 0.5), "a leaf has no ratio");
    assert!(!t.set_ratio(&[], f32::NAN));
}

#[test]
fn nearest_edge_prefers_right_then_bottom_on_ties() {
    let r = Bounds::new(0.0, 0.0, 100.0, 100.0);
    assert_eq!(Edge::nearest(r, (5.0, 50.0)), Edge::Left);
    assert_eq!(Edge::nearest(r, (50.0, 97.0)), Edge::Bottom);
    assert_eq!(Edge::nearest(r, (50.0, 50.0)), Edge::Right);
    assert_eq!(Edge::nearest(r, (f32::NAN, 50.0)), Edge::Right);
}

#[test]
fn a_swap_trades_places_and_keeps_the_boxes() {
    let mut t = PaneTree::new();
    let b = t
        .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    let before = t.layout(AREA);
    t.swap(PaneId(1), b).unwrap();
    let after = t.layout(AREA);
    assert_eq!(after[0], (b, before[0].1));
    assert_eq!(after[1], (PaneId(1), before[1].1));
    assert_eq!(
        t.swap(PaneId(1), PaneId(9)),
        Err(TreeError::Missing(PaneId(9)))
    );
}

#[test]
fn a_moved_pane_halves_its_target_and_keeps_its_id() {
    let mut t = PaneTree::new();
    let b = t
        .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    t.move_to(PaneId(1), b, Edge::Bottom, AREA).unwrap();
    let boxes = t.layout(AREA);
    assert_eq!(boxes[0], (b, Bounds::new(0.0, 0.0, 1600.0, 500.0)));
    assert_eq!(
        boxes[1],
        (PaneId(1), Bounds::new(0.0, 500.0, 1600.0, 500.0))
    );
    let c = t
        .split(b, SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    assert!(c != b && c != PaneId(1));
}

#[test]
fn a_move_that_will_not_fit_changes_nothing() {
    let mut t = PaneTree::new();
    let b = t
        .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
        .unwrap();
    let small = Bounds::new(0.0, 0.0, 1600.0, 300.0);
    let before = t.clone();
    let refused = t.move_to(PaneId(1), b, Edge::Bottom, small);
    assert_eq!(refused, Err(TreeError::NoRoom(b)));
    assert_eq!(t, before);
    assert_eq!(t.move_to(b, b, Edge::Left, AREA), Err(TreeError::Itself));
}
