use super::*;
use crate::sample;

#[test]
fn the_sample_opens_with_its_title_and_chapters() {
    let book = Book::open(Arc::new(sample::epub(3, "Sample")), &Typography::default());
    let book = book.as_ref().ok();
    assert_eq!(book.and_then(Book::title), Some("Sample"));
    // A cover, then chapters that each start a page and fill more.
    assert!(book.is_some_and(|b| b.page_count() >= 7), "{book:?}");
}

#[test]
fn opening_previews_a_stable_spine_place_then_finishes_once() {
    let bytes = Arc::new(sample::epub(40, "Progress"));
    let typo = Typography::default();
    let full = Book::open(Arc::clone(&bytes), &typo).ok();
    assert!(full.is_some(), "sample opens");
    let Some(full) = full else {
        return;
    };
    let target_page = full.page_count() / 2;
    let anchor = full.anchor(target_page);
    assert!(anchor.is_some(), "middle page has an anchor");
    let Some(anchor) = anchor else {
        return;
    };
    let place = full.spine_place(anchor);
    assert!(place.is_some(), "middle page has a stable spine place");
    let Some(place) = place else {
        return;
    };
    let target = OpenTarget {
        page: target_page,
        place: Some(anchor),
        spine: Some(place.clone()),
        pages: full.page_count(),
    };
    let opening = OpenBook::new(Arc::clone(&bytes), &typo, Some(target));
    assert!(opening.is_ok(), "incremental opening starts");
    let Some(mut opening) = opening.ok() else {
        return;
    };
    let preview = loop {
        match opening.step() {
            Ok(OpenStep::Continue) => {}
            Ok(OpenStep::Preview(book)) => break Some(book),
            Ok(OpenStep::Complete(_)) | Err(_) => break None,
        }
    };
    assert!(
        preview.is_some(),
        "saved place is previewed before completion"
    );
    let Some(preview) = preview else {
        return;
    };
    assert!(!preview.is_complete());
    assert!(preview.page_count() < full.page_count());
    assert!(
        preview.page_count() > 10,
        "extra neighbors widen the preview"
    );
    let target_local = preview.locate_spine(&place);
    assert!(target_local.is_some(), "preview contains the saved place");
    let Some(target_local) = target_local else {
        return;
    };

    let complete = loop {
        match opening.step() {
            Ok(OpenStep::Continue) => {}
            Ok(OpenStep::Preview(_)) => {}
            Ok(OpenStep::Complete(book)) => break Some(book),
            Err(_) => break None,
        }
    };
    assert!(complete.is_some(), "the remaining spine completes");
    let Some(complete) = complete else {
        return;
    };
    assert!(complete.is_complete());
    assert_eq!(complete.locate_spine(&place), Some(target_page));
    assert!(target_local < preview.page_count());
    assert_eq!(
        preview.same_page(target_local, &complete),
        Some(target_page)
    );
}

#[test]
fn junk_is_refused() {
    assert_eq!(
        Book::open(Arc::new(b"not a zip".to_vec()), &Typography::default()).err(),
        Some(OpenError::Invalid)
    );
}

#[test]
fn a_page_draws() {
    let book = Book::open(Arc::new(sample::epub(1, "S")), &Typography::default()).ok();
    let px = book.and_then(|b| b.render(1, 0.25, [0, 0, 198, 280]));
    assert_eq!(px.map(|p| p.rgba.len()), Some(198 * 280 * 4));
}

#[test]
fn the_cover_comes_first_and_draws_in_colour() {
    let book = Book::open(Arc::new(sample::epub(1, "S")), &Typography::default()).ok();
    let px = book.and_then(|b| b.render(0, 0.25, [0, 0, 198, 280]));
    let (pixels, _) = px
        .as_ref()
        .map_or((&[][..], &[][..]), |p| p.rgba.as_chunks::<4>());
    // The sample cover is a dusk sky: plenty of saturated pixels.
    let colourful = pixels
        .iter()
        .filter(|[r, g, b, _]| r.max(g).max(b) - r.min(g).min(b) > 60)
        .count();
    assert!(colourful > 5_000, "{colourful}");
}

#[test]
fn a_retypeset_book_keeps_its_place_in_bigger_type() {
    let book = Book::open(Arc::new(sample::epub(4, "S")), &Typography::default()).ok();
    let big = Typography {
        font_size: 26.0,
        ..Typography::default()
    };
    let bigger = book.as_ref().and_then(|b| b.retypeset(&big));
    assert!(
        book.is_some() && bigger.is_some(),
        "sample opens and re-sets"
    );
    let (Some(book), Some(bigger)) = (book, bigger) else {
        return;
    };
    assert!(bigger.page_count() > book.page_count());
    assert_eq!(bigger.title(), book.title());
    let page = book.page_count() / 2;
    let anchor = book.anchor(page);
    let found = anchor.map(|a| bigger.locate(a));
    let start = found.and_then(|p| bigger.anchor(p));
    assert!(start.is_some() && start <= anchor, "{start:?} {anchor:?}");
}

#[test]
fn a_chapter_showing_the_cover_becomes_the_cover_page() {
    let Some(cover) = sample::cover_png().and_then(|b| Picture::probe(b).ok()) else {
        return assert!(sample::cover_png().is_some(), "cover encodes");
    };
    let cover = Arc::new(cover);
    let mut blocks = vec![
        Block::new(Content::Image {
            picture: cover.clone(),
            cover: false,
            width: None,
            links: Vec::new(),
        }),
        Block::text(mareader_reflow::Role::Paragraph, "text"),
    ];
    place_cover(&mut blocks, 0..2, cover.clone());
    assert_eq!(blocks.len(), 2);
    let first = blocks.first().map(|b| &b.content);
    assert!(matches!(first, Some(Content::Image { cover: true, .. })));
    // Elsewhere, it's added in front on a page of its own.
    let mut blocks = vec![Block::text(mareader_reflow::Role::Paragraph, "text")];
    place_cover(&mut blocks, 0..1, cover);
    assert_eq!(blocks.len(), 2);
    assert!(blocks.first().is_some_and(|b| b.break_before));
}

fn open(bytes: Vec<u8>, typo: &Typography) -> Option<Book> {
    Book::open(Arc::new(bytes), typo).ok()
}

fn page_of(book: &Book, title: &str) -> Option<usize> {
    let entry = book.toc().iter().find(|e| e.title == title);
    entry.map(|e| book.locate(e.at))
}

#[test]
fn the_contents_list_chapters_and_parts_where_they_are() {
    let book = open(sample::epub(3, "S"), &Typography::default());
    let toc = book.as_ref().map_or(&[][..], Book::toc);
    let listed: Vec<(&str, usize)> = toc.iter().map(|e| (e.title.as_str(), e.depth)).collect();
    assert_eq!(
        listed,
        [
            ("Chapter 1", 0),
            ("Part 1.2", 1),
            ("Chapter 2", 0),
            ("Part 2.2", 1),
            ("Chapter 3", 0),
            ("Part 3.2", 1)
        ]
    );
    // The cover takes page 0; no entry is before the one above it.
    let pages: Vec<usize> = toc
        .iter()
        .filter_map(|e| Some(book.as_ref()?.locate(e.at)))
        .collect();
    assert_eq!(pages.first(), Some(&1));
    assert!(pages.windows(2).all(|w| w.first() <= w.get(1)), "{pages:?}");
    let chapters: Vec<usize> = pages.iter().step_by(2).copied().collect();
    assert!(
        chapters.windows(2).all(|w| w.first() < w.get(1)),
        "{pages:?}"
    );
    // Each part's place is its heading, whatever the type size.
    let big = Typography {
        font_size: 30.0,
        ..Typography::default()
    };
    for typo in [Typography::default(), big] {
        let book = open(sample::epub(3, "S"), &typo);
        for part in ["Part 1.2", "Part 2.2"] {
            let at = book
                .as_ref()
                .and_then(|b| b.toc().iter().find(|e| e.title == part));
            let at = at.map(|e| e.at);
            let block = at.and_then(|a| book.as_ref()?.blocks.get(a.block));
            let text = match block.map(|b| &b.content) {
                Some(Content::Text(t)) => Some(t.text.as_str()),
                _ => None,
            };
            assert_eq!(text, Some(part));
        }
    }
}

#[test]
fn links_lead_to_their_pages_or_out_of_the_book() {
    let book = open(sample::epub(2, "S"), &Typography::default());
    assert!(book.is_some(), "open");
    let Some(book) = book else {
        return;
    };
    let links: Vec<Link> = (0..book.page_count()).flat_map(|p| book.links(p)).collect();
    let to = |page: Option<usize>| page.map(Destination::Page);
    let leads = |d: Option<Destination>| links.iter().any(|l| Some(&l.to) == d.as_ref());
    assert!(leads(to(page_of(&book, "Chapter 2"))), "{links:?}");
    assert!(leads(to(page_of(&book, "Part 1.2"))), "{links:?}");
    let web = "https://github.com/codewiththiha/mareader2".to_owned();
    assert!(leads(Some(Destination::Outside(web))), "{links:?}");
    // The boxes sit on the page, a line high.
    let (w, h) = book.page_size();
    for l in &links {
        let [x, y, lw, lh] = l.rect;
        assert!(x >= 0.0 && y >= 0.0 && x + lw <= w && y + lh <= h, "{l:?}");
        assert!(lh > 10.0 && lh < 60.0, "{l:?}");
    }
}

/// A book of `files`, stored: path, then contents; the package is
/// `OPS/p.opf`.
fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let container = "<?xml version='1.0'?><container version='1.0' \
            xmlns='urn:oasis:names:tc:opendocument:xmlns:container'><rootfiles>\
            <rootfile full-path='OPS/p.opf' media-type='application/oebps-package+xml'/>\
            </rootfiles></container>";
    let all = [
        ("mimetype", "application/epub+zip"),
        ("META-INF/container.xml", container),
    ];
    for (name, body) in all.iter().chain(files) {
        let _ = zip.start_file(*name, stored);
        let _ = zip.write_all(body.as_bytes());
    }
    zip.finish()
        .map(std::io::Cursor::into_inner)
        .unwrap_or_default()
}

#[test]
fn an_svg_cover_page_in_the_spine_shows_once() {
    let opf = "<?xml version='1.0'?><package xmlns='http://www.idpf.org/2007/opf' \
            version='3.0' unique-identifier='id'><metadata \
            xmlns:dc='http://purl.org/dc/elements/1.1/'><dc:identifier id='id'>x\
            </dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata>\
            <manifest><item id='c' href='c.svg' media-type='image/svg+xml' \
            properties='cover-image'/><item id='a' href='a.xhtml' \
            media-type='application/xhtml+xml'/><item id='n' href='n.xhtml' \
            media-type='application/xhtml+xml' properties='nav'/></manifest>\
            <spine><itemref idref='c'/><itemref idref='a'/></spine></package>";
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='600' height='800'>\
            <rect width='600' height='800' fill='teal'/></svg>";
    let page = "<html xmlns='http://www.w3.org/1999/xhtml'><body><p>Words</p></body></html>";
    let nav = "<html xmlns='http://www.w3.org/1999/xhtml' \
            xmlns:epub='http://www.idpf.org/2007/ops'><body><nav epub:type='toc'>\
            <ol><li><a href='a.xhtml'>A</a></li></ol></nav></body></html>";
    let bytes = zipped(&[
        ("OPS/p.opf", opf),
        ("OPS/c.svg", svg),
        ("OPS/a.xhtml", page),
        ("OPS/n.xhtml", nav),
    ]);
    let book = open(bytes, &Typography::default());
    let blocks = book.as_ref().map(|b| Arc::clone(b.blocks()));
    let kinds: Vec<bool> = (blocks.iter().flat_map(|b| b.iter()))
        .map(|b| matches!(b.content, Content::Image { cover: true, .. }))
        .collect();
    assert_eq!(kinds, [true, false], "{kinds:?}");
}

#[test]
fn a_book_without_contents_lists_its_headings() {
    let body = "<h1>One</h1><p>x</p><h2>Two  <em>parts</em></h2><p>y</p><h4>Deep</h4>";
    let chapter = rbook::epub::EpubChapter::unlisted("a.xhtml").xhtml_body(body);
    let bytes = Epub::builder().title("T").chapter(chapter).write().to_vec();
    let book = bytes.ok().and_then(|b| open(b, &Typography::default()));
    let toc = book.as_ref().map_or(&[][..], Book::toc);
    let listed: Vec<(&str, usize, usize)> = toc
        .iter()
        .map(|e| (e.title.as_str(), e.depth, e.at.block))
        .collect();
    assert_eq!(listed, [("One", 0, 0), ("Two parts", 1, 2), ("Deep", 3, 4)]);
}
