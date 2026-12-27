//! Bundled backdrop pictures: the pane paper a book's pages float on.

/// One bundled picture: its option slug, picker title, and bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinBackdrop {
    pub slug: &'static str,
    pub title: &'static str,
    pub bytes: &'static [u8],
}

/// The bundled pictures, in picker order; provenance in `ATTRIBUTION.toml`.
pub const BUILTINS: &[BuiltinBackdrop] = &[
    BuiltinBackdrop {
        slug: "misty-pine",
        title: "Misty Pine",
        bytes: include_bytes!("../../../assets/backdrops/misty-pine.jpg"),
    },
    BuiltinBackdrop {
        slug: "lake-sunrise",
        title: "Lake Sunrise",
        bytes: include_bytes!("../../../assets/backdrops/lake-sunrise.jpg"),
    },
    BuiltinBackdrop {
        slug: "quiet-pier",
        title: "Quiet Pier",
        bytes: include_bytes!("../../../assets/backdrops/quiet-pier.jpg"),
    },
    BuiltinBackdrop {
        slug: "mountain-mist",
        title: "Mountain Mist",
        bytes: include_bytes!("../../../assets/backdrops/mountain-mist.jpg"),
    },
    BuiltinBackdrop {
        slug: "valley-village",
        title: "Valley Village",
        bytes: include_bytes!("../../../assets/backdrops/valley-village.jpg"),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_has_a_slug_title_and_bytes() {
        assert!(BUILTINS.len() >= 4, "at least four bundled pictures");
        for b in BUILTINS {
            assert!(!b.slug.is_empty() && !b.title.is_empty());
            assert!(b.bytes.len() > 10_000, "{}: jpeg bytes", b.slug);
            assert_eq!(&b.bytes[..3], b"\xff\xd8\xff", "{}: jpeg", b.slug);
        }
        let mut slugs: Vec<&str> = BUILTINS.iter().map(|b| b.slug).collect();
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), BUILTINS.len(), "slugs are unique");
    }
}
