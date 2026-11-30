//! AI dictionary mutations through the public lookup service.

use std::sync::Arc;

use mareader_dict::{Dictionaries, Query, Saved};

use crate::common::ask;

fn bare_shelf() -> (tempfile::TempDir, Dictionaries) {
    let dir = tempfile::tempdir().unwrap();
    let mut dicts = Dictionaries::default();
    dicts
        .attach(dir.path().to_owned(), Arc::new(|| {}))
        .unwrap();
    dicts.set_inline(true);
    (dir, dicts)
}

fn saved(word: &str, pos: &str, lang: &str, meaning: &str) -> Saved {
    Saved {
        word: word.into(),
        pos: pos.into(),
        lang: lang.into(),
        meaning: meaning.into(),
        ..Saved::default()
    }
}

#[test]
fn ai_edits_and_removals_update_the_service_languages() {
    let (_dir, mut dicts) = bare_shelf();
    let my = saved("run", "verb", "my", "ပြေး");
    let ru = saved("run", "verb", "ru", "бежать");
    let book = saved("book", "noun", "en", "pages bound together");
    let saved = vec![my.clone(), ru, book];
    let reply = ask(
        &mut dicts,
        Query::Remember {
            saved,
            replace: false,
        },
    );
    assert!(reply.failed.is_none());

    let mut moved = my.clone();
    moved.lang = "fr".into();
    let edit = Query::Edit {
        old: Box::new(my),
        new: Box::new(moved.clone()),
        replace: false,
    };
    let reply = ask(&mut dicts, edit);
    assert!(reply.failed.is_none());
    assert_eq!(dicts.ai_languages(), ["en", "fr", "ru"]);

    let reply = ask(
        &mut dicts,
        Query::Forget {
            saved: Box::new(moved),
        },
    );
    assert!(reply.failed.is_none());
    assert_eq!(dicts.ai_languages(), ["en", "ru"]);

    let reply = ask(
        &mut dicts,
        Query::ForgetWords {
            words: vec![("BOOK".into(), Some(" noun ".into()))],
        },
    );
    assert!(reply.failed.is_none());
    assert_eq!(dicts.ai_languages(), ["ru"]);

    let reply = ask(&mut dicts, Query::Clear { lang: "ru".into() });
    assert!(reply.failed.is_none());
    assert!(dicts.ai_languages().is_empty());
}
