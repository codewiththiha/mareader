//! CBZ, CB7, and CBR comic session opening, streaming, tiling, and preview.

use mareader_comic::{PREVIEW_THRESHOLD, sample};

use super::*;

#[test]
fn manga_cbz_and_solid_cb7_open_as_fixed_documents_with_metadata_and_tiles() -> Out {
    let mut s = inline();
    let cbz = Arc::new(sample::manga_cbz(8, "Wind Blade"));
    let t1 = s.open(
        Source::Bytes(cbz),
        Some("wind-blade.cbz".into()),
        Arc::default(),
    );
    let id1 = until(&mut s, |e| matches!(e, Event::Opened { .. }))
        .into_iter()
        .find_map(|e| match e {
            Event::Opened { ticket, result } if ticket == t1 => Some(result),
            _ => None,
        })
        .ok_or("cbz never opened")??;

    let entry = s.get(id1).ok_or("missing cbz entry")?;
    assert!(!entry.doc.is_reflowable());
    assert!(entry.doc.is_comic(), "pictures alone, no text to act on");
    assert!(entry.doc.right_to_left());
    assert_eq!(entry.doc.lead(), 1);
    assert_eq!(entry.doc.page_count(), 8);
    assert_eq!(entry.name, "Wind Blade");
    assert_eq!(entry.doc.outline().len(), 2);

    s.want([
        Want::Raster(PageKey {
            doc: id1,
            page: 0,
            scale: Scale::covering(8.0),
            part: Part::Tile { col: 0, row: 0 },
            clear: false,
        }),
        Want::Paper { doc: id1, page: 0 },
        Want::Text { doc: id1, page: 0 },
    ]);
    let mut batch = Vec::new();
    for _ in 0..3 {
        batch.extend(s.poll(ALL));
    }
    assert_eq!(rendered(&batch), [0]);
    assert!(
        batch
            .iter()
            .any(|e| matches!(e, Event::Paper { doc, page: 0, result: Ok(_) } if *doc == id1))
    );
    assert!(
        batch
            .iter()
            .any(|e| matches!(e, Event::Text { doc, page: 0, result: Ok(t) } if *doc == id1 && t.text.is_empty()))
    );

    let dir = tempfile::tempdir()?;
    let cb7_path = dir.path().join("odyssey.cb7");
    std::fs::write(&cb7_path, sample::cb7(10, "Solid Odyssey"))?;
    assert_eq!(
        describe(&cb7_path),
        (
            Some("Solid Odyssey".to_owned()),
            Some("Mareader Studio".to_owned())
        )
    );
    assert!(cover(&cb7_path, 160).is_some_and(|r| r.height <= 160));

    let t2 = s.open(Source::Path(cb7_path), None, Arc::default());
    let id2 = until(&mut s, |e| matches!(e, Event::Opened { .. }))
        .into_iter()
        .find_map(|e| match e {
            Event::Opened { ticket, result } if ticket == t2 => Some(result),
            _ => None,
        })
        .ok_or("cb7 never opened")??;
    let cb7_entry = s.get(id2).ok_or("missing cb7 entry")?;
    assert!(!cb7_entry.doc.is_reflowable());
    assert!(cb7_entry.doc.is_comic());
    assert_eq!(cb7_entry.doc.page_count(), 10);
    assert_eq!(cb7_entry.name, "Solid Odyssey");
    s.want([key(id2, 9), key(id2, 0)]);
    let mut cb7_batch = Vec::new();
    for _ in 0..2 {
        cb7_batch.extend(s.poll(ALL));
    }
    let mut got = rendered(&cb7_batch);
    got.sort_unstable();
    assert_eq!(got, [0, 9]);
    s.rest();
    Ok(())
}

#[test]
fn large_comic_previews_at_target_page_then_completes_after_first_raster() -> Out {
    let mut s = Session::new(1, || {});
    let pages = PREVIEW_THRESHOLD + 16;
    let target_page = pages - 4;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("omnibus.cbz");
    std::fs::write(&path, sample::cbz(pages, "Omnibus"))?;

    let ticket = s.open_at(
        Source::Path(path),
        None,
        Arc::default(),
        OpenTarget {
            page: target_page,
            ..OpenTarget::default()
        },
    );
    let preview_events = until(&mut s, |e| matches!(e, Event::Preview { .. }));
    let preview_doc = preview_events
        .iter()
        .find_map(|e| match e {
            Event::Preview { ticket: got, doc } if *got == ticket => Some(*doc),
            _ => None,
        })
        .ok_or("expected progressive comic preview")?;

    let pre = s.get(preview_doc).ok_or("missing preview entry")?.clone();
    assert!(!pre.doc.is_complete());
    assert_eq!(pre.doc.page_count(), pages);

    s.want([key(preview_doc, target_page)]);
    let render_events = until(
        &mut s,
        |e| matches!(e, Event::Rendered { key, result: Ok(_) } if key.doc == preview_doc && key.page == target_page),
    );
    assert_eq!(rendered(&render_events), [target_page]);

    let done_events = until(&mut s, |e| matches!(e, Event::Completed { .. }));
    let new_doc = done_events
        .iter()
        .find_map(|e| match e {
            Event::Completed {
                ticket: got,
                old,
                new,
            } if *got == ticket && *old == preview_doc => Some(*new),
            _ => None,
        })
        .ok_or("expected progressive comic completion")?;
    let post = s.get(new_doc).ok_or("missing completed entry")?;
    assert!(post.doc.is_complete());
    assert!(pre.doc.same_book(&post.doc));
    assert_eq!(pre.doc.same_page(target_page, &post.doc), Some(target_page));
    Ok(())
}

#[test]
fn broken_comic_extensions_surface_comic_open_errors() {
    let mut s = inline();
    for name in ["broken.cb7", "broken.cbr"] {
        let t = s.open(
            Source::Bytes(Arc::new(b"not-an-archive-stream".to_vec())),
            Some(name.into()),
            Arc::default(),
        );
        let err = until(&mut s, |e| matches!(e, Event::Opened { .. }))
            .into_iter()
            .find_map(|e| match e {
                Event::Opened {
                    ticket,
                    result: Err(err),
                } if ticket == t => Some(err),
                _ => None,
            });
        assert!(matches!(err, Some(OpenError::Comic(_))));
    }
}

#[test]
fn cbr_streams_from_path_with_describe_cover_and_tiles() -> Out {
    let mut s = inline();
    let dir = tempfile::tempdir()?;
    let cbr_path = dir.path().join("rar-chronicle.cbr");
    std::fs::write(&cbr_path, sample::manga_cbr(8, "Rar Chronicle"))?;

    assert_eq!(
        describe(&cbr_path),
        (
            Some("Rar Chronicle".to_owned()),
            Some("Mareader Studio".to_owned())
        )
    );
    assert!(cover(&cbr_path, 150).is_some_and(|r| r.height <= 150));

    let ticket = s.open(Source::Path(cbr_path), None, Arc::default());
    let id = until(&mut s, |e| matches!(e, Event::Opened { .. }))
        .into_iter()
        .find_map(|e| match e {
            Event::Opened {
                ticket: got,
                result,
            } if got == ticket => Some(result),
            _ => None,
        })
        .ok_or("cbr never opened")??;
    let entry = s.get(id).ok_or("missing cbr entry")?;
    assert!(!entry.doc.is_reflowable());
    assert!(entry.doc.right_to_left());
    assert_eq!(entry.doc.page_count(), 8);
    assert_eq!(entry.name, "Rar Chronicle");

    s.want([key(id, 7), key(id, 0)]);
    let mut batch = Vec::new();
    for _ in 0..2 {
        batch.extend(s.poll(ALL));
    }
    let mut got = rendered(&batch);
    got.sort_unstable();
    assert_eq!(got, [0, 7]);
    s.rest();
    Ok(())
}
