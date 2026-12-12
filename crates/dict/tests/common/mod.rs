use std::path::Path;
use std::sync::Arc;

use mareader_dict::{Dictionaries, PACKS, Pack, Query, Reply, build, db_file};

pub(crate) fn pack(id: &str) -> &'static Pack {
    PACKS.iter().find(|p| p.id == id).unwrap()
}

/// A pack cut down for a test. The rows of `en-ru.parquet` are copied
/// whole from `wiktionary-en-ru` at the commit `packs.rs` pins, so the
/// shapes the tests read are the shapes the download holds.
pub(crate) fn fixture(name: &str) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    root.join("tests/fixtures").join(name)
}

pub(crate) fn bare_ai_shelf() -> (tempfile::TempDir, Dictionaries) {
    let dir = tempfile::tempdir().unwrap();
    let mut dicts = Dictionaries::default();
    dicts
        .attach(dir.path().to_owned(), Arc::new(|| {}))
        .unwrap();
    dicts.set_inline(true);
    (dir, dicts)
}

pub(crate) fn shelf() -> (tempfile::TempDir, Dictionaries) {
    let (dir, mut dicts) = bare_ai_shelf();
    for (file, id) in [
        ("en-my.parquet", "mcfnlp-en-my"),
        ("en-fr.parquet", "wiktionary-en-fr"),
    ] {
        build(&fixture(file), &db_file(dir.path(), pack(id))).unwrap();
    }
    dicts
        .attach(dir.path().to_owned(), Arc::new(|| {}))
        .unwrap();
    dicts.set_inline(true);
    (dir, dicts)
}

/// A shelf holding the French and Russian packs, for a Cyrillic pair.
pub(crate) fn russian_shelf() -> (tempfile::TempDir, Dictionaries) {
    let (dir, mut dicts) = bare_ai_shelf();
    for (file, id) in [
        ("en-fr.parquet", "wiktionary-en-fr"),
        ("en-ru.parquet", "wiktionary-en-ru"),
    ] {
        build(&fixture(file), &db_file(dir.path(), pack(id))).unwrap();
    }
    dicts
        .attach(dir.path().to_owned(), Arc::new(|| {}))
        .unwrap();
    dicts.set_inline(true);
    (dir, dicts)
}

pub(crate) fn ask(dicts: &mut Dictionaries, query: Query) -> Reply {
    let ticket = dicts.ask(query);
    let (_, mut replies) = dicts.poll();
    assert_eq!(replies.len(), 1);
    let reply = replies.remove(0);
    assert_eq!(reply.ticket, ticket);
    reply
}
