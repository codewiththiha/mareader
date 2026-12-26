//! Context menus, deletion and returning to a vocabulary row.

use super::*;
use egui_kittest::kittest::Queryable as _;

fn right_click(h: &mut H, label: &str) {
    h.query_all_by_label(label)
        .next()
        .expect("row")
        .click_secondary();
    h.run_steps(4);
}

fn confirm_delete(h: &mut H) {
    h.get_by_label("Delete").click();
    h.run();
    h.get_by_label("Are you sure?").click();
    h.run_steps(3);
}

#[test]
fn probe_space_rail() {
    let mut h = words();
    h.set_size(egui::vec2(1500.0, 1200.0));
    h.run_steps(24);
    h.get_by_label("Toggle sidebar").click();
    h.run_steps(60);
    let mc = h.get_by_label("Merged").rect().center();
    h.hover_at(mc);
    h.run_steps(3);
    let rc = h
        .query_all_by_label("The Raven")
        .max_by(|a, b| a.rect().width().partial_cmp(&b.rect().width()).unwrap())
        .expect("raven")
        .rect()
        .center();
    h.hover_at(rc);
    h.run_steps(3);
    panic!("PROBE hovered merged@({:.0},{:.0}) raven@({:.0},{:.0})", mc.x, mc.y, rc.x, rc.y);
}

#[test]
fn context_delete_one_book_and_merged_delete_all_books() {
    let mut h = words();
    h.set_size(egui::vec2(1200.0, 1400.0));
    h.run_steps(5);
    let id = h
        .state()
        .session()
        .library_model()
        .words()
        .find(|w| w.lemma == "gaunt")
        .unwrap()
        .id;
    assert_eq!(
        h.state().session().library_model().sightings_of(id).len(),
        2
    );
    right_click(&mut h, "Details for gaunt");
    h.get_by_label("Delete…").click();
    h.run();
    confirm_delete(&mut h);
    assert_eq!(
        h.state().session().library_model().sightings_of(id).len(),
        1
    );
    assert!(h.state().session().library_model().word(id).is_some());

    let mut h = words();
    merged(&mut h);
    h.run();
    let id = h
        .state()
        .session()
        .library_model()
        .words()
        .find(|w| w.lemma == "gaunt")
        .unwrap()
        .id;
    right_click(&mut h, "Details for gaunt");
    h.get_by_label("Delete…").click();
    h.run();
    confirm_delete(&mut h);
    assert!(
        h.state()
            .session()
            .library_model()
            .sightings_of(id)
            .is_empty()
    );
    assert!(h.state().session().library_model().word(id).is_none());
}

#[test]
fn cards_and_list_have_context_selection() {
    for cards in [false, true] {
        let mut h = reader(&[
            ("books", "3"),
            ("words", "demo"),
            ("space", "words"),
            ("space_view", if cards { "cards" } else { "list" }),
        ]);
        merged(&mut h);
        h.run();
        let before = h.get_by_label("Details for gaunt").rect();
        h.hover_at(before.center());
        h.run();
        let hovered = h.get_by_label("Details for gaunt").rect();
        assert_eq!(before.size(), hovered.size(), "hover keeps row geometry");
        right_click(&mut h, "Details for gaunt");
        h.get_by_label("Select").click();
        h.run();
        let selected = h.get_by_label("Details for gaunt").rect();
        assert_eq!(
            before.size(),
            selected.size(),
            "selection keeps row geometry"
        );
        assert!(h.query_by_label("1 selected").is_some());
        h.get_by_label("Clear selection").click();
        h.run();
        assert!(h.query_by_label("1 selected").is_none());
        right_click(&mut h, "Details for gaunt");
        h.get_by_label("Select all visible").click();
        h.run();
        assert!(h.query_all_by_label_contains("selected").next().is_some());
    }
}

#[test]
fn context_navigation_can_return_to_its_word() -> Out {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let raven = dir
        .join("../epub/tests/books/the-raven-gutenberg-17192.epub")
        .canonicalize()?;
    let mut h = reader(&[("epub", raven.to_str().ok_or("UTF-8 path")?)]);
    h.run_steps(3);
    act(&mut h, Action::SeedWords);
    h.state_mut()
        .queue(Sent::Engine(Command::ShowSpace(Room::Words)));
    h.run_steps(3);
    right_click(&mut h, "Details for lintel");
    h.get_by_label("Show in book").click();
    h.run_steps(30);
    assert_eq!(h.state().route(), Route::Reader);
    assert!(
        !h.state().find().is_open(),
        "legacy rows do not open search"
    );
    assert!(h.query_by_label("Go back to vocabs").is_none());
    h.hover_at(egui::pos2(200.0, 20.0));
    h.run_steps(5);
    h.get_by_label("Back").click();
    h.run_steps(30);
    assert_eq!(h.state().route(), Route::Space);
    assert_eq!(h.state().session().room(), Room::Words);
    assert!(h.query_by_label("Details for lintel").is_some());
    Ok(())
}

#[test]
fn select_all_targets_only_visible_rows() {
    let mut h = words();
    merged(&mut h);
    h.run();
    right_click(&mut h, "Details for gaunt");
    h.get_by_label("Select all visible").click();
    h.run();
    h.get_by_label("Delete selected…").click();
    h.run();
    confirm_delete(&mut h);
    let lib = h.state().session().library_model();
    assert!(lib.words().count() < 8);
    assert!(
        lib.words().any(|w| w.lemma == "reverie"),
        "offscreen item stays"
    );
}

#[test]
fn ai_dictionary_deletion_requires_opt_in() {
    use mareader_dict::{Dictionaries, Query, Saved};
    use std::sync::Arc;
    for opt_in in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut dict = Dictionaries::default();
        dict.attach(dir.path().to_owned(), Arc::new(|| {})).unwrap();
        dict.set_inline(true);
        let entry = Saved {
            word: "gaunt".into(),
            pos: "adjective".into(),
            lang: "en".into(),
            meaning: "thin".into(),
            ..Saved::default()
        };
        dict.ask(Query::Remember {
            saved: vec![entry],
            replace: false,
        });
        assert!(dict.poll().1.iter().all(|r| r.failed.is_none()));
        let path = dir.path().to_str().unwrap();
        let mut h = reader(&[
            ("books", "3"),
            ("words", "demo"),
            ("space", "words"),
            ("dictionaries", path),
        ]);
        merged(&mut h);
        h.run();
        right_click(&mut h, "Details for gaunt");
        h.get_by_label("Delete…").click();
        h.run();
        if opt_in {
            h.query_all_by_label("Also delete from AI dictionary")
                .last()
                .unwrap()
                .click();
            h.run();
        }
        confirm_delete(&mut h);
        h.run_steps(20);
        dict.ask(Query::Remembered {
            words: vec!["gaunt".into()],
            lang: "en".into(),
        });
        let found = dict.poll().1.into_iter().next().unwrap();
        assert_eq!(!found.saved.is_empty(), !opt_in);
    }
}

#[test]
fn vocab_cards_tile_automatically_without_a_column_stepper() {
    let mut h = words();
    merged(&mut h);
    h.run_steps(5);
    h.query_all_by_label("Cards").last().unwrap().click();
    h.run_steps(5);
    let card = h.get_by_label("Details for gaunt").rect();
    assert!(
        card.width() > 180.0,
        "cards size themselves to the available width"
    );
}

#[test]
fn masonry_keeps_the_same_horizontal_gutter_at_every_width() {
    for width in [540.0, 800.0, 1100.0, 1500.0] {
        let mut h = words();
        h.set_size(egui::vec2(width, 1200.0));
        h.state_mut().set_option("space_view", "cards").ok();
        h.run_steps(25);

        let mut rects: Vec<_> = [
            "lintel",
            "gaunt",
            "ponder",
            "arcane",
            "brusquely",
            "tenuous",
            "forage",
            "reverie",
        ]
        .iter()
        .filter_map(|word| {
            h.query_all_by_label(&format!("Details for {word}"))
                .next()
                .map(|node| node.rect())
        })
        .collect();
        assert!(
            rects.len() >= 4,
            "fixture cards were not all accessible at {width}"
        );
        rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
        let mut columns: Vec<(f32, f32)> = Vec::new();
        for rect in rects {
            if let Some((left, right)) = columns.last_mut()
                && (rect.left() - *left).abs() < 1.0
            {
                *right = (*right).max(rect.right());
            } else {
                columns.push((rect.left(), rect.right()));
            }
        }
        if width >= 800.0 {
            assert!(columns.len() > 1, "expected multiple columns at {width}");
        }
        for pair in columns.windows(2) {
            let gap = pair[1].0 - pair[0].1;
            assert!(
                (11.0..=13.0).contains(&gap),
                "at width {width}, adjacent masonry columns have gap {gap}: {columns:?}"
            );
        }
    }
}
