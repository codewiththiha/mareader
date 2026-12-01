use super::*;
use crate::testing::doc;

type Out = Result<(), &'static str>;

fn raster(side: u32) -> Raster {
    Raster {
        width: side,
        height: side,
        pixels: vec![255; (side * side * 4) as usize],
    }
}

fn put(c: &mut PageCache, ctx: &Context, key: PageKey, side: u32) {
    let r = raster(side);
    c.insert(key, PageTexture::egui(ctx, key, &r), r.bytes());
}

fn key(doc: DocId, page: usize, scale: f32) -> PageKey {
    PageKey {
        doc,
        page,
        scale: Scale::covering(scale),
        part: Part::Whole,
    }
}

#[test]
fn a_stale_scale_stands_in_until_the_sharp_one_is_drawn() -> Out {
    let ctx = Context::default();
    let mut c = PageCache::default();
    let d = doc()?;
    put(&mut c, &ctx, key(d, 0, 1.0), 8);
    assert!(matches!(c.lookup(key(d, 0, 2.0)), Lookup::Stale(_)));
    c.end_frame();
    put(&mut c, &ctx, key(d, 0, 2.0), 16);
    assert!(matches!(c.lookup(key(d, 0, 2.0)), Lookup::Sharp(_)));
    c.end_frame();
    assert_eq!((c.len(), c.bytes()), (1, 16 * 16 * 4));
    Ok(())
}

#[test]
fn at_rest_cold_pages_go_and_the_pages_in_view_stay() -> Out {
    let ctx = Context::default();
    let mut c = PageCache::default();
    let d = doc()?;
    let r = raster(4);
    let big = REST_BYTES / 4;
    for page in 0..8 {
        let k = key(d, page, 1.0);
        c.insert(k, PageTexture::egui(&ctx, k, &r), big);
        c.end_frame();
    }
    assert!(matches!(c.lookup(key(d, 0, 1.0)), Lookup::Sharp(_)));
    c.rest();
    assert_eq!(c.bytes(), REST_BYTES);
    assert!(c.touch(key(d, 0, 1.0)) && c.touch(key(d, 7, 1.0)));
    assert!(!c.touch(key(d, 1, 1.0)), "the coldest went");
    Ok(())
}

#[test]
fn the_cap_evicts_cold_pages_but_never_visible_ones() -> Out {
    let ctx = Context::default();
    let one = 8 * 8 * 4;
    let mut c = PageCache::new(2 * one);
    let d = doc()?;
    for page in 0..4 {
        put(&mut c, &ctx, key(d, page, 1.0), 8);
    }
    c.end_frame();
    for page in [2, 3] {
        assert!(matches!(c.lookup(key(d, page, 1.0)), Lookup::Sharp(_)));
    }
    c.end_frame();
    assert_eq!(c.bytes(), 2 * one);
    assert!(!c.touch(key(d, 0, 1.0)), "evicted");
    for page in 4..7 {
        put(&mut c, &ctx, key(d, page, 1.0), 8);
        assert!(matches!(c.lookup(key(d, page, 1.0)), Lookup::Sharp(_)));
    }
    c.end_frame();
    assert_eq!(c.len(), 3);
    Ok(())
}

#[test]
fn forgetting_a_document_frees_all_of_it() -> Out {
    let ctx = Context::default();
    let mut c = PageCache::default();
    let d = doc()?;
    put(&mut c, &ctx, key(d, 0, 1.0), 8);
    c.fail(key(d, 1, 1.0));
    assert!(matches!(c.lookup(key(d, 1, 1.0)), Lookup::Failed));
    c.forget(d);
    assert!(c.is_empty() && c.bytes() == 0);
    assert!(matches!(c.lookup(key(d, 1, 1.0)), Lookup::Missing));
    Ok(())
}

fn tile(doc: DocId, page: usize, scale: f32, col: u8) -> PageKey {
    PageKey {
        part: Part::Tile { col, row: 0 },
        ..key(doc, page, scale)
    }
}

#[test]
fn growing_a_document_keeps_unchanged_page_textures() -> Out {
    use mareader_session::{Budget, Event, Session, Source};
    let ctx = Context::default();
    let mut c = PageCache::default();
    let mut session = Session::new(0, || {});
    let bytes = || Arc::new(mareader_pdf::sample::pdf(1, "Cache"));
    let _ = (
        session.open(Source::Bytes(bytes()), None, Default::default()),
        session.open(Source::Bytes(bytes()), None, Default::default()),
    );
    let budget = Budget {
        items: 1,
        bytes: usize::MAX,
    };
    let ids: Vec<DocId> = session
        .poll(budget)
        .into_iter()
        .chain(session.poll(budget))
        .filter_map(|e| match e {
            Event::Opened { result: Ok(id), .. } => Some(id),
            _ => None,
        })
        .collect();
    let [old, new] = ids.as_slice() else {
        return Err("the samples didn't open");
    };
    let (old, new) = (*old, *new);
    for page in 0..3 {
        put(&mut c, &ctx, key(old, page, 1.0), 8);
    }
    c.adopt(old, new, |page| (page < 2).then_some((page, page == 1)));
    assert!(c.touch(key(new, 0, 1.0)) && !c.touch(key(new, 1, 1.0)));
    assert!(matches!(c.lookup(key(new, 0, 1.0)), Lookup::Sharp(_)));
    assert!(matches!(c.lookup(key(new, 1, 1.0)), Lookup::Stale(_)));
    assert!(!c.touch(key(old, 0, 1.0)) && !c.touch(key(new, 2, 1.0)));
    put(&mut c, &ctx, key(new, 1, 1.0), 8);
    assert!(matches!(c.lookup(key(new, 1, 1.0)), Lookup::Sharp(_)) && c.len() == 2);
    Ok(())
}

#[test]
fn tiles_share_the_byte_cap_and_go_cold_first() -> Out {
    let ctx = Context::default();
    let one = 8 * 8 * 4;
    let mut c = PageCache::new(3 * one);
    let d = doc()?;
    put(&mut c, &ctx, key(d, 0, 1.0), 8);
    for col in 0..3 {
        put(&mut c, &ctx, tile(d, 0, 4.0, col), 8);
    }
    assert_eq!((c.len(), c.tiles(), c.bytes()), (1, 3, 4 * one));
    c.end_frame();
    assert!(matches!(c.lookup(key(d, 0, 1.0)), Lookup::Sharp(_)));
    assert!(c.lookup_tile(tile(d, 0, 4.0, 1)).is_some());
    c.end_frame();
    assert!(c.bytes() <= 3 * one, "{} bytes", c.bytes());
    assert!(c.touch(tile(d, 0, 4.0, 1)), "the drawn tile stays");
    Ok(())
}

#[test]
fn a_page_drawn_at_another_scale_drops_its_old_tiles() -> Out {
    let ctx = Context::default();
    let mut c = PageCache::default();
    let d = doc()?;
    put(&mut c, &ctx, tile(d, 0, 4.0, 0), 8);
    put(&mut c, &ctx, tile(d, 0, 4.0, 1), 8);
    put(&mut c, &ctx, tile(d, 0, 8.0, 0), 8);
    c.end_frame();
    assert!(c.lookup_tile(tile(d, 0, 8.0, 0)).is_some());
    c.end_frame();
    assert_eq!(c.tiles(), 1);
    put(&mut c, &ctx, key(d, 0, 1.0), 8);
    assert!(matches!(c.lookup(key(d, 0, 1.0)), Lookup::Sharp(_)));
    c.end_frame();
    assert_eq!(c.tiles(), 0);
    assert!(!c.touch(tile(d, 0, 8.0, 0)));
    Ok(())
}
