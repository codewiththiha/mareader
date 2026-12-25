//! The words page scrolls full width: margins wheel, the deck stays fixed.

use super::*;
use crate::common::{shown_in, wheel};

/// Every demo lemma, in seed order.
const LEMMAS: [&str; 8] = [
    "lintel",
    "gaunt",
    "ponder",
    "arcane",
    "brusquely",
    "tenuous",
    "forage",
    "reverie",
];

/// The memorize button a lemma's rows show: undo when memorized.
fn label_of(h: &H, lemma: &str) -> String {
    ["Un-memorize ", "Memorize "]
        .iter()
        .map(|verb| format!("{verb}{lemma}"))
        .find(|label| h.query_all_by_label(label).next().is_some())
        .unwrap_or_else(|| panic!("no memorize button for {lemma}"))
}

#[test]
fn the_words_page_scrolls_from_both_margins() {
    let mut h = words();
    h.set_size(egui::vec2(1200.0, 440.0));
    h.run_steps(10);
    let rects: Vec<(String, egui::Rect)> = LEMMAS
        .iter()
        .filter_map(|lemma| {
            let label = label_of(&h, lemma);
            let rect = h.query_all_by_label(&label).next().map(|node| node.rect());
            rect.map(|rect| (label, rect))
        })
        .collect();
    assert_eq!(
        rects.len(),
        LEMMAS.len(),
        "every demo word shows its button"
    );
    let inside = |rect: &egui::Rect| rect.top() < 440.0 && rect.bottom() > 0.0;
    assert!(
        rects.iter().any(|(_, rect)| inside(rect)),
        "a row starts on screen"
    );
    let lowest = match rects.iter().max_by(|a, b| a.1.top().total_cmp(&b.1.top())) {
        Some((label, _)) => label.clone(),
        None => panic!("rows laid out"),
    };
    assert!(
        !shown_in(&h, &lowest, 440.0),
        "the lowest row starts off screen"
    );
    let deck_top = h.get_by_label("Export CSV").rect().top();
    let first = match rects.iter().min_by(|a, b| a.1.top().total_cmp(&b.1.top())) {
        Some(pair) => pair.clone(),
        None => panic!("rows laid out"),
    };
    wheel(
        &mut h,
        egui::pos2((first.1.left() - 14.0).max(268.0), first.1.center().y),
        900.0,
    );
    let moved = h
        .query_all_by_label(&first.0)
        .next()
        .is_none_or(|node| (first.1.top() - node.rect().top()).abs() > 1.0);
    assert!(moved, "the page scrolled under a wheel in the left margin");
    for _ in 0..16 {
        if shown_in(&h, &lowest, 440.0) {
            break;
        }
        wheel(&mut h, egui::pos2(1192.0, 220.0), 900.0);
    }
    assert!(
        shown_in(&h, &lowest, 440.0),
        "the right margin scrolls to the last row"
    );
    assert_eq!(
        h.get_by_label("Export CSV").rect().top(),
        deck_top,
        "the deck stays fixed while the rows scroll"
    );
}
