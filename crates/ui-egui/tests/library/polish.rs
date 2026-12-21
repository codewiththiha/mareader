//! Round 2 polish: shared edges, exact toolbar width, hand cursors, cover
//! click-to-replace, readable disabled buttons, and lookup attention flow.

use egui::CursorIcon;
use egui::Id;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_engine::library::{Action, CatalogCandidate, CatalogQuery};

use super::*;
use crate::common::shown;

/// Opens the editor over the raven; the tempdir must outlive the test.
fn open_editor(h: &mut Harness<'static, MareaderApp>) -> (tempfile::TempDir, BookId) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    act(h, read_in(root));
    let book = library(h).book_at(&path).unwrap();
    act(h, Action::AskMetaEdit(book));
    shown(h, "Edit Metadata");
    (dir, book)
}

/// The cursor after hovering the node `label`.
fn hover_cursor(h: &mut Harness<'static, MareaderApp>, label: &str) -> CursorIcon {
    h.get_by_label(label).scroll_to_me();
    h.run();
    h.get_by_label(label).hover();
    h.run();
    h.get_by_label(label).hover();
    h.run();
    h.output().platform_output.cursor_icon
}

#[test]
fn editor_rows_and_toolbar_share_the_exact_same_edges() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    let input = |label: &str| h.get_by_role_and_label(Role::TextInput, label).rect();
    let subjects = input("Subjects value");
    let tags = input("Tags value");
    let series = input("Series value");
    let index = input("Series Index value");
    let language = input("Language value");
    let identifier = input("Identifier value");
    // Full rows share the grid's outer edges on both sides.
    for row in [&subjects, &tags] {
        assert!((row.left() - series.left()).abs() < 0.6, "left edge drift");
        assert!(
            (row.right() - index.right()).abs() < 0.6,
            "right edge drift"
        );
        assert!((row.left() - language.left()).abs() < 0.6);
        assert!((row.right() - identifier.right()).abs() < 0.6);
    }
    let cover = h.get_by_label("Replace cover image").rect();
    let replace = h.get_by_label("Replace").rect();
    let lock = h.get_by_label("Lock Cover").rect();
    assert!(
        (replace.left() - cover.left()).abs() < 0.6,
        "toolbar overhangs left"
    );
    assert!(
        (lock.right() - cover.right()).abs() < 0.6,
        "toolbar overhangs right"
    );
    assert!(
        (replace.right() - lock.left()).abs() > 20.0,
        "controls merged"
    );
}

#[test]
fn every_action_shows_a_hand_cursor_never_an_ibeam() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    // One lock stands, so Unlock All has something to unlock.
    h.get_by_label("Lock Title").click();
    h.run();
    for label in [
        "Replace cover image",
        "Replace",
        "Remove cover",
        "Lock Cover",
        "Auto-Retrieve",
        "Unlock All",
        "Lock All",
        "Save",
        "Cancel",
        "Reset",
        "Unlock Title",
        "Close sheet",
    ] {
        assert_eq!(
            hover_cursor(&mut h, label),
            CursorIcon::PointingHand,
            "{label} must show a hand cursor"
        );
    }
    let search = h.get_by_role_and_label(Role::Button, "Search");
    search.hover();
    h.run();
    assert_eq!(
        h.output().platform_output.cursor_icon,
        CursorIcon::PointingHand
    );
}

#[test]
fn details_actions_show_hand_cursors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();
    act(&mut h, Action::SeedCatalog);
    act(&mut h, Action::AskBookDetails(book));
    shown(&mut h, "Book Details");
    for label in [
        "Delete Statistics",
        "Edit details",
        "Back up",
        "Delete book",
        "Book menu",
        "Close sheet",
    ] {
        assert_eq!(
            hover_cursor(&mut h, label),
            CursorIcon::PointingHand,
            "{label} must show a hand cursor"
        );
    }
}

#[test]
fn clicking_the_cover_opens_the_cover_picker_not_a_close() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    h.get_by_label("Replace cover image").click();
    h.run();
    shown(&mut h, "Edit Metadata");
}

#[test]
fn a_disabled_unlock_all_stays_legible() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    let unlock = h.get_by_label("Unlock All");
    assert!(unlock.accesskit_node().is_disabled());
    let rect = unlock.rect();
    let image = h.render().unwrap();
    let scale = image.width() as f32 / 900.0;
    let x0 = (rect.left() * scale) as u32;
    let x1 = (rect.right() * scale) as u32;
    let y0 = (rect.top() * scale) as u32;
    let y1 = (rect.bottom() * scale) as u32;
    let mut darkest = 1.0f64;
    let mut lightest = 0.0f64;
    for x in x0..x1.max(x0 + 1) {
        for y in y0..y1.max(y0 + 1) {
            let l = f64::from(crate::common::luma(&image, x, y)) / 255.0;
            darkest = darkest.min(l);
            lightest = lightest.max(l);
        }
    }
    let contrast = (lightest + 0.05) / (darkest + 0.05);
    assert!(
        contrast >= 3.0,
        "disabled Unlock All unreadable: contrast {contrast:.2}"
    );
}

#[test]
fn fresh_lookup_results_raise_a_toast_and_a_review_header() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let found = library(&h).book(book).unwrap();
    let meta = found.catalog_metadata();
    let query = CatalogQuery {
        title: found.title.value.clone(),
        author: found.author.value.clone().unwrap_or_default(),
        isbn: meta.isbn.clone().unwrap_or_default(),
        language: meta.language.clone().unwrap_or_default(),
    };
    let candidates = vec![CatalogCandidate {
        provider: "Open Library".into(),
        confidence: 92,
        title: format!("{} (catalog edition)", found.title.value),
        author: found.author.value.clone(),
        metadata: Default::default(),
    }];
    h.state_mut().seed_library_lookup(book, query, candidates);
    h.run_steps(10);
    assert!(
        h.query_by_label("Found 1 catalog match — review to merge")
            .is_some(),
        "the completion toast must appear"
    );
    assert!(
        h.query_by_label("Retrieved from the catalog — 1 to review")
            .is_some(),
        "the review header must appear"
    );
}

#[test]
fn catalog_cards_span_the_panel_with_a_real_merge_button() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let found = library(&h).book(book).unwrap();
    let meta = found.catalog_metadata();
    let query = CatalogQuery {
        title: found.title.value.clone(),
        author: found.author.value.clone().unwrap_or_default(),
        isbn: meta.isbn.clone().unwrap_or_default(),
        language: meta.language.clone().unwrap_or_default(),
    };
    let candidates = vec![
        CatalogCandidate {
            provider: "Open Library".into(),
            confidence: 92,
            title: format!("{} (catalog edition)", found.title.value),
            author: found.author.value.clone(),
            metadata: Default::default(),
        },
        CatalogCandidate {
            provider: "Open Library".into(),
            confidence: 61,
            title: "The Long Patrol Ledger of the Coastal Watch (annotated)".to_string(),
            author: found.author.value.clone(),
            metadata: Default::default(),
        },
    ];
    h.state_mut().seed_library_lookup(book, query, candidates);
    h.run_steps(10);
    let head = h
        .get_by_label("Retrieved from the catalog — 2 to review")
        .rect();
    let hi = h.get_by_label("92% match").rect();
    let mid = h.get_by_label("61% match").rect();
    assert!(
        (hi.left() - mid.left()).abs() < 0.6,
        "card left edges drift: {} vs {}",
        hi.left(),
        mid.left()
    );
    let merges: Vec<_> = h
        .query_all_by_label("Merge into draft")
        .map(|n| n.rect())
        .collect();
    assert_eq!(merges.len(), 2, "one merge button per card");
    assert!(
        (merges[0].right() - merges[1].right()).abs() < 0.6,
        "card right edges drift: {:?} vs {:?} (hi {:?} mid {:?} head {:?})",
        merges[0],
        merges[1],
        hi,
        mid,
        head
    );
    assert!(
        (merges[0].right() + 11.0 - head.right()).abs() < 1.0,
        "merge button must pin to the card's right inner edge: {:?} vs {:?}",
        merges[0],
        head
    );
    let first = h.query_all_by_label("Merge into draft").next().unwrap();
    assert!(
        !first.accesskit_node().is_disabled(),
        "merge button must be enabled"
    );
    for _ in 0..2 {
        h.query_all_by_label("Merge into draft")
            .next()
            .unwrap()
            .hover();
        h.run();
    }
    assert_eq!(
        h.output().platform_output.cursor_icon,
        CursorIcon::PointingHand,
        "Merge into draft must show a hand cursor"
    );
}

#[test]
fn auto_retrieve_failure_shows_a_banner_and_a_toast() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    h.get_by_label("Auto-Retrieve").click();
    h.run_steps(10);
    assert!(
        h.query_by_label("Catalog lookup failed — tap to review")
            .is_some(),
        "the failure toast must appear"
    );
    assert!(
        h.query_by_label("Check Title, Author, or ISBN and try again.")
            .is_some(),
        "the recovery note must appear in the banner"
    );
    // The click scrolled the modal to the results area.
    let note = h
        .get_by_label("Check Title, Author, or ISBN and try again.")
        .rect();
    let title = h.get_by_label("Edit Metadata").rect();
    let save = h.get_by_label("Save").rect();
    assert!(
        note.top() > title.bottom() && note.bottom() < save.top(),
        "the failure banner must be scrolled into view: {note:?} {title:?} {save:?}"
    );
}

#[test]
fn the_failure_toast_jumps_back_to_the_banner() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    h.get_by_label("Auto-Retrieve").click();
    h.run_steps(10);
    let title = h.get_by_label("Edit Metadata").rect();
    let save = h.get_by_label("Save").rect();
    // Wheel the banner below the fold; try both signs, egui's flip by build.
    h.hover_at(egui::pos2(450.0, 350.0));
    for delta in [600.0_f32, -1200.0] {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(20);
        let note = h
            .get_by_label("Check Title, Author, or ISBN and try again.")
            .rect();
        if !(note.top() > title.bottom() && note.bottom() < save.top()) {
            break;
        }
    }
    let note = h
        .get_by_label("Check Title, Author, or ISBN and try again.")
        .rect();
    assert!(
        !(note.top() > title.bottom() && note.bottom() < save.top()),
        "the banner must start scrolled out of view: {note:?} {title:?} {save:?}"
    );
    h.get_by_label("Catalog lookup failed — tap to review")
        .click();
    h.run_steps(40);
    assert!(
        h.query_by_label("Catalog lookup failed — tap to review")
            .is_none(),
        "tapping the toast must dismiss it"
    );
    let note = h
        .get_by_label("Check Title, Author, or ISBN and try again.")
        .rect();
    assert!(
        note.top() > h.get_by_label("Edit Metadata").rect().bottom() && note.bottom() < save.top(),
        "tapping the failure toast must jump back: {note:?} {save:?}"
    );
}

#[test]
fn the_auto_retrieve_button_waits_visibly() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let found = library(&h).book(book).unwrap();
    let meta = found.catalog_metadata();
    let query = CatalogQuery {
        title: found.title.value.clone(),
        author: found.author.value.clone().unwrap_or_default(),
        isbn: meta.isbn.clone().unwrap_or_default(),
        language: meta.language.clone().unwrap_or_default(),
    };
    h.state_mut().seed_library_lookup_searching(book, query);
    h.run_steps(2);
    assert!(
        h.query_by_label("Searching Open Library…").is_some(),
        "the searching row must name the source"
    );
    let wait = h.get_by_label("Searching…");
    assert!(
        wait.accesskit_node().is_disabled(),
        "the searching button must not accept another submit"
    );
}

#[test]
fn toasts_never_sit_on_the_modal_buttons() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let found = library(&h).book(book).unwrap();
    let meta = found.catalog_metadata();
    let query = CatalogQuery {
        title: found.title.value.clone(),
        author: found.author.value.clone().unwrap_or_default(),
        isbn: meta.isbn.clone().unwrap_or_default(),
        language: meta.language.clone().unwrap_or_default(),
    };
    let candidates = vec![CatalogCandidate {
        provider: "Open Library".into(),
        confidence: 92,
        title: format!("{} (catalog edition)", found.title.value),
        author: found.author.value.clone(),
        metadata: Default::default(),
    }];
    h.state_mut().seed_library_lookup(book, query, candidates);
    h.run_steps(10);
    let toast = h
        .get_by_label("Found 1 catalog match — review to merge")
        .rect();
    for label in ["Save", "Cancel", "Reset", "Close sheet"] {
        let other = h.get_by_label(label).rect();
        assert!(
            !toast.intersects(other),
            "the toast must never overlap {label}"
        );
    }
}

#[test]
fn zero_results_show_a_soft_banner_and_a_warning_toast() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let found = library(&h).book(book).unwrap();
    let meta = found.catalog_metadata();
    let query = CatalogQuery {
        title: found.title.value.clone(),
        author: found.author.value.clone().unwrap_or_default(),
        isbn: meta.isbn.clone().unwrap_or_default(),
        language: meta.language.clone().unwrap_or_default(),
    };
    h.state_mut().seed_library_lookup(book, query, Vec::new());
    h.run_steps(10);
    assert!(
        h.query_by_label("No catalog matches — tap to review")
            .is_some(),
        "the warning toast must appear"
    );
    assert!(
        h.query_by_label("Try a different title or ISBN.").is_some(),
        "the recovery note must appear in the banner"
    );
    let note = h.get_by_label("Try a different title or ISBN.").rect();
    let title = h.get_by_label("Edit Metadata").rect();
    let save = h.get_by_label("Save").rect();
    assert!(
        note.top() > title.bottom() && note.bottom() < save.top(),
        "the empty banner must be scrolled into view: {note:?} {title:?} {save:?}"
    );
}

/// A candidate identical to the raven's draft: nothing to merge.
fn exact_candidate(h: &Harness<'static, MareaderApp>, book: BookId) -> CatalogCandidate {
    let found = library(h).book(book).unwrap();
    CatalogCandidate {
        provider: "Open Library".into(),
        confidence: 100,
        title: found.title.value.clone(),
        author: found.author.value.clone(),
        metadata: Default::default(),
    }
}

#[test]
fn an_exact_match_shows_applied_not_a_dead_merge() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let query = CatalogQuery {
        title: "The Raven".into(),
        author: "Edgar Allan Poe".into(),
        isbn: String::new(),
        language: String::new(),
    };
    let candidate = exact_candidate(&h, book);
    h.state_mut()
        .seed_library_lookup(book, query, vec![candidate]);
    h.run();
    assert_eq!(
        h.query_all_by_label("Merge into draft").count(),
        0,
        "an applied match must not show a dead merge button"
    );
    assert!(
        h.query_by_label("✓ Already applied").is_some(),
        "the applied badge must appear on the card"
    );
    assert!(
        h.query_by_label("✓ Metadata is already up to date")
            .is_some(),
        "the calm banner must head the results"
    );
    assert!(
        h.query_by_label("Matches Open Library catalog record.")
            .is_some(),
        "the banner must name the catalog record it matches"
    );
}

#[test]
fn a_partly_new_candidate_counts_one_to_review() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let query = CatalogQuery {
        title: "The Raven".into(),
        author: "Edgar Allan Poe".into(),
        isbn: String::new(),
        language: String::new(),
    };
    let applied = exact_candidate(&h, book);
    let mut update = applied.clone();
    update.title = "The Raven (catalog edition)".into();
    h.state_mut()
        .seed_library_lookup(book, query, vec![applied, update]);
    h.run();
    assert_eq!(
        h.query_all_by_label("Merge into draft").count(),
        1,
        "only the actionable candidate gets a merge button"
    );
    assert!(
        h.query_by_label("Retrieved from the catalog — 1 to review")
            .is_some(),
        "the header must count the one actionable candidate"
    );
    assert!(
        h.query_by_label("✓ Already applied").is_some(),
        "the identical candidate still shows its applied badge"
    );
    assert!(
        h.query_by_label("Updates: Title").is_some(),
        "the actionable card lists what a merge would write"
    );
}

#[test]
fn a_locked_only_candidate_needs_an_unlock_not_a_dead_button() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    h.get_by_label("Lock Title").click();
    h.run();
    let query = CatalogQuery {
        title: "The Raven".into(),
        author: "Edgar Allan Poe".into(),
        isbn: String::new(),
        language: String::new(),
    };
    let mut candidate = exact_candidate(&h, book);
    candidate.title = "The Raven (catalog edition)".into();
    h.state_mut()
        .seed_library_lookup(book, query, vec![candidate]);
    h.run();
    assert_eq!(
        h.query_all_by_label("Merge into draft").count(),
        0,
        "a locked-only candidate must not show a dead merge button"
    );
    assert!(
        !h.query_all_by_label("Locked — unlock fields to merge")
            .is_empty(),
        "the locked badge must explain the block"
    );
    assert!(
        h.query_by_label("✓ Metadata is already up to date")
            .is_none(),
        "locked differences are not an up-to-date state"
    );
}

#[test]
fn a_re_search_re_fires_toast_and_glow() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let query = CatalogQuery {
        title: "The Raven".into(),
        author: "Edgar Allan Poe".into(),
        isbn: String::new(),
        language: String::new(),
    };
    let tile = |title: &str| CatalogCandidate {
        provider: "Open Library".into(),
        confidence: 92,
        title: title.into(),
        author: Some("Edgar Allan Poe".into()),
        metadata: Default::default(),
    };
    h.state_mut()
        .seed_library_lookup(book, query.clone(), vec![tile("The Raven"), tile("Lenore")]);
    h.run();
    assert_eq!(
        h.query_all_by_label("Found 2 catalog matches — review to merge")
            .count(),
        1
    );
    let glow = Id::unique(("meta-edit", book)).with("glow");
    let first = h.ctx.data(|d| d.get_temp::<f64>(glow));
    assert!(first.is_some(), "the completion must stamp the glow");
    h.state_mut()
        .seed_library_lookup_searching(book, query.clone());
    h.run();
    h.state_mut()
        .seed_library_lookup(book, query, vec![tile("The Raven")]);
    h.run();
    assert_eq!(
        h.query_all_by_label("Found 1 catalog match — review to merge")
            .count(),
        1,
        "the same-query re-retrieval must raise its own toast"
    );
    let again = h.ctx.data(|d| d.get_temp::<f64>(glow));
    assert!(
        again > first,
        "the same-query re-retrieval must re-stamp the glow"
    );
}
