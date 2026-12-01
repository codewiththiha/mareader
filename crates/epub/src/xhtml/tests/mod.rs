use std::collections::HashMap;

use super::*;
mod blocks;
mod clips;
mod design;
mod images;
mod inline;
mod layout;
mod lists;
mod sheets;
mod sources;

use mareader_reflow::Rise;

/// In-memory images and stylesheets, keyed by absolute path.
#[derive(Default)]
struct Shelf {
    pictures: HashMap<String, Arc<Picture>>,
    sheets: HashMap<String, Arc<Stylesheet>>,
    files: HashMap<String, Arc<Vec<u8>>>,
}

impl Library for Shelf {
    fn picture(&mut self, path: &str) -> Option<Arc<Picture>> {
        self.pictures.get(path).cloned()
    }

    fn stylesheet(&mut self, path: &str) -> Option<Arc<Stylesheet>> {
        self.sheets.get(path).cloned()
    }

    fn bytes(&mut self, path: &str) -> Option<Arc<Vec<u8>>> {
        self.files.get(path).cloned()
    }

    fn data_picture(&mut self, url: &str) -> Option<Arc<Picture>> {
        href::data_url(url, usize::MAX)
            .and_then(|bytes| Picture::probe(bytes).ok())
            .map(Arc::new)
    }

    /// Clips are typed by name; everything else as unlisted.
    fn media_type(&mut self, path: &str) -> Option<String> {
        let t = match path.rsplit('.').next()? {
            "mp4" => "video/mp4",
            "webm" => "video/webm",
            "mp3" => "audio/mpeg",
            "ogg" => "audio/ogg",
            "bin" => "application/octet-stream",
            _ => return None,
        };
        Some(t.to_owned())
    }
}

const BASE: &str = "/OEBPS/text/c1.xhtml";

fn read_refs(xhtml: &str) -> (Vec<Block>, Refs) {
    let (mut out, mut refs) = (Vec::new(), Refs::default());
    read_chapter(xhtml, BASE, &mut Shelf::default(), (&mut out, &mut refs));
    (out, refs)
}

fn read_with(shelf: &mut Shelf, xhtml: &str) -> Vec<Block> {
    let mut out = Vec::new();
    read_chapter(xhtml, BASE, shelf, (&mut out, &mut Refs::default()));
    out
}

fn read(xhtml: &str) -> Vec<Block> {
    read_with(&mut Shelf::default(), xhtml)
}

fn text(b: &Block) -> Option<&Text> {
    match &b.content {
        Content::Text(t) => Some(t),
        _ => None,
    }
}

fn texts(blocks: &[Block]) -> Vec<&str> {
    blocks
        .iter()
        .filter_map(text)
        .map(|t| t.text.as_str())
        .collect()
}

fn role(b: Option<&Block>) -> Option<Role> {
    b.and_then(text).map(|t| t.role)
}

fn spans(b: Option<&Block>) -> Vec<(&str, Emphasis)> {
    let Some(t) = b.and_then(text) else {
        return Vec::new();
    };
    t.spans
        .iter()
        .filter_map(|s| Some((t.text.get(s.range.clone())?, s.emphasis)))
        .collect()
}

fn png(w: u32, h: u32) -> Option<Arc<Picture>> {
    let img = image::RgbImage::new(w, h);
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Picture::probe(out.into_inner()).ok().map(Arc::new)
}

#[test]
fn avoiding_a_break_before_holds_the_block_before() {
    let b = read(
        "<p>a</p><p>quote</p>\
             <p style='page-break-before: avoid; text-align: right'>source</p><p>c</p>",
    );
    let held: Vec<bool> = b.iter().map(|b| b.frame.keep.with_next).collect();
    assert_eq!(held, [false, true, false, false]);
}

#[test]
fn lists_indent_mark_and_tighten_their_items() {
    let b = read(
        "<p>Before</p><ul><li>one</li><li>two<ul><li>deep</li></ul></li></ul>\
             <ol start='4'><li>four<li>five</ol><p>After</p>",
    );
    assert_eq!(
        texts(&b),
        ["Before", "one", "two", "deep", "four", "five", "After"]
    );
    let frames: Vec<(f32, Option<&str>, bool)> = b
        .iter()
        .map(|b| (b.frame.inset, b.frame.marker.as_deref(), b.frame.tight))
        .collect();
    assert_eq!(
        frames,
        [
            (0.0, None, false),
            (1.6, Some("•"), false),
            (1.6, Some("•"), true),
            (3.2, Some("◦"), true),
            (1.6, Some("4."), false),
            (1.6, Some("5."), true),
            (0.0, None, false),
        ]
    );
}

#[test]
fn tables_read_rows_cells_and_heads() {
    let b = read(
        "<table><caption>Prices</caption><thead><tr><th>Item<th>Cost</thead>\
             <tbody><tr><td>Tea<td><p>3</p><p>each</p></tr>\
             <tr><td>Rice<table><tr><td>in</td><td>sacks</td></tr></table></td></tr>\
             </tbody></table><p>after</p>",
    );
    assert_eq!(texts(&b), ["Prices", "after"]);
    assert_eq!(b.first().map(|b| b.frame.align), Some(Align::Center));
    let table = b.get(1).and_then(|b| match &b.content {
        Content::Table(t) => Some(t),
        _ => None,
    });
    let rows: Vec<(Vec<&str>, bool)> = table
        .map(|t| t.rows.iter())
        .into_iter()
        .flatten()
        .map(|r| (r.cells.iter().map(|c| c.text.as_str()).collect(), r.head))
        .collect();
    assert_eq!(
        rows,
        [
            (vec!["Item", "Cost"], true),
            (vec!["Tea", "3\neach"], false),
            (vec!["Rice in sacks"], false),
        ]
    );
}

#[test]
fn rules_and_images_are_blocks_and_missing_images_show_alt() {
    let mut shelf = Shelf::default();
    if let Some(p) = png(4, 2) {
        shelf.pictures.insert("/OEBPS/images/a.png".into(), p);
    }
    let b = read_with(
        &mut shelf,
        "<p>one</p><hr/><div class='c' style='text-align:center'>\
             <img src='../images/a.png' alt='A'/></div>\
             <img src='gone.png' alt='Gone'/><img src='https://x/y.png'/>\
             <svg><image xlink:href='../images/a.png'/></svg>",
    );
    let kinds: Vec<&str> = b
        .iter()
        .map(|b| match &b.content {
            Content::Text(_) => "text",
            Content::Rule => "rule",
            Content::Space(_) => "space",
            Content::Image { .. } => "image",
            Content::Table(_) => "table",
        })
        .collect();
    assert_eq!(kinds, ["text", "rule", "image", "text", "image"]);
    assert_eq!(b.get(2).map(|b| b.frame.align), Some(Align::Center));
    let italic = Emphasis {
        italic: true,
        ..Emphasis::default()
    };
    assert_eq!(spans(b.get(3)), [("Gone", italic)]);
}

/// Block `i`'s picture, if it is one.
fn picture_of(b: &[Block], i: usize) -> Option<Arc<Picture>> {
    match &b.get(i)?.content {
        Content::Image { picture, .. } => Some(Arc::clone(picture)),
        _ => None,
    }
}

fn kinds(b: &[Block]) -> Vec<&'static str> {
    b.iter()
        .map(|b| match &b.content {
            Content::Text(_) => "text",
            Content::Rule => "rule",
            Content::Space(_) => "space",
            Content::Image { .. } => "image",
            Content::Table(_) => "table",
        })
        .collect()
}

/// Block `i`'s grid row and item.
fn cell_of(b: &[Block], i: usize) -> Option<(Arc<GridRow>, u16)> {
    b.get(i)
        .and_then(|b| b.frame.cell.clone())
        .map(|c| (c.row, c.column))
}

#[test]
fn stylesheets_style_by_tag_and_class() {
    let mut shelf = Shelf::default();
    let linked = Stylesheet::parse(
        ".it { font-style: italic } .gone { display: none }",
        "/OEBPS/css/book.css",
    );
    shelf
        .sheets
        .insert("/OEBPS/css/book.css".into(), Arc::new(linked));
    let b = read_with(
        &mut shelf,
        "<head><link rel='stylesheet' href='../css/book.css'/>\
             <style>p.c { text-align: center } span.b { font-weight: bold }</style></head>\
             <p class='c'>mid <span class='b it'>x</span></p>\
             <p class='gone'>hidden</p><p style='font-style:italic'>y</p>",
    );
    assert_eq!(texts(&b), ["mid x", "y"]);
    assert_eq!(b.first().map(|b| b.frame.align), Some(Align::Center));
    let e = |italic, bold| Emphasis {
        italic,
        bold,
        ..Emphasis::default()
    };
    assert_eq!(spans(b.first()), [(" x", e(true, true))]);
    assert_eq!(spans(b.get(1)), [("y", e(true, false))]);
}

#[test]
fn ids_mark_their_block_or_their_place_in_its_text() {
    let (_, refs) = read_refs(
        "<h1 id='top'>Title</h1><p>ab <span id='mid'>c</span></p>\
             <div id='empty'></div><p><a name='old'></a>d</p>\
             <table><tr><td id='cell'>e</td></tr></table><p id='end'></p>",
    );
    let at = |key: &str| {
        let a = refs.place(&format!("{BASE}{key}"));
        a.map(|a| (a.block, a.offset))
    };
    assert_eq!(at(""), Some((0, 0)));
    assert_eq!(at("#top"), Some((0, 0)));
    assert_eq!(at("#mid"), Some((1, 2)));
    assert_eq!(at("#empty"), Some((2, 0)));
    assert_eq!(at("#old"), Some((2, 0)));
    assert_eq!(at("#cell"), Some((3, 0)));
    // Past the last block: where the next chapter will start.
    assert_eq!(at("#end"), Some((4, 0)));
    // An unknown id falls back to its file's start.
    assert_eq!(at("#nowhere"), Some((0, 0)));
}

#[test]
fn links_mark_their_words_and_keep_where_they_lead() {
    let (blocks, refs) = read_refs(
        "<p>See <a href='c2.xhtml#n%201'>the <i>first</i> note</a> \
             or <a href='https://example.org/'>a site</a>.</p>\
             <p><a href='#top'>Back</a> <a href='javascript:x()'>run</a>\
             <a href=''>none</a></p>",
    );
    let links = |b: Option<&Block>| {
        let t = b.and_then(text);
        let words = |l: &mareader_reflow::Link| {
            let s = t.and_then(|t| t.text.get(l.range.clone()));
            (s.unwrap_or_default().to_owned(), l.target)
        };
        t.map(|t| t.links.iter().map(words).collect::<Vec<_>>())
    };
    let first = links(blocks.first()).unwrap_or_default();
    assert_eq!(first, [("the first note".into(), 0), ("a site".into(), 1)]);
    let second = links(blocks.get(1)).unwrap_or_default();
    assert_eq!(second, [("Back".into(), 2), ("run".into(), 3)]);
    let inside = |s: &str| Href::Inside(s.to_owned());
    assert_eq!(
        refs.hrefs,
        [
            inside("/OEBPS/text/c2.xhtml#n 1"),
            Href::Outside("https://example.org/".into()),
            inside(&format!("{BASE}#top")),
            Href::Outside("javascript:x()".into()),
        ]
    );
}

fn look(b: Option<&Block>) -> Option<&Look> {
    b.and_then(|b| b.frame.look.as_deref())
}

fn read_all(shelf: &mut Shelf, xhtml: &str) -> (Vec<Block>, Refs) {
    let (mut out, mut refs) = (Vec::new(), Refs::default());
    read_chapter(xhtml, BASE, shelf, (&mut out, &mut refs));
    (out, refs)
}

/// Each picture block's links: where they lead, over which share.
fn picture_links<'r>(blocks: &[Block], refs: &'r Refs) -> Vec<Vec<(&'r Href, [f32; 4])>> {
    let lead = |a: &Area| Some((refs.hrefs.get(usize::try_from(a.target).ok()?)?, a.rect));
    (blocks.iter())
        .filter_map(|b| match &b.content {
            Content::Image { links, .. } => Some(links.iter().filter_map(lead).collect()),
            _ => None,
        })
        .collect()
}

fn pictures_of(blocks: &[Block]) -> Vec<Arc<Picture>> {
    (blocks.iter())
        .filter_map(|b| match &b.content {
            Content::Image { picture, .. } => Some(Arc::clone(picture)),
            _ => None,
        })
        .collect()
}
