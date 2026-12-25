//! The Online Library sheet: a short view must not shrink the card for good.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::opds::{ACQ_REL, Action as OpdsAction, Facet, Feed, Link, Publication};
use mareader_settings::Catalog;

use super::*;

/// Two saved catalogs, checked, as the sheet lists them.
fn seed_catalogs(h: &mut Harness<'static, MareaderApp>) {
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![
        Catalog {
            id: "one".to_owned(),
            name: "Project Gutenberg".to_owned(),
            url: "https://example.org/opds".to_owned(),
            ..Catalog::default()
        },
        Catalog {
            id: "two".to_owned(),
            name: "Calibre Server".to_owned(),
            url: "https://calibre.example/opds".to_owned(),
            ..Catalog::default()
        },
    ];
    app.set_settings(settings);
    app.seed_opds_checked("one");
    app.seed_opds_checked("two");
}

#[test]
fn returning_from_the_form_restores_the_list_height() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    seed_catalogs(&mut h);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    let tall_top = h.get_by_label("Online Library").rect().center().y;
    h.get_by_label("+ Add Catalog").click();
    h.run_steps(24);
    let short_top = h.get_by_label("Add Catalog").rect().center().y;
    assert!(
        short_top > tall_top + 100.0,
        "{tall_top} -> {short_top}: the form card is shorter"
    );
    h.get_by_label("Close sheet").click();
    h.run_steps(24);
    let back_top = h.get_by_label("Online Library").rect().center().y;
    assert!(
        (back_top - tall_top).abs() < 40.0,
        "{tall_top} -> {back_top}: the list height is restored"
    );
}

use crate::common::click_at;

/// The sheet open over two seeded catalogs.
fn open_sheet() -> Harness<'static, MareaderApp> {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    seed_catalogs(&mut h);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    h
}

#[test]
fn the_switch_asks_instead_of_browsing() {
    let mut h = open_sheet();
    // The switch is rightmost; its text label shares the name.
    let spots: Vec<_> = h
        .get_all_by_label("Auto-download")
        .map(|node| node.rect())
        .collect();
    let switch = spots
        .into_iter()
        .max_by(|a, b| a.min.x.total_cmp(&b.min.x))
        .expect("a switch on the card");
    click_at(&mut h, switch.center());
    h.run_steps(8);
    h.get_by_label("Enable");
}

#[test]
fn the_menu_opens_instead_of_browsing() {
    let mut h = open_sheet();
    h.get_all_by_label("Catalog options")
        .next()
        .unwrap()
        .click();
    h.run_steps(8);
    h.get_by_label("Edit");
    h.get_by_label("Remove");
}

/// The menu's Edit row opens the form; the click that lands on
/// it must not also count as a card click that browses.
#[test]
fn editing_from_the_card_menu_opens_the_form() {
    let mut h = open_sheet();
    h.get_all_by_label("Catalog options")
        .next()
        .unwrap()
        .click();
    h.run_steps(8);
    h.get_by_label("Edit").click();
    h.run_steps(12);
    form_field(&h, "Catalog name");
    h.get_by_label("Save");
}

#[test]
fn the_card_body_still_browses() {
    let mut h = open_sheet();
    h.run_steps(12);
    let name = h
        .get_all_by_label("Project Gutenberg")
        .map(|node| node.rect())
        .min_by(|a, b| a.height().total_cmp(&b.height()))
        .expect("the name");
    click_at(&mut h, name.center());
    h.run_steps(12);
    assert!(
        h.query_by_label("Online Library").is_none(),
        "the sheet closes into the catalog"
    );
}

#[test]
fn catalog_card_hover_keeps_one_hand_and_animates() {
    let mut h = open_sheet();
    h.run_steps(60);
    let card = card_rect(&h, "Project Gutenberg");
    let other = card_rect(&h, "Calibre Server");
    let on_card = |rect: &egui::Rect| card.contains_rect(*rect);
    let title = h
        .get_all_by_label("Project Gutenberg")
        .map(|node| node.rect())
        .filter(|rect| on_card(rect))
        .min_by(|a, b| a.height().total_cmp(&b.height()))
        .expect("the title");
    let url = h.get_by_label("https://example.org/opds").rect();
    let rows: Vec<_> = h
        .get_all_by_label("Auto-download")
        .map(|node| node.rect())
        .filter(|rect| on_card(rect))
        .collect();
    let caption = *rows
        .iter()
        .min_by(|a, b| a.min.x.total_cmp(&b.min.x))
        .expect("the caption");
    let switch = *rows
        .iter()
        .max_by(|a, b| a.min.x.total_cmp(&b.min.x))
        .expect("the switch");
    let kebab = h
        .get_all_by_label("Catalog options")
        .map(|node| node.rect())
        .find(|rect| on_card(rect))
        .expect("the menu button");
    let divider = egui::pos2(card.left() + 24.0, (url.bottom() + caption.top()) / 2.0);
    let spots = [
        ("title", title.center()),
        ("address", url.center()),
        ("divider", divider),
        ("menu", kebab.center()),
        ("caption", caption.center()),
        ("switch", switch.center()),
        (
            "empty card",
            egui::pos2(card.left() + 8.0, card.bottom() - 8.0),
        ),
    ];
    h.hover_at(egui::pos2(4.0, 4.0));
    h.run_steps(30);
    h.hover_at(title.center());
    h.run_steps(1);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::PointingHand,
        "the title keeps the card hand"
    );
    let delay = h
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|view| view.repaint_delay);
    assert!(
        delay.is_some_and(|wait| wait != std::time::Duration::MAX),
        "the hover fade schedules its next frame: {delay:?}"
    );
    h.run_steps(2);
    let tokens = mareader_ui_egui::theme::Tokens::get(&h.ctx);
    let mid_fade = card_fill(&h, card).expect("the card fill");
    assert!(
        mid_fade != tokens.card && mid_fade != tokens.card.lerp_to_gamma(tokens.hover, 0.6),
        "the third hover frame is mid-fade: {mid_fade:?}"
    );
    for (what, at) in spots {
        h.hover_at(at);
        h.run_steps(1);
        assert_eq!(
            h.output().platform_output.cursor_icon,
            egui::CursorIcon::PointingHand,
            "the {what} keeps the card hand"
        );
    }
    for _ in 0..3 {
        for (what, at) in [("first card", card.center()), ("next card", other.center())] {
            h.hover_at(at);
            h.run_steps(1);
            assert_eq!(
                h.output().platform_output.cursor_icon,
                egui::CursorIcon::PointingHand,
                "rapid sweeps keep the hand on the {what}"
            );
        }
    }
}

#[test]
fn an_open_catalog_menu_stills_card_hover() {
    let mut h = open_sheet();
    h.get_all_by_label("Catalog options")
        .next()
        .expect("a catalog menu")
        .click();
    h.run_steps(30);
    let card = card_rect(&h, "Project Gutenberg");
    h.hover_at(egui::pos2(card.left() + 10.0, card.bottom() - 10.0));
    h.run_steps(30);
    assert_ne!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::PointingHand,
        "an open menu leaves the card beneath it at rest"
    );
}

#[test]
fn switching_views_morphs_the_height() {
    let mut h = open_sheet();
    let tall_top = h.get_by_label("Online Library").rect().center().y;
    h.get_by_label("+ Add Catalog").click();
    let mut mid_top = tall_top;
    for _ in 0..40 {
        h.run_steps(1);
        if let Some(form) = h.query_by_label("Add Catalog") {
            mid_top = form.rect().center().y;
            if mid_top > tall_top + 20.0 {
                break;
            }
        }
    }
    h.run_steps(30);
    let short_top = h.get_by_label("Add Catalog").rect().center().y;
    assert!(
        mid_top > tall_top + 20.0 && mid_top < short_top - 20.0,
        "{tall_top} -> {mid_top} -> {short_top}: shrinking passes through the middle"
    );
    h.get_by_label("Close sheet").click();
    let mut growing_top = short_top;
    for _ in 0..40 {
        h.run_steps(1);
        if let Some(list) = h.query_by_label("Online Library") {
            growing_top = list.rect().center().y;
            if growing_top < short_top - 20.0 {
                break;
            }
        }
    }
    h.run_steps(30);
    let back_top = h.get_by_label("Online Library").rect().center().y;
    assert!(
        growing_top < short_top - 20.0 && growing_top > tall_top + 20.0,
        "{short_top} -> {growing_top} -> {back_top}: growing passes through the middle"
    );
    assert!(
        (back_top - tall_top).abs() < 40.0,
        "{tall_top} -> {back_top}: settles back at the tall height"
    );
}

/// Steps until `label` stops moving, counting only once it has moved.
fn settle_steps(h: &mut Harness<'static, MareaderApp>, label: &str) -> usize {
    let mut last: Option<f32> = None;
    let mut moved = false;
    let mut still = 0;
    for step in 1..=60 {
        h.run_steps(1);
        let Some(node) = h.query_by_label(label) else {
            continue;
        };
        let y = node.rect().center().y;
        if let Some(prev) = last {
            if (y - prev).abs() >= 0.5 {
                moved = true;
                still = 0;
            } else if moved {
                still += 1;
                if still >= 2 {
                    return step;
                }
            }
        }
        last = Some(y);
    }
    61
}

#[test]
fn both_morph_directions_settle_evenly() {
    let mut h = open_sheet();
    h.get_by_label("+ Add Catalog").click();
    let shrink = settle_steps(&mut h, "Add Catalog");
    h.get_by_label("Close sheet").click();
    let grow = settle_steps(&mut h, "Online Library");
    assert!(
        shrink <= 26 && grow <= 28,
        "even both ways: shrink {shrink}, grow {grow}"
    );
    assert!(
        (shrink as i32 - grow as i32).abs() <= 8,
        "balanced: shrink {shrink}, grow {grow}"
    );
}

/// Back from the remove ask, the sheet regrows in one glide, not
/// pulses: the target must not restart the ease mid-flight.
#[test]
fn growing_back_from_remove_settles_without_pulses() {
    let mut h = open_sheet();
    h.get_all_by_label("Catalog options")
        .next()
        .unwrap()
        .click();
    h.run_steps(8);
    h.get_by_label("Remove").click();
    h.run_steps(4);
    let shrink = settle_steps(&mut h, "Remove catalog");
    h.get_by_label("Cancel").click();
    let mut ys: Vec<f32> = Vec::new();
    let mut still = 0;
    for _ in 0..80 {
        h.run_steps(1);
        let Some(node) = h.query_by_label("Online Library") else {
            continue;
        };
        let y = node.rect().center().y;
        let moved = ys.last().is_some_and(|prev| (y - prev).abs() >= 0.5);
        ys.push(y);
        if moved {
            still = 0;
        } else if ys.len() > 3 {
            still += 1;
            if still >= 2 {
                break;
            }
        }
    }
    let grow = ys.len();
    let speeds: Vec<f32> = ys
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .collect();
    let top = speeds.iter().copied().fold(0.0f32, f32::max);
    let total = speeds.iter().sum::<f32>();
    let mut ran = 0.0;
    let mut peak = 0.0f32;
    let mut pulses = 0;
    for (i, speed) in speeds.iter().enumerate() {
        if ran > total * 0.25
            && ran < total * 0.8
            && peak > 1.0
            && *speed < peak * 0.3
            && speeds[i + 1..].iter().any(|later| *later > peak * 0.5)
        {
            pulses += 1;
        }
        peak = peak.max(*speed);
        ran += speed;
    }
    assert!(
        grow <= shrink + 6,
        "grow {grow} steps vs shrink {shrink}: pulses {pulses}, top {top:.1}"
    );
    let trace: Vec<String> = speeds.iter().map(|speed| format!("{speed:.0}")).collect();
    assert_eq!(
        pulses,
        0,
        "ease restarts mid-grow: top speed {top:.1}, speeds {}",
        trace.join(",")
    );
}

/// Picking Edit ends the card menu at the transform: back on the
/// list, no frame may draw its rows again, not even as an exit.
#[test]
fn the_card_menu_never_reappears_on_return() {
    let mut h = open_sheet();
    h.get_all_by_label("Catalog options")
        .next()
        .unwrap()
        .click();
    h.run_steps(8);
    h.get_by_label("Edit").click();
    h.run_steps(30);
    h.get_by_label("Close sheet").click();
    for step in 0..20 {
        h.run_steps(1);
        assert!(
            h.query_by_label("Remove").is_none(),
            "the card menu resurrects {step} steps after returning"
        );
    }
}

#[test]
fn entering_a_query_searches_the_open_catalog() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog.clone()];
    app.set_settings(settings);
    app.seed_opds_feed(
        &catalog,
        "https://example.org/opds",
        Feed {
            title: "Project Gutenberg".to_owned(),
            links: vec![Link {
                href: "https://example.org/opds/search{?query}".to_owned(),
                rels: vec!["search".to_owned()],
                kind: "application/atom+xml".to_owned(),
                title: String::new(),
                templated: true,
            }],
            ..Feed::default()
        },
    );
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(16);
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    assert!(
        h.get_by_label("Search in OPDS Catalog").is_focused(),
        "the field takes the click"
    );
    h.get_by_label("Search in OPDS Catalog").type_text("dune");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(6);
    assert_eq!(
        h.state().session().opds_url(),
        Some("https://example.org/opds/search?query=dune"),
        "Enter searches the catalog"
    );
}

/// Facets narrow the shelf from dropdowns: picking a language opens
/// that facet link's feed address.
#[test]
fn facet_dropdowns_narrow_the_shelf() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Open Library".to_owned(),
        url: "https://openlibrary.org/opds/".to_owned(),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog.clone()];
    app.set_settings(settings);
    let facet_link = |title: &str, href: &str| Link {
        href: href.to_owned(),
        rels: vec!["collection".to_owned()],
        kind: "application/opds+json".to_owned(),
        title: title.to_owned(),
        templated: false,
    };
    let feed = Feed {
        title: "Fantasy".to_owned(),
        facets: vec![Facet {
            title: "Language".to_owned(),
            active: Some(0),
            links: vec![
                facet_link(
                    "All",
                    "https://openlibrary.org/opds/search?category=fantasy",
                ),
                facet_link(
                    "English",
                    "https://openlibrary.org/opds/search?category=fantasy&language=en",
                ),
            ],
        }],
        ..Feed::default()
    };
    app.seed_opds_feed(&catalog, "https://openlibrary.org/opds/", feed);
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(16);
    h.get_by_role(egui::accesskit::Role::ComboBox).click();
    h.run_steps(3);
    h.get_by_label("English").click();
    h.run_steps(8);
    assert_eq!(
        h.state().session().opds_url(),
        Some("https://openlibrary.org/opds/search?category=fantasy&language=en")
    );
}

/// A facet dropdown folds on a second press of its own trigger, and
/// opening a sibling folds it: one list at a time.
#[test]
fn facet_dropdowns_fold_and_replace_each_other() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Open Library".to_owned(),
        url: "https://openlibrary.org/opds/".to_owned(),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog.clone()];
    app.set_settings(settings);
    let facet_link = |title: &str, href: &str| Link {
        href: href.to_owned(),
        rels: vec!["collection".to_owned()],
        kind: "application/opds+json".to_owned(),
        title: title.to_owned(),
        templated: false,
    };
    let base = "https://openlibrary.org/opds/search?category=fantasy";
    let feed = Feed {
        title: "Fantasy".to_owned(),
        facets: vec![
            Facet {
                title: "Language".to_owned(),
                active: Some(0),
                links: vec![
                    facet_link("All", base),
                    facet_link("English", &format!("{base}&language=en")),
                ],
            },
            Facet {
                title: "Format".to_owned(),
                active: Some(0),
                links: vec![
                    facet_link("All", base),
                    facet_link("Books", &format!("{base}&media_type=ebook")),
                ],
            },
        ],
        ..Feed::default()
    };
    app.seed_opds_feed(&catalog, "https://openlibrary.org/opds/", feed);
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(16);
    let combo = egui::accesskit::Role::ComboBox;
    h.get_all_by_role(combo)
        .next()
        .expect("the language list")
        .click();
    h.run_steps(3);
    assert!(h.query_by_label("English").is_some(), "language list open");
    h.get_all_by_role(combo)
        .next()
        .expect("the language list")
        .click();
    h.run_steps(4);
    assert!(
        h.query_by_label("English").is_none(),
        "second press folds it"
    );
    h.get_all_by_role(combo)
        .next()
        .expect("the language list")
        .click();
    h.run_steps(3);
    h.get_all_by_role(combo)
        .nth(1)
        .expect("the format list")
        .click();
    h.run_steps(4);
    assert!(
        h.query_by_label("English").is_none(),
        "the sibling folds the language list"
    );
    assert!(h.query_by_label("Books").is_some(), "format list open");
}

#[test]
fn searching_from_a_shelf_uses_the_catalogs_search_link() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog.clone()];
    app.set_settings(settings);
    // The root feed carries the search link; the shelf feed does not.
    app.seed_opds_feed(
        &catalog,
        "https://example.org/opds",
        Feed {
            title: "Project Gutenberg".to_owned(),
            links: vec![Link {
                href: "https://example.org/opds/search{?query}".to_owned(),
                rels: vec!["search".to_owned()],
                kind: "application/atom+xml".to_owned(),
                title: String::new(),
                templated: true,
            }],
            ..Feed::default()
        },
    );
    app.seed_opds_feed(
        &catalog,
        "https://example.org/shelf",
        Feed {
            title: "Shelf".to_owned(),
            publications: vec![Publication {
                id: "urn:example:9".to_owned(),
                title: "Shelf Book".to_owned(),
                ..Publication::default()
            }],
            ..Feed::default()
        },
    );
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(8);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
            url: "https://example.org/shelf".to_owned(),
        })));
    h.run_steps(8);
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    h.get_by_label("Search in OPDS Catalog").type_text("dune");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(6);
    assert_eq!(
        h.state().session().opds_url(),
        Some("https://example.org/opds/search?query=dune"),
        "a shelf without a search link still searches the whole catalog"
    );
}

#[test]
fn searching_a_catalog_without_search_crawls_the_whole_catalog() {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let root = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <title>Local Catalog</title>
        <entry><title>Shelf A</title>
          <link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/a"/></entry>
        <entry><title>Shelf B</title>
          <link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/b"/></entry>
    </feed>"#;
    let shelf_a = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <title>Shelf A</title>
        <link rel="next" href="/a?page=2"/>
        <entry><id>urn:a1</id><title>Alpha Tales</title>
          <summary>tales of a quixotic lantern</summary>
          <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/a1.epub"/></entry>
    </feed>"#;
    let shelf_a2 = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <title>Shelf A</title>
        <entry><id>urn:a2</id><title>Beta Tales</title>
          <author><name>Quixotic Author</name></author>
          <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/a2.epub"/></entry>
    </feed>"#;
    let shelf_b = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <title>Shelf B</title>
        <entry><id>urn:b1</id><title>Gamma Tales</title>
          <summary>ordinary things</summary>
          <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/b1.epub"/></entry>
    </feed>"#;
    let routes: HashMap<String, String> = [
        ("/opds".to_owned(), root.to_owned()),
        ("/a".to_owned(), shelf_a.to_owned()),
        ("/a?page=2".to_owned(), shelf_a2.to_owned()),
        ("/b".to_owned(), shelf_b.to_owned()),
    ]
    .into_iter()
    .collect();
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || {
        for _ in 0..16 {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
            let body = routes.get(&path).cloned().unwrap_or_default();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });

    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Local Catalog".to_owned(),
        url: format!("http://{addr}/opds"),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog];
    app.set_settings(settings);
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(16);
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    h.get_by_label("Search in OPDS Catalog")
        .type_text("quixotic");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);

    let want = mareader_engine::opds::deep_search_url("quixotic");
    let key = mareader_engine::opds::fetch::feed_key(&Catalog::default(), &want);
    // The searching shelf opens at once; crawl results land on its loader.
    for _ in 0..400 {
        h.run_steps(2);
        if h.state().session().library().opds.feed(&key).is_some() {
            break;
        }
    }
    assert_eq!(
        h.state().session().opds_url(),
        Some(want.as_str()),
        "the crawl's results open as a shelf"
    );
    h.run_steps(4);
    let feed = h
        .state()
        .session()
        .library()
        .opds
        .feed(&key)
        .expect("the crawl's results are cached as a shelf");
    let titles: Vec<&str> = feed
        .publications
        .iter()
        .map(|pub_| pub_.title.as_str())
        .collect();
    assert_eq!(
        titles,
        ["Beta Tales", "Alpha Tales"],
        "the author match ranks above the summary match; Gamma stays out"
    );
}

#[test]
fn my_catalog_cards_have_no_browse_button() {
    let h = open_sheet();
    let browses = h.get_all_by_label("Browse \u{203a}").count();
    let adds = h.get_all_by_label("+ Add").count();
    assert!(adds > 0, "popular cards offer Add");
    assert_eq!(
        browses, adds,
        "Browse stays only beside Add on popular cards"
    );
}

#[test]
fn a_lone_popular_card_stays_one_column_wide() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = mareader_settings::POPULAR[..10]
        .iter()
        .map(|preset| Catalog {
            id: preset.id.to_owned(),
            name: preset.name.to_owned(),
            url: preset.url.to_owned(),
            ..Catalog::default()
        })
        .collect();
    app.set_settings(settings);
    for preset in &mareader_settings::POPULAR[..10] {
        app.seed_opds_checked(preset.id);
    }
    app.queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    let centre = h.get_by_label("Online Library").rect().center().x;
    let add = h.get_by_label("+ Add").rect();
    assert!(
        add.max.x < centre,
        "lone popular Add ends at {} but the modal centre is {centre}: it stretched full width",
        add.max.x
    );
}

/// Popular rows stay level through add/remove cycles and resizes:
/// no card keeps a taller shape than its content earned.
#[test]
fn popular_rows_stay_even_through_cycles() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1720.0, 988.0));
    {
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs = ["Seed One", "Seed Two"]
            .iter()
            .map(|name| Catalog {
                id: name.to_lowercase().replace(' ', "-"),
                name: (*name).to_owned(),
                url: format!(
                    "https://{}.example/opds",
                    name.to_lowercase().replace(' ', "-")
                ),
                ..Catalog::default()
            })
            .collect();
        app.set_settings(settings);
        app.seed_opds_checked("seed-one");
        app.seed_opds_checked("seed-two");
        app.queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    }
    h.run_steps(24);
    let pop_name = |h: &Harness<'static, MareaderApp>, preset: &str| -> Option<egui::Rect> {
        let heading_y = h
            .query_all_by_label("Popular Catalogs")
            .next()
            .map(|node| node.rect().max.y)
            .unwrap_or(0.0);
        h.query_all_by_label(preset)
            .find(|node| node.rect().min.y > heading_y)
            .map(|node| node.rect())
    };
    // (preset, name x, name y, own Add y) for picks still in the list.
    let snap = |h: &Harness<'static, MareaderApp>| -> Vec<(String, f32, f32, f32)> {
        let adds: Vec<_> = h.query_all_by_label("+ Add").collect();
        let mut rows = Vec::new();
        for preset in mareader_settings::POPULAR {
            let Some(name) = pop_name(h, preset.name) else {
                continue;
            };
            let own = adds
                .iter()
                .filter(|node| {
                    let rect = node.rect();
                    rect.center().x >= name.min.x - 2.0 && rect.min.y >= name.min.y - 5.0
                })
                .min_by(|a, b| {
                    (a.rect().min.y - name.min.y)
                        .total_cmp(&(b.rect().min.y - name.min.y))
                        .then_with(|| a.rect().min.x.total_cmp(&b.rect().min.x))
                })
                .map(|node| node.rect().min.y)
                .unwrap_or(f32::NAN);
            rows.push((preset.name.to_owned(), name.min.x, name.min.y, own));
        }
        rows
    };
    let check = |label: &str, now: &[(String, f32, f32, f32)], report: &mut String| {
        let mut sorted: Vec<_> = now.iter().collect();
        sorted.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.total_cmp(&b.1)));
        for pair in sorted.chunks(2) {
            if pair.len() == 2 && (pair[0].2 - pair[1].2).abs() < 4.0 {
                let gap = (pair[0].3 - pair[1].3).abs();
                if gap > 2.0 {
                    report.push_str(&format!(
                        "{label}: {} / {} adds differ {gap:.0}px\n",
                        pair[0].0, pair[1].0
                    ));
                }
            }
        }
    };
    let check_restored =
        |now: &[(String, f32, f32, f32)], base: &[(String, f32, f32, f32)], report: &mut String| {
            for ((name, _, name_y, add), (_, _, was_name, was_add)) in now.iter().zip(base.iter()) {
                if (name_y - was_name).abs() > 2.0 || (add - was_add).abs() > 2.0 {
                    report.push_str(&format!("restored: {name} moved\n"));
                }
            }
        };
    let mut report = String::new();
    let base = snap(&h);
    assert_eq!(base.len(), mareader_settings::POPULAR.len());
    check("baseline", &base, &mut report);
    let add_pick = |h: &mut Harness<'static, MareaderApp>, preset: &str| {
        let name = pop_name(h, preset).expect("the popular card");
        let adds: Vec<_> = h.query_all_by_label("+ Add").collect();
        let own = adds
            .iter()
            .filter(|node| {
                let rect = node.rect();
                rect.center().x >= name.min.x - 2.0 && rect.min.y >= name.min.y - 5.0
            })
            .min_by(|a, b| {
                (a.rect().min.y - name.min.y)
                    .total_cmp(&(b.rect().min.y - name.min.y))
                    .then_with(|| a.rect().min.x.total_cmp(&b.rect().min.x))
            })
            .expect("the pick's Add")
            .rect();
        let before = h.query_all_by_label("+ Add").count();
        click_at(h, own.center());
        h.run_steps(16);
        assert_eq!(
            h.query_all_by_label("+ Add").count(),
            before - 1,
            "adding {preset} lands one catalog"
        );
    };
    let remove_pick = |h: &mut Harness<'static, MareaderApp>, preset: &str| {
        let url = mareader_settings::POPULAR
            .iter()
            .find(|pick| pick.name == preset)
            .expect("a preset")
            .url;
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs.retain(|c| c.url != url);
        app.set_settings(settings);
        h.run_steps(30);
    };
    let menu_remove = |h: &mut Harness<'static, MareaderApp>, preset: &str| {
        let card = h
            .query_all_by_label(preset)
            .find(|node| {
                let heading_y = h
                    .query_all_by_label("Popular Catalogs")
                    .next()
                    .map(|n| n.rect().max.y)
                    .unwrap_or(0.0);
                node.rect().min.y < heading_y
            })
            .expect("the catalog card")
            .rect()
            .center();
        let menu = h
            .query_all_by_label("Catalog options")
            .min_by(|a, b| {
                let da = a.rect().center();
                let db = b.rect().center();
                ((da.x - card.x).powi(2) + (da.y - card.y).powi(2))
                    .total_cmp(&((db.x - card.x).powi(2) + (db.y - card.y).powi(2)))
            })
            .expect("the card's menu");
        click_at(h, menu.rect().center());
        h.run_steps(8);
        let item = h
            .query_all_by_label("Remove")
            .next()
            .expect("menu Remove")
            .rect();
        click_at(h, item.center());
        h.run_steps(8);
        assert_eq!(
            h.query_all_by_label("+ Add").count(),
            0,
            "the confirm shows"
        );
        if let Some(node) = h.query_all_by_label("Remove").next() {
            node.click();
        }
        h.run_steps(8);
        let confirm_rect = h
            .query_all_by_label("Remove")
            .next()
            .map(|node| node.rect());
        if let Some(rect) = confirm_rect {
            click_at(h, rect.center());
            h.run_steps(16);
        }
        h.run_steps(16);
    };
    add_pick(&mut h, "Fireside Folio");
    check("Fireside added", &snap(&h), &mut report);
    remove_pick(&mut h, "Fireside Folio");
    let now = snap(&h);
    check("Fireside removed", &now, &mut report);
    check_restored(&now, &base, &mut report);
    add_pick(&mut h, "Open Library");
    check("OL added", &snap(&h), &mut report);
    menu_remove(&mut h, "Open Library");
    let now = snap(&h);
    check("OL menu-removed", &now, &mut report);
    check_restored(&now, &base, &mut report);
    add_pick(&mut h, "Fireside Folio");
    add_pick(&mut h, "Open Library");
    check("both added", &snap(&h), &mut report);
    menu_remove(&mut h, "Open Library");
    menu_remove(&mut h, "Fireside Folio");
    let now = snap(&h);
    check("both menu-removed", &now, &mut report);
    check_restored(&now, &base, &mut report);
    h.set_size(egui::vec2(900.0, 800.0));
    h.run_steps(20);
    check("narrow", &snap(&h), &mut report);
    h.set_size(egui::vec2(1720.0, 988.0));
    h.run_steps(24);
    let now = snap(&h);
    check("back wide", &now, &mut report);
    check_restored(&now, &base, &mut report);
    assert!(report.is_empty(), "{report}");
}

#[test]
fn a_plain_catalog_card_is_compact() {
    let h = open_sheet();
    let card_h = h
        .get_all_by_label("Project Gutenberg")
        .map(|node| node.rect().height())
        .fold(0.0f32, f32::max);
    let url = h.get_by_label("https://example.org/opds").rect();
    let gap = h
        .get_all_by_label("Auto-download")
        .map(|node| node.rect())
        .filter(|rect| rect.min.y > url.max.y)
        .map(|rect| rect.min.y - url.max.y)
        .fold(f32::INFINITY, f32::min);
    assert!(card_h <= 124.0, "plain card height {card_h}");
    assert!(gap <= 44.0, "url to toggle gap {gap}");
}

/// Three saved catalogs with plain addresses and no notes.
fn seed_three_catalogs(h: &mut Harness<'static, MareaderApp>) {
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![
        Catalog {
            id: "one".to_owned(),
            name: "Alpha".to_owned(),
            url: "https://alpha.example/opds".to_owned(),
            ..Catalog::default()
        },
        Catalog {
            id: "two".to_owned(),
            name: "Beta".to_owned(),
            url: "https://beta.example/opds".to_owned(),
            ..Catalog::default()
        },
        Catalog {
            id: "three".to_owned(),
            name: "Gamma".to_owned(),
            url: "https://gamma.example/opds".to_owned(),
            ..Catalog::default()
        },
    ];
    app.set_settings(settings);
}

/// The sheet open over the three seeded catalogs.
fn open_three_sheet() -> Harness<'static, MareaderApp> {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    seed_three_catalogs(&mut h);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    h
}

/// The form field answering to a label, as the shelf name field is found.
fn form_field<'a>(h: &'a Harness<'static, MareaderApp>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_all_by_label(label)
        .find(|node| node.accesskit_node().role() == Role::TextInput)
        .expect("the field")
}

#[test]
fn a_card_with_a_description_hides_its_address() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    {
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs = vec![Catalog {
            id: "one".to_owned(),
            name: "Alpha".to_owned(),
            url: "https://alpha.example/opds".to_owned(),
            description: "Books from my home server".to_owned(),
            ..Catalog::default()
        }];
        app.set_settings(settings);
    }
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    h.get_by_label("Books from my home server");
    assert!(
        h.query_by_label("https://alpha.example/opds").is_none(),
        "the address gives way to the note"
    );
}

#[test]
fn a_card_without_a_description_shows_its_address() {
    let h = open_three_sheet();
    h.get_by_label("https://alpha.example/opds");
}

#[test]
fn adding_a_popular_pick_carries_its_blurb() {
    let mut h = open_sheet();
    h.get_all_by_label("+ Add")
        .next()
        .expect("a popular pick")
        .click();
    h.run_steps(12);
    let preset = mareader_settings::POPULAR[0];
    let saved = h
        .state()
        .settings()
        .opds
        .catalogs
        .iter()
        .find(|c| c.url_key() == mareader_settings::url_key(preset.url))
        .expect("the pick was added");
    assert_eq!(saved.description, preset.blurb);
}

#[test]
fn the_description_field_caps_input_at_the_limit() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    {
        let app = h.state_mut();
        let catalog = Catalog {
            id: "one".to_owned(),
            name: "Alpha".to_owned(),
            url: "https://alpha.example/opds".to_owned(),
            ..Catalog::default()
        };
        app.seed_opds_feed(
            &catalog,
            "https://alpha.example/opds",
            Feed {
                title: "Alpha".to_owned(),
                ..Feed::default()
            },
        );
    }
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(12);
    h.get_by_label("+ Add Catalog").click();
    h.run_steps(24);
    // A click gives the field the keyboard; type_text alone does not.
    let type_into = |h: &mut Harness<'static, MareaderApp>, label: &str, text: &str| {
        form_field(h, label).click();
        h.run_steps(2);
        form_field(h, label).type_text(text);
    };
    type_into(&mut h, "Catalog name", "Alpha");
    type_into(&mut h, "OPDS URL", "https://alpha.example/opds");
    let long = "é".repeat(mareader_settings::DESCRIPTION_MAX + 10);
    type_into(&mut h, "Description (optional)", &long);
    h.run_steps(4);
    h.get_by_label("Save").click();
    h.run_steps(12);
    let saved = h
        .state()
        .settings()
        .opds
        .catalogs
        .iter()
        .find(|c| c.name == "Alpha")
        .expect("the catalog saved");
    assert_eq!(
        saved.description.chars().count(),
        mareader_settings::DESCRIPTION_MAX
    );
}

/// The whole rect of the card carrying `name`: the card itself
/// carries the name node; its words carry smaller ones.
fn card_rect(h: &Harness<'static, MareaderApp>, name: &str) -> egui::Rect {
    h.get_all_by_label(name)
        .map(|node| node.rect())
        .max_by(|a, b| a.height().total_cmp(&b.height()))
        .expect("the card")
}

/// The centre of the card carrying `name`.
fn card_centre(h: &Harness<'static, MareaderApp>, name: &str) -> egui::Pos2 {
    card_rect(h, name).center()
}

#[test]
fn dragging_a_card_reorders_the_catalogs() {
    let mut h = open_three_sheet();
    let first = card_centre(&h, "Alpha");
    // Past Gamma's middle, so the drop lands after it.
    let third = card_centre(&h, "Gamma") + egui::vec2(60.0, 0.0);
    carry(&mut h, first, third);
    release(&mut h, third);
    h.run_steps(8);
    let names: Vec<&str> = h
        .state()
        .settings()
        .opds
        .catalogs
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Beta", "Gamma", "Alpha"], "Alpha lands after Gamma");
    assert!(
        h.query_by_label("Online Library").is_some(),
        "a drag does not browse"
    );
}

#[test]
fn a_held_card_leaves_a_hole_the_rest_fill() {
    let mut h = open_three_sheet();
    let first = card_centre(&h, "Alpha");
    let beta_home = card_centre(&h, "Beta");
    // Past Gamma's middle, so the hole settles after it.
    let third = card_centre(&h, "Gamma") + egui::vec2(60.0, 0.0);
    carry(&mut h, first, third);
    // Held past the hole's dwell, the rest slide into place.
    h.run_steps(30);
    assert!(
        h.query_by_label("Alpha").is_none(),
        "the held card leaves the grid"
    );
    let beta_now = card_centre(&h, "Beta");
    assert!(
        (beta_now - first).length() < 6.0,
        "Beta fills Alpha's slot: {beta_now:?} near {first:?}"
    );
    assert!(
        (beta_now - beta_home).length() > 100.0,
        "Beta moved out of its own slot"
    );
    let gamma_now = card_centre(&h, "Gamma");
    assert!(
        (gamma_now - beta_home).length() < 6.0,
        "Gamma fills Beta's slot: {gamma_now:?} near {beta_home:?}"
    );
    release(&mut h, third);
    h.run_steps(8);
    let names: Vec<&str> = h
        .state()
        .settings()
        .opds
        .catalogs
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Beta", "Gamma", "Alpha"], "Alpha lands after Gamma");
}

/// A drop keeps settled neighbours still while the dropped card
/// springs from the ghost straight into the slot it opened.
#[test]
fn a_released_card_settles_without_moving_its_neighbours() {
    let mut h = open_three_sheet();
    let first = card_centre(&h, "Alpha");
    let gamma_home = card_centre(&h, "Gamma");
    let third = gamma_home + egui::vec2(60.0, 0.0);
    carry(&mut h, first, third);
    // Held until the preview's springs come to rest.
    h.run_steps(45);
    let resting = [card_centre(&h, "Beta"), card_centre(&h, "Gamma")];
    h.run_steps(10);
    assert!(
        (card_centre(&h, "Beta") - resting[0]).length() < 1.0
            && (card_centre(&h, "Gamma") - resting[1]).length() < 1.0,
        "the preview is still before the drop"
    );
    let title = h.get_by_label("Online Library").rect().center().y;
    // Sent without running, so the loop samples the release frame too.
    h.event(egui::Event::PointerButton {
        pos: third,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    let mut path: Vec<egui::Pos2> = Vec::new();
    let mut drift = 0.0f32;
    let mut title_shift = 0.0f32;
    // One frame at a time: `run` would settle everything first.
    for _ in 0..40 {
        h.step();
        drift = drift.max((card_centre(&h, "Beta") - resting[0]).length());
        drift = drift.max((card_centre(&h, "Gamma") - resting[1]).length());
        title_shift =
            title_shift.max((h.get_by_label("Online Library").rect().center().y - title).abs());
        if h.get_all_by_label("Alpha").next().is_some() {
            path.push(card_centre(&h, "Alpha"));
        }
    }
    assert!(drift < 2.0, "neighbours drifted {drift} during the settle");
    assert_eq!(path.len(), 40, "the dropped card never leaves the frame");
    assert!(
        (path[0] - third).length() < 120.0,
        "the settle starts at the ghost: {:?}",
        path[0]
    );
    let home = *path.last().expect("the dropped card settled");
    assert!(
        (home - gamma_home).length() < 4.0,
        "the card lands in its slot: {home:?} near {gamma_home:?}"
    );
    assert!(
        title_shift < 1.0,
        "the modal held still: shifted {title_shift}"
    );
}

/// While a card is grabbed, every slot keeps the size it had at
/// the grab; natural heights resume only after the settle rests.
#[test]
fn a_grabbed_grid_keeps_its_sizes() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    seed_three_catalogs(&mut h);
    h.state_mut()
        .seed_opds_error("three", "The server took too long to answer");
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    let beta_h = card_rect(&h, "Beta").height();
    let gamma_h = card_rect(&h, "Gamma").height();
    assert!(
        gamma_h > beta_h + 8.0,
        "the failed card stands taller: {gamma_h} vs {beta_h}"
    );
    let first = card_centre(&h, "Alpha");
    let third = card_centre(&h, "Gamma") + egui::vec2(60.0, 0.0);
    carry(&mut h, first, third);
    // Held until the preview's springs come to rest.
    h.run_steps(45);
    let held_beta = card_rect(&h, "Beta").height();
    let held_gamma = card_rect(&h, "Gamma").height();
    assert!(
        (held_beta - beta_h).abs() < 1.5,
        "Beta keeps its size while grabbed: {held_beta} vs {beta_h}"
    );
    assert!(
        (held_gamma - beta_h).abs() < 1.5,
        "Gamma shares the frozen row while grabbed: {held_gamma} vs {beta_h}"
    );
    // Sent without running, then stepped to rest: natural sizes resume.
    h.event(egui::Event::PointerButton {
        pos: third,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(45);
    assert!(
        (card_rect(&h, "Beta").height() - gamma_h).abs() < 1.5,
        "natural row heights resume after the settle"
    );
    assert!(
        (card_rect(&h, "Alpha").height() - beta_h).abs() < 1.5,
        "Alpha rests at its own height after the settle"
    );
}

/// The dialog's height glide starts slow: reaching the first quarter
/// of the shrink takes longer than travelling the middle half.
#[test]
fn the_modal_glide_starts_slow() {
    let mut h = open_sheet();
    let list_y = h.get_by_label("Online Library").rect().center().y;
    h.get_by_label("+ Add Catalog").click();
    let mut ys = vec![list_y];
    for _ in 0..80 {
        h.run_steps(1);
        let Some(node) = h.query_by_label("Add Catalog") else {
            continue;
        };
        ys.push(node.rect().center().y);
    }
    h.run_steps(30);
    let settled = h.get_by_label("Add Catalog").rect().center().y;
    let total = (settled - list_y).abs();
    let at = |frac: f32| {
        ys.iter()
            .position(|y| (y - list_y).abs() >= total * frac)
            .unwrap_or(usize::MAX)
    };
    let (quarter, three_quarter) = (at(0.25), at(0.75));
    assert!(total > 40.0, "the form modal shrank: {list_y} -> {settled}");
    assert!(
        three_quarter < usize::MAX && quarter > three_quarter - quarter,
        "slow start: quarter at {quarter}, three-quarter at {three_quarter}"
    );
}

/// A detail page whose download stands partway, as the worker would leave it.
pub(crate) fn open_downloading_detail(landing: bool, known: bool) -> Harness<'static, MareaderApp> {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    {
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs = vec![catalog.clone()];
        app.set_settings(settings);
        app.seed_opds_feed(
            &catalog,
            "https://example.org/opds",
            Feed {
                title: "Project Gutenberg".to_owned(),
                publications: vec![Publication {
                    id: "urn:example:1".to_owned(),
                    title: "A Book".to_owned(),
                    updated: "2024-05-01".to_owned(),
                    links: vec![Link {
                        href: "https://example.org/get/1.epub".to_owned(),
                        rels: vec![ACQ_REL.to_owned()],
                        kind: "application/epub+zip".to_owned(),
                        title: String::new(),
                        templated: false,
                    }],
                    ..Publication::default()
                }],
                ..Feed::default()
            },
        );
        if landing {
            app.seed_opds_landing("one", "urn:example:1");
        } else {
            app.seed_opds_downloading("one", "urn:example:1");
            if known {
                app.seed_opds_progress("one", "urn:example:1", 50, 100);
            } else {
                app.seed_opds_progress_unknown("one", "urn:example:1", 40);
            }
        }
        app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
            "one".to_owned(),
        ))));
    }
    h.run_steps(8);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::OpenPublication {
            key: "urn:example:1".to_owned(),
        })));
    h.run_steps(12);
    h
}

#[test]
fn a_downloading_book_says_downloading() {
    let h = open_downloading_detail(false, true);
    h.get_by_label("Downloading");
    h.get_by_label("45%");
    h.get_by_label("Cancel download");
    assert!(
        h.query_by_label("Downloading\u{2026} 45%").is_none(),
        "the pill drops the ellipsis"
    );
    let pill = rect_of(&h, "Downloading").expect("the stage label paints");
    let cross = rect_of(&h, "Cancel download").expect("the cancel paints");
    assert!(
        (pill.center().y - cross.center().y).abs() < 1.5,
        "the cross sits on the pill midline: pill {}, cross {}",
        pill.center().y,
        cross.center().y
    );
    assert!(
        h.query_by_label("Download EPUB").is_none(),
        "the button does not come back while the download runs"
    );
}

#[test]
fn a_landing_book_says_saving() {
    let h = open_downloading_detail(true, true);
    h.get_by_label("Saving");
    h.get_by_label("90%");
    assert!(
        h.query_by_label("Cancel download").is_none(),
        "bytes in: nothing left to cancel"
    );
    assert!(
        h.query_by_label("Download EPUB").is_none(),
        "the button does not come back while the book lands"
    );
}

/// Taken, but no held copy resolves: the download is offered again.
#[test]
fn a_taken_book_with_no_copy_offers_download_again() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    {
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs = vec![catalog.clone()];
        app.set_settings(settings);
        app.seed_opds_feed(
            &catalog,
            "https://example.org/opds",
            Feed {
                title: "Project Gutenberg".to_owned(),
                publications: vec![Publication {
                    id: "urn:example:1".to_owned(),
                    title: "A Book".to_owned(),
                    updated: "2024-05-01".to_owned(),
                    links: vec![Link {
                        href: "https://example.org/get/1.epub".to_owned(),
                        rels: vec![ACQ_REL.to_owned()],
                        kind: "application/epub+zip".to_owned(),
                        title: String::new(),
                        templated: false,
                    }],
                    ..Publication::default()
                }],
                ..Feed::default()
            },
        );
        app.seed_opds_taken("one", "urn:example:1", "2024-05-01");
        app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
            "one".to_owned(),
        ))));
    }
    h.run_steps(8);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::OpenPublication {
            key: "urn:example:1".to_owned(),
        })));
    h.run_steps(12);
    h.get_by_label("Download EPUB");
    assert!(
        h.query_by_label("In library").is_none(),
        "no dead button for a copy that cannot be shown"
    );
}

/// Seeds one catalog holding one publication and opens its page.
fn open_one_book(
    h: &mut Harness<'static, MareaderApp>,
    pub_: Publication,
    placed: Option<mareader_library::BookId>,
) {
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    let key = mareader_engine::opds::entry_key(&pub_);
    {
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs = vec![catalog.clone()];
        app.set_settings(settings);
        app.seed_opds_feed(
            &catalog,
            "https://example.org/opds",
            Feed {
                title: "Project Gutenberg".to_owned(),
                publications: vec![pub_],
                ..Feed::default()
            },
        );
        if let Some(book) = placed {
            app.seed_opds_placed("one", &key, book);
        }
        app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
            "one".to_owned(),
        ))));
    }
    h.run_steps(8);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::OpenPublication {
            key,
        })));
    h.run_steps(12);
}

/// One publication, as a feed of one book advertises it.
fn one_pub(title: &str, author: &str) -> Publication {
    Publication {
        id: "urn:example:1".to_owned(),
        title: title.to_owned(),
        authors: vec![author.to_owned()],
        updated: "2024-05-01".to_owned(),
        links: vec![Link {
            href: "https://example.org/get/1.epub".to_owned(),
            rels: vec![ACQ_REL.to_owned()],
            kind: "application/epub+zip".to_owned(),
            title: String::new(),
            templated: false,
        }],
        ..Publication::default()
    }
}

/// Placed, but never marked taken: the copy is still shown.
#[test]
fn a_placed_copy_shows_without_being_taken() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    open_one_book(
        &mut h,
        one_pub("A Book", "An Author"),
        Some(mareader_library::BookId(7)),
    );
    h.get_by_label("Show in library");
    assert!(
        h.query_by_label("Download EPUB").is_none(),
        "a held copy is shown, not offered again"
    );
}

/// Held by title and author alone: shown on the shelf it sits on.
#[test]
fn a_held_copy_shows_on_its_shelf_without_a_record() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = crate::common::reader_kept(dir.path(), &[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    act(&mut h, read_in(root));
    let placed = library(&h).book_at(&path).unwrap();
    act(&mut h, Action::CloseSheet);
    let kept = new_shelf(&mut h, "Kept");
    shelve(&mut h, file(&[placed], None, Some(kept), false));
    // The book lives in its folder: leaving it asks, and copying answers.
    act(
        &mut h,
        Action::Shelf(ShelfAction::Copy(
            mareader_engine::library::CopyAnswer::Copy,
        )),
    );
    h.run_steps(8);
    let book = placed;
    let shelves: Vec<ShelfId> = library(&h).shelves_of(book).into_iter().collect();
    for shelf in shelves {
        if shelf != kept {
            shelve(&mut h, file(&[book], Some(shelf), Some(kept), false));
        }
    }
    h.run_steps(4);
    open_one_book(&mut h, one_pub("the raven", "Poe, Edgar Allan"), None);
    h.get_by_label("Show in library").click();
    h.run_steps(2);
    assert_eq!(
        h.state().library_state().revealed(),
        Some(Pick::Book(book)),
        "the held copy lights, never opens"
    );
    assert_eq!(open_shelf(&h), Some(kept), "the shelf it sits on, not home");
}

#[test]
fn the_pill_cross_cancels_the_download() {
    let mut h = open_downloading_detail(false, true);
    h.get_by_label("Cancel download").click();
    h.run_steps(8);
    h.get_by_label("Download EPUB");
}

#[test]
fn escape_cancels_the_download() {
    let mut h = open_downloading_detail(false, true);
    h.key_press(egui::Key::Escape);
    h.run();
    h.run_steps(4);
    h.get_by_label("Download EPUB");
}

#[test]
fn a_sizeless_download_says_downloading_plainly() {
    let h = open_downloading_detail(false, false);
    h.get_by_label("Downloading");
    h.get_by_label("Cancel download");
    assert!(
        h.query_by_label("40%").is_none(),
        "no size reported: no percent claimed"
    );
}

#[test]
fn a_sizeless_download_keeps_the_window_drawing() {
    let mut h = open_downloading_detail(false, false);
    // Settle entrances, step once: shimmer alone still asks for frames.
    h.run_steps(90);
    h.step();
    let delay = h
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|view| view.repaint_delay);
    assert!(
        delay.is_some_and(|wait| wait != std::time::Duration::MAX),
        "the shimmer schedules its next frame: {delay:?}"
    );
}

/// A card title speaks twice (label and button), so presence is asked
/// of every match.
fn labelled(h: &Harness<'static, MareaderApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// The first rect a label paints, for midline comparisons.
fn rect_of(h: &Harness<'static, MareaderApp>, label: &str) -> Option<egui::Rect> {
    h.query_all_by_label(label).next().map(|node| node.rect())
}

/// The fill painted for `card` itself: the smallest card-sized
/// rect shape covering its centre.
fn card_fill(h: &Harness<'static, MareaderApp>, card: egui::Rect) -> Option<egui::Color32> {
    fn walk(shape: &egui::Shape, card: egui::Rect, best: &mut Option<(f32, egui::Color32)>) {
        match shape {
            egui::Shape::Vec(children) => {
                for child in children {
                    walk(child, card, best);
                }
            }
            egui::Shape::Rect(rect)
                if rect.rect.contains(card.center())
                    && rect.rect.width() >= card.width() * 0.8
                    && rect.rect.height() >= card.height() * 0.8 =>
            {
                let area = rect.rect.width() * rect.rect.height();
                if best.is_none_or(|(seen, _)| area < seen) {
                    *best = Some((area, rect.fill));
                }
            }
            _ => {}
        }
    }
    let mut best = None;
    for clipped in &h.output().shapes {
        walk(&clipped.shape, card, &mut best);
    }
    best.map(|(_, fill)| fill)
}

/// A catalog with a templated search link, browsed at its root.
fn searchable(h: &mut Harness<'static, MareaderApp>) -> Catalog {
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog.clone()];
    app.set_settings(settings);
    app.seed_opds_feed(
        &catalog,
        "https://example.org/opds",
        Feed {
            title: "Project Gutenberg".to_owned(),
            links: vec![Link {
                href: "https://example.org/opds/search{?query}".to_owned(),
                rels: vec!["search".to_owned()],
                kind: "application/atom+xml".to_owned(),
                title: String::new(),
                templated: true,
            }],
            ..Feed::default()
        },
    );
    app.seed_opds_feed(
        &catalog,
        "https://example.org/opds/search?query=dracula",
        Feed {
            title: "Books: dracula".to_owned(),
            publications: vec![Publication {
                id: "urn:example:d1".to_owned(),
                title: "Dracula".to_owned(),
                ..Publication::default()
            }],
            ..Feed::default()
        },
    );
    app.seed_opds_feed(
        &catalog,
        "https://example.org/opds/search?query=tale",
        Feed {
            title: "Books: tale".to_owned(),
            publications: vec![Publication {
                id: "urn:example:t1".to_owned(),
                title: "Tale Book".to_owned(),
                ..Publication::default()
            }],
            ..Feed::default()
        },
    );
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(8);
    catalog
}

#[test]
fn a_second_search_replaces_the_first_results() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    searchable(&mut h);
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    h.get_by_label("Search in OPDS Catalog")
        .type_text("dracula");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(8);
    assert_eq!(
        h.state().session().opds_url(),
        Some("https://example.org/opds/search?query=dracula"),
        "the first search opens its results"
    );
    assert!(
        labelled(&h, "Dracula"),
        "the first search's book is on the page"
    );
    // A new query replaces the field's text and searches again.
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.get_by_label("Search in OPDS Catalog").type_text("tale");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(8);
    assert_eq!(
        h.state().session().opds_url(),
        Some("https://example.org/opds/search?query=tale"),
        "the second search registers its own query, not the first"
    );
    assert!(
        labelled(&h, "Tale Book"),
        "the second search's book is on the page"
    );
    assert!(
        !labelled(&h, "Dracula"),
        "the first search's results are gone"
    );
    assert!(h.state().toast().is_none(), "searching never toasts");
}

#[test]
fn searching_the_whole_catalog_shows_the_loader_and_no_toast() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    // Crawl still runs mid-test: page shows loader, says nothing.
    let root = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <title>Local Catalog</title>
        <entry><id>urn:a1</id><title>Alpha Tales</title>
          <summary>tales of dracula and other things</summary>
          <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/files/a1.epub"/></entry>
    </feed>"#;
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let served = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    std::thread::spawn(move || {
        for _ in 0..16 {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            // Browse answers at once; crawl held, searching page stays put.
            if served.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 1 {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            let body = root;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });

    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Local Catalog".to_owned(),
        url: format!("http://{addr}/opds"),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog];
    app.set_settings(settings);
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    for _ in 0..900 {
        h.run_steps(2);
        if labelled(&h, "Alpha Tales") {
            break;
        }
    }
    assert!(
        labelled(&h, "Alpha Tales"),
        "the catalog root shows before searching"
    );
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    h.get_by_label("Search in OPDS Catalog")
        .type_text("dracula");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(6);
    let want = mareader_engine::opds::deep_search_url("dracula");
    assert_eq!(
        h.state().session().opds_url(),
        Some(want.as_str()),
        "while the crawl runs the page is on the searching shelf, loader showing"
    );
    assert!(
        h.state().toast().is_none(),
        "searching shows the loader, never a toast"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        h.run_steps(2);
        if labelled(&h, "Alpha Tales") {
            break;
        }
    }
    h.run_steps(4);
    assert!(
        labelled(&h, "Alpha Tales"),
        "the crawl's match lands on the page"
    );
    assert!(
        h.state().toast().is_none(),
        "still no toast once results land"
    );
}

use crate::common::wheel;

#[test]
fn the_catalogs_scroll_under_a_fixed_title() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 500.0));
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = (0..10)
        .map(|i| Catalog {
            id: format!("c{i}"),
            name: format!("Catalog {i:02}"),
            url: format!("https://example{i}.org/opds"),
            ..Catalog::default()
        })
        .collect();
    app.set_settings(settings);
    for i in 0..10 {
        app.seed_opds_checked(&format!("c{i}"));
    }
    app.queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    let title_top = h.get_by_label("Online Library").rect().top();
    // One rect per card row: the switch, rightmost of label and switch.
    let switches = |h: &Harness<'static, MareaderApp>| {
        let mut rects: Vec<egui::Rect> = h
            .get_all_by_label("Auto-download")
            .map(|node| node.rect())
            .collect();
        rects.sort_by(|a, b| a.center().y.total_cmp(&b.center().y));
        let mut rows: Vec<egui::Rect> = Vec::new();
        for rect in rects {
            match rows.last_mut() {
                Some(last) if (last.center().y - rect.center().y).abs() < 12.0 => {
                    if rect.right() > last.right() {
                        *last = rect;
                    }
                }
                _ => rows.push(rect),
            }
        }
        rows
    };
    // The column's edges: where the margins beside it begin.
    let inner_left =
        |h: &Harness<'static, MareaderApp>| h.get_by_label("My Catalogs").rect().left();
    let inner_right =
        |h: &Harness<'static, MareaderApp>| h.get_by_label("Close sheet").rect().right();
    let at_start = switches(&h);
    assert_eq!(at_start.len(), 5, "ten catalogs, two per row");
    assert!(
        at_start[0].top() < 500.0,
        "the first catalog starts on screen"
    );
    assert!(
        at_start[4].top() >= 500.0,
        "the last catalog starts below the fold"
    );
    let first = at_start[0];
    // The margins beside the column scroll too: the bar rides the card edge.
    let right_margin = egui::pos2(inner_right(&h) + 22.0, 260.0);
    wheel(&mut h, right_margin, 120.0);
    assert!(
        switches(&h)[0].top() < at_start[0].top(),
        "the right margin scrolls the sheet"
    );
    let after_right = switches(&h)[0].top();
    let left_margin = egui::pos2(inner_left(&h) - 22.0, 260.0);
    wheel(&mut h, left_margin, 120.0);
    assert!(
        switches(&h)[0].top() < after_right,
        "the left margin scrolls the sheet"
    );
    for _ in 0..16 {
        if switches(&h)[4].top() < 500.0 {
            break;
        }
        wheel(&mut h, egui::pos2(first.center().x, 260.0), 900.0);
    }
    assert!(
        switches(&h)[4].top() < 500.0,
        "the sheet scrolls to its last catalog"
    );
    assert_eq!(
        h.get_by_label("Online Library").rect().top(),
        title_top,
        "the title stays fixed while the catalogs scroll"
    );
}
