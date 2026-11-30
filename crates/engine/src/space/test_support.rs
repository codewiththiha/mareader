use std::path::PathBuf;

use mareader_library::{BookId, ContentId, Format, Library, Measure, Opened};

pub(super) fn book(lib: &mut Library, title: &str, content: u128) -> BookId {
    let opened = Opened {
        path: PathBuf::from(format!("/{title}.epub")),
        measure: Measure {
            content: ContentId(content),
            stamp: Default::default(),
        },
        format: Format::Epub,
        title: title.to_owned(),
        author: None,
    };
    lib.record_open(opened, 1_000)
}
