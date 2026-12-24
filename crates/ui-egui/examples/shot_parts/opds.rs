//! A two-feed catalog fixture for `shot`: `opds=nav`, `books`, or `detail`.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mareader_engine::command::Command;
use mareader_engine::opds::{
    ACQ_REL, Action as OpdsAction, Facet, Feed, Group, Link, NavItem, Publication, SeriesLink,
};
use mareader_settings::Catalog;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::Sent;

const ROOT: &str = "https://example.org/opds";
/// A one-pixel cover, seeded where a fetch would put it.
const COVER_JPG: &[u8] = &[
    255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 1, 0, 72, 0, 72, 0, 0, 255, 219, 0, 67, 0,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 219, 0, 67, 1, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    192, 0, 17, 8, 0, 16, 0, 16, 3, 1, 17, 0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 20, 0, 1, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 255, 196, 0, 20, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 196,
    0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 12, 3, 1, 0, 2, 17,
    3, 17, 0, 63, 0, 191, 1, 255, 217,
];
const POPULAR: &str = "https://example.org/opds/popular";

fn link(href: &str, rel: &str, kind: &str, title: &str) -> Link {
    Link {
        href: href.to_owned(),
        rels: vec![rel.to_owned()],
        kind: kind.to_owned(),
        title: title.to_owned(),
        templated: href.contains('{'),
    }
}

fn search_link() -> Link {
    link(
        "https://example.org/opds/search{?query}",
        "search",
        "application/atom+xml",
        "",
    )
}

fn book(
    id: &str,
    title: &str,
    author: &str,
    summary: &str,
    updated: &str,
    series: Option<SeriesLink>,
) -> Publication {
    let epub = format!("https://example.org/get/{id}.epub");
    Publication {
        id: id.to_owned(),
        title: title.to_owned(),
        authors: vec![author.to_owned()],
        summary: summary.to_owned(),
        published: "1813-01-28".to_owned(),
        publisher: "Example House".to_owned(),
        subjects: vec!["Classic".to_owned(), "Novel".to_owned()],
        updated: updated.to_owned(),
        language: "en".to_owned(),
        cover: Some(format!("https://example.org/covers/{id}.jpg")),
        series,
        links: vec![
            link(
                &format!("https://example.org/get/{id}.pdf"),
                ACQ_REL,
                "application/pdf",
                "",
            ),
            link(&epub, ACQ_REL, "application/epub+zip", ""),
        ],
        ..Publication::default()
    }
}

fn nav_feed() -> Feed {
    let card = |title: &str, href: &str, summary: &str| NavItem {
        title: title.to_owned(),
        summary: summary.to_owned(),
        href: href.to_owned(),
        kind: "application/atom+xml;profile=opds-catalog".to_owned(),
        cover: None,
        authors: Vec::new(),
    };
    Feed {
        title: "Project Gutenberg".to_owned(),
        subtitle: "Free eBooks since 1971.".to_owned(),
        links: vec![search_link()],
        navigation: vec![
            card("Popular", POPULAR, "Our most popular books."),
            card(
                "Latest",
                "https://example.org/opds/latest",
                "Our latest releases.",
            ),
            card("Random", "https://example.org/opds/random", "Random books."),
            card(
                "Most downloaded",
                "https://example.org/opds/most-downloaded",
                "65883 downloads",
            ),
            card(
                "Documentation",
                "https://example.org/docs",
                "Guides and community links.",
            ),
        ],
        ..Feed::default()
    }
}

fn books_feed(page: u32) -> Feed {
    let staff = book(
        "urn:example:4",
        "Frankenstein",
        "Mary Shelley",
        "A young scientist assembles a creature from stolen parts, then recoils \
         from what he has made.",
        "2024-05-04",
        None,
    );
    Feed {
        title: "Popular".to_owned(),
        subtitle: "Our most popular books.".to_owned(),
        page,
        links: {
            let mut links = vec![search_link()];
            if page > 1 {
                links.push(link(
                    "https://example.org/opds/popular",
                    "first",
                    "",
                    "First",
                ));
                links.push(link(
                    "https://example.org/opds/popular?page=1",
                    "previous",
                    "",
                    "Prev",
                ));
            }
            links.push(link(
                &format!("https://example.org/opds/popular?page={}", page + 1),
                "next",
                "",
                "Next",
            ));
            links.push(link(
                "https://example.org/opds/popular?page=9",
                "last",
                "",
                "Last",
            ));
            links
        },
        publications: vec![
            book(
                "urn:example:1",
                "Pride and Prejudice",
                "Jane Austen",
                "Elizabeth Bennet spars with the proud Mr Darcy in Austen's comedy \
                 of manners and money.",
                "2024-05-01",
                None,
            ),
            book(
                "urn:example:2",
                "The Hobbit",
                "J. R. R. Tolkien",
                "Bilbo Baggins is swept from his comfortable hobbit-hole on a quest \
                 for dragon-guarded treasure. Subtitle: There and Back Again. Published: 1937. Language: English.",
                "2024-05-02",
                Some(SeriesLink {
                    name: "The Lord of the Rings".to_owned(),
                    position: Some("0".to_owned()),
                }),
            ),
            book(
                "urn:example:3",
                "A Tale of Two Cities",
                "Charles Dickens",
                "A tale of two cities, Paris and London, and of the people drawn \
                 into the French Revolution.",
                "2024-05-03",
                None,
            ),
            book(
                "urn:example:5",
                "Alice's Adventures in Wonderland",
                "Lewis Carroll",
                "A girl follows a hurried white rabbit down a rabbit hole into a \
                 world where nothing is quite what it seems.",
                "2024-05-05",
                None,
            ),
            book(
                "urn:example:6",
                "The Complete Illustrated Memoirs of a Very Ordinary Gentleman",
                "Eleanor Vance",
                "A lifetime of quiet days, set down faithfully and at length.",
                "2024-05-06",
                None,
            ),
            book(
                "urn:example:7",
                "A Short History of Nearly Everything",
                "Bill Bryson",
                "From the Big Bang to the extinction of the dinosaurs, a \
                 travelling history of everything.",
                "2024-05-07",
                None,
            ),
        ],
        groups: vec![Group {
            title: "Staff picks".to_owned(),
            publications: vec![staff],
            navigation: vec![NavItem {
                title: "Browse staff picks".to_owned(),
                summary: "This season's picks.".to_owned(),
                href: "https://example.org/opds/staff".to_owned(),
                kind: "application/atom+xml;profile=opds-catalog".to_owned(),
                cover: None,
                authors: Vec::new(),
            }],
        }],
        facets: vec![
            Facet {
                title: "Language".to_owned(),
                active: Some(0),
                links: vec![
                    link("https://example.org/opds/popular", "collection", "", "All"),
                    link(
                        "https://example.org/opds/popular?language=en",
                        "collection",
                        "",
                        "English",
                    ),
                    link(
                        "https://example.org/opds/popular?language=de",
                        "collection",
                        "",
                        "German",
                    ),
                ],
            },
            Facet {
                title: "Format".to_owned(),
                active: Some(0),
                links: vec![
                    link("https://example.org/opds/popular", "collection", "", "All"),
                    link(
                        "https://example.org/opds/popular?media_type=ebook",
                        "collection",
                        "",
                        "Books",
                    ),
                    link(
                        "https://example.org/opds/popular?media_type=audiobook",
                        "collection",
                        "",
                        "Audiobooks",
                    ),
                ],
            },
            Facet {
                title: "Sort".to_owned(),
                active: Some(0),
                links: vec![
                    link(
                        "https://example.org/opds/popular",
                        "collection",
                        "",
                        "Trending",
                    ),
                    link(
                        "https://example.org/opds/popular?sort=recent",
                        "collection",
                        "",
                        "Recent",
                    ),
                    link(
                        "https://example.org/opds/popular?sort=title",
                        "collection",
                        "",
                        "Title",
                    ),
                ],
            },
        ],
        ..Feed::default()
    }
}

/// Saves the fixture catalog, caches its feeds, and browses as asked.
/// A crawl's shelf, kept under the address it answers to.
fn searchresults(harness: &mut Harness<'_, MareaderApp>, catalog: &Catalog) {
    let url = mareader_engine::opds::deep_search_url("quixotic");
    for (id, updated) in [
        ("urn:example:1", "2024-05-01"),
        ("urn:example:2", "2024-05-02"),
        ("urn:example:3", "2024-05-03"),
        ("urn:example:4", "2024-05-04"),
    ] {
        let cover = format!("https://example.org/covers/{id}.jpg");
        harness
            .state_mut()
            .seed_opds_cover(&cover, updated, COVER_JPG);
    }
    harness.state_mut().seed_opds_feed(
        catalog,
        &url,
        Feed {
            title: "Results for \u{201c}quixotic\u{201d}".to_owned(),
            publications: books_feed(2).publications,
            ..Feed::default()
        },
    );
    harness
        .state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::OpenUrl { url })));
    harness.run_steps(16);
}

/// The catalogs sheet open, with its form and morph walks.
fn sheet_seed(harness: &mut Harness<'_, MareaderApp>, mode: &str) -> Result<(), String> {
    harness
        .state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    harness.run_steps(16);
    if mode == "form" {
        let add = harness
            .query_by_label("+ Add Catalog")
            .ok_or("opds form: no Add Catalog button")?;
        add.click();
        harness.run_steps(12);
    }
    if mode == "morph" {
        let add = harness
            .query_by_label("+ Add Catalog")
            .ok_or("opds morph: no Add Catalog button")?;
        add.click();
        harness.run_steps(2);
    }
    if mode == "sheetback" {
        let add = harness
            .query_by_label("+ Add Catalog")
            .ok_or("opds sheetback: no Add Catalog button")?;
        add.click();
        harness.run_steps(12);
        let close = harness
            .query_by_label("Close sheet")
            .ok_or("opds sheetback: no close button")?;
        close.click();
        harness.run_steps(16);
    }
    Ok(())
}

pub(super) fn seed(harness: &mut Harness<'_, MareaderApp>, mode: &str) -> Result<(), String> {
    if !matches!(
        mode,
        "nav"
            | "books"
            | "books1"
            | "detail"
            | "reveal"
            | "sheet"
            | "form"
            | "sheetback"
            | "morph"
            | "loading"
            | "sheet2"
            | "downloading"
            | "saving"
            | "waiting"
            | "searchresults"
    ) {
        return Err(
            "opds: nav, books, books1, detail, reveal, sheet, form, sheetback, morph, loading, sheet2, downloading, saving, waiting or searchresults"
                .to_owned(),
        );
    }
    let catalog = Catalog {
        id: "shot-catalog".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: ROOT.to_owned(),
        ..Catalog::default()
    };
    let app = harness.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = if mode == "sheet2" {
        mareader_settings::POPULAR[..4]
            .iter()
            .enumerate()
            .map(|(i, preset)| Catalog {
                id: preset.id.to_owned(),
                name: preset.name.to_owned(),
                url: preset.url.to_owned(),
                description: if i == 1 {
                    String::new()
                } else {
                    preset.blurb.to_owned()
                },
                auto_download: i != 0,
                ..Catalog::default()
            })
            .collect()
    } else if matches!(mode, "sheet" | "form" | "sheetback" | "morph" | "sheet2") {
        vec![
            catalog.clone(),
            Catalog {
                id: "shot-calibre".to_owned(),
                name: "Calibre Server".to_owned(),
                url: "https://calibre.example/opds".to_owned(),
                description: "My home Calibre server".to_owned(),
                auto_download: true,
                ..Catalog::default()
            },
            Catalog {
                id: "shot-long".to_owned(),
                name: "The Comfy Reading Room of Complete and Unabridged Books".to_owned(),
                url: "https://reading-room.example/some/very/long/opds/path/index.xml".to_owned(),
                description: "A long description that truncates inside its card".to_owned(),
                auto_download: true,
                ..Catalog::default()
            },
        ]
    } else {
        vec![catalog.clone()]
    };
    let sheet_ids: Vec<String> = settings
        .opds
        .catalogs
        .iter()
        .map(|saved| saved.id.clone())
        .collect();
    app.set_settings(settings);
    if matches!(mode, "sheet" | "form" | "sheetback" | "morph" | "sheet2") {
        for id in &sheet_ids {
            app.seed_opds_checked(id);
        }
    }
    if matches!(mode, "sheet" | "form" | "sheetback" | "morph" | "sheet2") {
        return sheet_seed(harness, mode);
    }
    if mode == "loading" {
        // The fetch stands as still going, so the page waits on dots.
        app.seed_opds_fetching(&catalog, ROOT);
        app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
            catalog.id.clone(),
        ))));
        harness.run_steps(16);
        return Ok(());
    }
    app.seed_opds_feed(&catalog, ROOT, nav_feed());
    let shelf = if mode == "books1" {
        POPULAR.to_owned()
    } else {
        format!("{POPULAR}?page=2")
    };
    if matches!(
        mode,
        "books" | "books1" | "detail" | "reveal" | "downloading" | "saving" | "waiting"
    ) {
        app.seed_opds_feed(
            &catalog,
            &shelf,
            books_feed(if mode == "books1" { 1 } else { 2 }),
        );
        app.seed_opds_taken(&catalog.id, "urn:example:3", "2024-05-03");
        app.seed_opds_taken(&catalog.id, "urn:example:2", "2024-05-02");
        app.seed_opds_placed(&catalog.id, "urn:example:2", mareader_library::BookId(2));
        for (id, updated) in [
            ("urn:example:1", "2024-05-01"),
            ("urn:example:2", "2024-05-02"),
            ("urn:example:3", "2024-05-03"),
            ("urn:example:4", "2024-05-04"),
        ] {
            let cover = format!("https://example.org/covers/{id}.jpg");
            app.seed_opds_cover(&cover, updated, COVER_JPG);
        }
    }
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        catalog.id.clone(),
    ))));
    harness.run_steps(16);
    if mode == "searchresults" {
        searchresults(harness, &catalog);
    }
    if matches!(
        mode,
        "books" | "books1" | "detail" | "reveal" | "downloading" | "saving" | "waiting"
    ) {
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
                url: shelf,
            })));
        harness.run_steps(16);
    }
    if matches!(
        mode,
        "detail" | "reveal" | "downloading" | "saving" | "waiting"
    ) {
        let key = if mode == "downloading" || mode == "saving" || mode == "waiting" {
            "urn:example:1"
        } else {
            "urn:example:2"
        };
        if mode == "saving" {
            harness.state_mut().seed_opds_landing("shot-catalog", key);
        }
        if mode == "downloading" {
            harness
                .state_mut()
                .seed_opds_downloading("shot-catalog", key);
            harness
                .state_mut()
                .seed_opds_progress("shot-catalog", key, 50, 100);
        }
        if mode == "waiting" {
            harness
                .state_mut()
                .seed_opds_downloading("shot-catalog", key);
            harness
                .state_mut()
                .seed_opds_progress_unknown("shot-catalog", key, 40);
        }
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Opds(OpdsAction::OpenPublication {
                key: key.to_owned(),
            })));
        harness.run_steps(16);
    }
    if mode == "reveal" {
        let show = harness
            .query_by_label("Show in library")
            .ok_or("opds reveal: no Show in library button")?;
        show.click();
        harness.run_steps(16);
    }
    Ok(())
}
