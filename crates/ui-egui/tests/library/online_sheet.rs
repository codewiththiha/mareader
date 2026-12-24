//! The Online Library sheet: a short view must not shrink the card for good.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::opds::{ACQ_REL, Action as OpdsAction, Feed, Link, Publication};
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
    h.run_steps(12);
    let short_top = h.get_by_label("Add Catalog").rect().center().y;
    assert!(
        short_top > tall_top + 100.0,
        "{tall_top} -> {short_top}: the form card is shorter"
    );
    h.get_by_label("Close sheet").click();
    h.run_steps(16);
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
fn both_morph_directions_settle_snappily() {
    let mut h = open_sheet();
    h.get_by_label("+ Add Catalog").click();
    let shrink = settle_steps(&mut h, "Add Catalog");
    h.get_by_label("Close sheet").click();
    let grow = settle_steps(&mut h, "Online Library");
    assert!(
        shrink <= 14 && grow <= 14,
        "snappy both ways: shrink {shrink}, grow {grow}"
    );
    assert!(
        (shrink as i32 - grow as i32).abs() <= 4,
        "balanced: shrink {shrink}, grow {grow}"
    );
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
    // The searching shelf opens at once (its loader); the crawl's results
    // land on it when the walk finishes.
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
    settings.opds.catalogs = mareader_settings::POPULAR[..4]
        .iter()
        .map(|preset| Catalog {
            id: preset.id.to_owned(),
            name: preset.name.to_owned(),
            url: preset.url.to_owned(),
            ..Catalog::default()
        })
        .collect();
    app.set_settings(settings);
    for preset in &mareader_settings::POPULAR[..4] {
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

/// The centre of the card carrying `name`: the card itself carries
/// the name node; its words carry smaller ones.
fn card_centre(h: &Harness<'static, MareaderApp>, name: &str) -> egui::Pos2 {
    h.get_all_by_label(name)
        .map(|node| node.rect())
        .max_by(|a, b| a.height().total_cmp(&b.height()))
        .expect("the card")
        .center()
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

/// A detail page whose download stands partway, as the worker would leave it.
fn open_downloading_detail(landing: bool, known: bool) -> Harness<'static, MareaderApp> {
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
    // Let every entrance settle, then step once: the shimmer alone
    // should still be asking for the next frame.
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

    // Slow enough that the crawl is still running when the middle of the
    // test looks: the page must show its loader, and say nothing.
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
            // The browse fetch answers at once; the crawl's is held, so
            // the searching page can be looked at while it walks.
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
