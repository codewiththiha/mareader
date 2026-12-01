//! EPUB session opening, cover rasters, and re-typeset demands.

use mareader_epub::OpenBook;

use super::*;

#[test]
fn a_small_epub_previews_once_then_completes() -> Out {
    let mut s = inline();
    let ticket = s.open_at(
        Source::Bytes(Arc::new(mareader_epub::sample::epub(4, "Quick"))),
        None,
        Arc::default(),
        OpenTarget::default(),
    );
    let events = until(&mut s, |event| matches!(event, Event::Preview { .. }));
    let doc = events.iter().find_map(|event| match event {
        Event::Preview { ticket: got, doc } if *got == ticket => Some(*doc),
        _ => None,
    });
    let doc = doc.ok_or("the first page was not previewed")?;
    assert!(s.get(doc).is_some_and(|entry| !entry.doc.is_complete()));
    assert_eq!(s.pending(), 0, "continuation waits for the first raster");
    s.want([key(doc, 0)]);
    assert_eq!(rendered(&s.poll(ALL)), [0]);
    let events = until(&mut s, |event| matches!(event, Event::Completed { .. }));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Completed { ticket: got, old, new }
            if *got == ticket
                && *old == doc
                && s.get(*new).is_some_and(|entry| entry.doc.is_complete())
    )));
    Ok(())
}

#[test]
fn open_progress_uses_the_latest_typography() -> Out {
    let bytes = Arc::new(mareader_epub::sample::epub(40, "Progress"));
    let current = Arc::new(Typography {
        font_size: 32.0,
        ..Typography::default()
    });
    let mut state = OpenBook::new(
        Arc::clone(&bytes),
        &Typography::default(),
        Some(OpenTarget::default()),
    )?;
    assert!(matches!(
        state.step(),
        Ok(mareader_epub::OpenStep::Preview(_))
    ));
    assert!(matches!(
        state.step(),
        Ok(mareader_epub::OpenStep::Continue)
    ));

    let ticket = 1;
    let mut session = inline();
    let mut opening = Opening::pending(
        None,
        None,
        Arc::clone(&current),
        Some(OpenTarget::default()),
    );
    opening.doc = Some(DocId(1));
    session.opening.insert(ticket, opening);
    let mut events = Vec::new();
    let out = Output::OpenProgress {
        ticket,
        state: OpenResume::Epub(Box::new(state)),
    };
    session.accept(out, &mut events);
    assert!(events.is_empty());
    let Some(OpenResume::Epub(mut state)) = session
        .opening
        .get_mut(&ticket)
        .and_then(|opening| opening.resume.take())
    else {
        return Err("the parser state was not resumed".into());
    };
    let complete = loop {
        match state.step()? {
            mareader_epub::OpenStep::Continue => {}
            mareader_epub::OpenStep::Complete(book) => break book,
            mareader_epub::OpenStep::Preview(_) => {
                return Err("the parser published a second preview".into());
            }
        }
    };
    let expected = mareader_epub::Book::open(Arc::clone(&bytes), current.as_ref())?;
    let original = mareader_epub::Book::open(bytes, &Typography::default())?;
    assert_ne!(expected.page_count(), original.page_count());
    assert_eq!(complete.page_count(), expected.page_count());
    Ok(())
}

#[test]
fn a_legacy_global_anchor_still_resumes_in_one_complete_load() -> Out {
    let mut s = inline();
    let bytes = Arc::new(mareader_epub::sample::epub(40, "Legacy"));
    let typo = Typography::default();
    let full = mareader_epub::Book::open(Arc::clone(&bytes), &typo)?;
    let page = full.page_count() / 2;
    let anchor = full.anchor(page).ok_or("no legacy anchor")?;
    let ticket = s.open_at(
        Source::Bytes(bytes),
        None,
        Arc::new(typo),
        OpenTarget {
            page,
            place: Some(anchor),
            spine: None,
            pages: full.page_count(),
        },
    );
    let events = until(&mut s, |event| {
        matches!(
            event,
            Event::Opened { ticket: got, .. } if *got == ticket
        )
    });
    let doc = events.iter().find_map(|event| match event {
        Event::Opened {
            ticket: got,
            result: Ok(doc),
        } if *got == ticket => Some(*doc),
        _ => None,
    });
    let doc = doc.ok_or("the legacy anchor did not open")?;
    let document = s.get(doc).ok_or("no opened document")?;
    assert!(document.doc.is_complete());
    assert_eq!(document.doc.locate(anchor), Some(page));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::Preview { .. }))
    );
    Ok(())
}

#[test]
fn an_epub_previews_a_stable_location_then_completes_once() -> Out {
    let mut s = inline();
    let bytes = Arc::new(mareader_epub::sample::epub(40, "Progress"));
    let typo = Typography::default();
    let full = mareader_epub::Book::open(Arc::clone(&bytes), &typo)?;
    let target_page = full.page_count() / 2;
    let anchor = full.anchor(target_page).ok_or("no target anchor")?;
    let spine = full
        .spine_place(anchor)
        .ok_or("no stable target location")?;
    let pages = full.page_count();
    let ticket = s.open_at(
        Source::Bytes(bytes),
        None,
        Arc::new(typo),
        OpenTarget {
            page: target_page,
            place: Some(anchor),
            spine: Some(spine.clone()),
            pages,
        },
    );
    let events = until(&mut s, |e| matches!(e, Event::Preview { .. }));
    let doc = events.iter().find_map(|e| match e {
        Event::Preview { ticket: t, doc } if *t == ticket => Some(*doc),
        _ => None,
    });
    let doc = doc.ok_or("the saved place was not previewed")?;
    let preview = s
        .get(doc)
        .map(|entry| Arc::clone(&entry.doc))
        .ok_or("no preview entry")?;
    assert!(!preview.is_complete());
    assert!(preview.page_count() < pages);
    let local = preview
        .locate_spine(&spine)
        .ok_or("the preview lost the saved place")?;
    assert_eq!(preview.global_page(local), target_page);
    assert_eq!(preview.global_page_count(), pages);
    let early = full
        .anchor(1)
        .and_then(|anchor| full.spine_place(anchor))
        .ok_or("no early stable location")?;
    let elsewhere = OpenTarget {
        page: target_page,
        place: None,
        spine: Some(early),
        pages,
    };
    assert_eq!(preview.target_page(&elsewhere), None);
    assert_eq!(s.pending(), 0, "continuation waits for the target raster");
    assert!(s.poll(ALL).is_empty());

    s.want([key(doc, local), key(doc, local + 1)]);
    assert_eq!(rendered(&s.poll(ALL)), [local]);
    assert_eq!(rendered(&s.poll(ALL)), [local + 1]);

    let events = until(&mut s, |e| matches!(e, Event::Completed { .. }));
    let completed = events.iter().find_map(|event| match event {
        Event::Completed {
            ticket: got,
            old,
            new,
        } if *got == ticket => Some((*old, *new)),
        _ => None,
    });
    let (old, new) = completed.ok_or("the spine did not complete")?;
    assert_eq!(old, doc);
    assert!(s.get(old).is_some());
    let complete = s.get(new).ok_or("no completed document")?;
    assert!(complete.doc.is_complete());
    assert_eq!(complete.doc.locate_spine(&spine), Some(target_page));
    assert_eq!(preview.same_page(local, &complete.doc), Some(target_page));
    Ok(())
}

#[test]
fn a_newer_retypeset_in_a_slot_replaces_the_older() -> Out {
    let mut s = inline();
    let book = open_epub(&mut s, 4)?;
    s.retypeset(book, typed(22.0), 0);
    s.retypeset(book, typed(26.0), 0);
    let mut events = until(&mut s, |e| matches!(e, Event::Retypeset { .. }));
    while s.pending() > 0 {
        events.extend(s.poll(ALL));
    }
    let swaps = swaps(&events);
    assert_eq!(swaps.len(), 1, "{swaps:?}");
    let (old, new, before) = swaps.first().copied().ok_or("no swap")?;
    assert_eq!(old, book);
    assert!(s.get(book).is_some(), "the old book stays for other panes");
    let entry = s.get(new).ok_or("no entry")?;
    assert!(entry.doc.page_count() > before);
    assert_eq!((entry.name.as_str(), entry.typo.font_size), ("Book", 26.0));
    Ok(())
}

#[test]
fn each_slot_sets_one_book_in_its_own_type() -> Out {
    let mut s = inline();
    let book = open_epub(&mut s, 4)?;
    s.retypeset(book, typed(22.0), 1);
    s.retypeset(book, typed(30.0), 2);
    let mut events = until(&mut s, |e| matches!(e, Event::Retypeset { .. }));
    while s.pending() > 0 {
        events.extend(s.poll(ALL));
    }
    let mut sizes: Vec<f32> = swaps(&events)
        .iter()
        .filter_map(|(_, new, _)| s.get(*new).map(|e| e.typo.font_size))
        .collect();
    sizes.sort_by(f32::total_cmp);
    assert_eq!(sizes, [22.0, 30.0]);
    s.retypeset(book, typed(40.0), 1);
    s.close(book);
    while s.pending() > 0 {
        assert!(s.poll(ALL).is_empty());
    }
    Ok(())
}

#[test]
fn a_book_opens_in_the_type_asked() -> Out {
    let mut s = inline();
    let small = open_epub(&mut s, 2)?;
    let bytes = Arc::new(mareader_epub::sample::epub(2, "Book"));
    let ticket = s.open(Source::Bytes(bytes), None, typed(30.0));
    let events = until(&mut s, |e| matches!(e, Event::Opened { .. }));
    let big = events.into_iter().find_map(|e| match e {
        Event::Opened { ticket: t, result } if t == ticket => result.ok(),
        _ => None,
    });
    let pages = |id| s.get(id).map_or(0, |e| e.doc.page_count());
    let big = big.ok_or("never opened")?;
    assert!(
        pages(big) > pages(small),
        "{} > {}",
        pages(big),
        pages(small)
    );
    assert_eq!(s.get(big).map(|e| e.typo.font_size), Some(30.0));
    Ok(())
}

#[test]
fn markdown_and_text_open_by_name_as_converted_books() -> Out {
    let mut s = inline();
    let md = b"# The River\n\nBoats at dawn.\n\n## The Jetty\n\nNobody asked.\n";
    let id = open_named(&mut s, Source::Bytes(Arc::new(md.to_vec())), "notes.md")?;
    let entry = s.get(id).ok_or("no entry")?;
    assert!(entry.doc.is_reflowable());
    assert_eq!(entry.name, "The River");
    let outline: Vec<(&str, u8)> = entry
        .doc
        .outline()
        .iter()
        .map(|e| (e.title.as_str(), e.depth))
        .collect();
    assert_eq!(outline, [("The River", 0), ("The Jetty", 1)]);
    let txt = b"The river ran slow and brown past the old customs house.";
    let id = open_named(&mut s, Source::Bytes(Arc::new(txt.to_vec())), "/b/War.TXT")?;
    let entry = s.get(id).ok_or("no entry")?;
    assert!(entry.doc.is_reflowable());
    assert_eq!(entry.name, "War");
    let other = open_named(&mut s, Source::Bytes(Arc::new(md.to_vec())), "notes.bin");
    assert!(other.is_err());
    Ok(())
}

#[test]
fn a_markdown_file_s_pictures_are_read_from_beside_it() -> Out {
    let dir = std::env::temp_dir().join(format!("mareader-md-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("pics"))?;
    std::fs::write(dir.join("pics/dot.png"), DOT)?;
    let md = dir.join("notes.md");
    std::fs::write(
        &md,
        "# Dots\n\n![a dot](pics/dot.png)\n\n![gone](pics/none.png)\n",
    )?;
    let mut s = inline();
    let name = md.to_string_lossy().into_owned();
    let id = open_named(&mut s, Source::Path(md), &name);
    let _ = std::fs::remove_dir_all(&dir);
    let entry = s.get(id?).ok_or("no entry")?;
    let Document::Epub { book, .. } = entry.doc.as_ref() else {
        return Err("not a book".into());
    };
    let pictures: usize = (0..book.page_count()).map(|p| book.pictures(p).len()).sum();
    assert_eq!(pictures, 1);
    Ok(())
}
