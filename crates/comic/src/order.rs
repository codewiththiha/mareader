//! Natural path sorting, archive junk filtering, and folder chapter outlines.

use std::cmp::Ordering;
use std::path::Path;

use mareader_pdf::{MAX_DEPTH, OutlineEntry};

const MAX_OUTLINE: usize = 4_096;
const MAX_TITLE_CHARS: usize = 200;

/// Normalises archive separators and strips leading slashes.
pub(crate) fn clean_path(raw: &str) -> Option<String> {
    let norm = raw.replace('\\', "/");
    let trimmed = norm.trim_matches('/');
    if trimmed.is_empty() || norm.ends_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        parts.push(seg);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// True when `raw` names a supported page image rather than OS metadata.
pub(crate) fn is_image_entry(raw: &str) -> bool {
    let Some(clean) = clean_path(raw) else {
        return false;
    };
    for seg in clean.split('/') {
        if seg.starts_with('.') || seg.eq_ignore_ascii_case("__macosx") {
            return false;
        }
    }
    let Some(file) = clean.rsplit('/').next() else {
        return false;
    };
    if file.eq_ignore_ascii_case("thumbs.db") || file.eq_ignore_ascii_case("desktop.ini") {
        return false;
    }
    let Some(ext) = Path::new(file).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "jpe" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff"
    )
}

/// Depth of `ComicInfo.xml` if `raw` names one (`0` at archive root).
pub(crate) fn comic_info_depth(raw: &str) -> Option<usize> {
    let clean = clean_path(raw)?;
    for seg in clean.split('/') {
        if seg.starts_with('.') || seg.eq_ignore_ascii_case("__macosx") {
            return None;
        }
    }
    let mut parts = clean.rsplit('/');
    let file = parts.next()?;
    file.eq_ignore_ascii_case("comicinfo.xml")
        .then(|| parts.count())
}

/// Natural path comparison: directory segments first, numeric runs by value.
pub(crate) fn natural_path_cmp(a: &str, b: &str) -> Ordering {
    let mut sa = a.split('/');
    let mut sb = b.split('/');
    loop {
        match (sa.next(), sb.next()) {
            (Some(pa), Some(pb)) => {
                let ord = natural_segment_cmp(pa, pb);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return a.cmp(b),
        }
    }
}

fn natural_segment_cmp(a: &str, b: &str) -> Ordering {
    let (mut ia, mut ib) = (a.as_bytes(), b.as_bytes());
    while !ia.is_empty() && !ib.is_empty() {
        let da = ia.first().is_some_and(u8::is_ascii_digit);
        let db = ib.first().is_some_and(u8::is_ascii_digit);
        if da && db {
            let (na, ra) = split_digits(ia);
            let (nb, rb) = split_digits(ib);
            let ord = cmp_digit_runs(na, nb);
            if ord != Ordering::Equal {
                return ord;
            }
            ia = ra;
            ib = rb;
        } else {
            let (ta, ra) = split_non_digits(ia);
            let (tb, rb) = split_non_digits(ib);
            let ord = cmp_folded(ta, tb);
            if ord != Ordering::Equal {
                return ord;
            }
            ia = ra;
            ib = rb;
        }
    }
    ia.len().cmp(&ib.len()).then_with(|| a.cmp(b))
}

fn split_digits(bytes: &[u8]) -> (&[u8], &[u8]) {
    let end = bytes
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(bytes.len());
    bytes.split_at(end)
}

fn split_non_digits(bytes: &[u8]) -> (&[u8], &[u8]) {
    let end = bytes
        .iter()
        .position(u8::is_ascii_digit)
        .unwrap_or(bytes.len());
    bytes.split_at(end)
}

fn cmp_digit_runs(a: &[u8], b: &[u8]) -> Ordering {
    let (ta, tb) = (trim_leading_zeros(a), trim_leading_zeros(b));
    ta.len()
        .cmp(&tb.len())
        .then_with(|| ta.cmp(tb))
        .then_with(|| a.len().cmp(&b.len()))
}

fn trim_leading_zeros(s: &[u8]) -> &[u8] {
    let nz = s.iter().position(|&c| c != b'0').unwrap_or(s.len());
    s.get(nz..).unwrap_or_default()
}

fn cmp_folded(a: &[u8], b: &[u8]) -> Ordering {
    for (&ca, &cb) in a.iter().zip(b.iter()) {
        let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

/// Builds chapter outline entries from subfolder transitions across `paths`.
pub(crate) fn folder_outline(paths: &[String]) -> Vec<OutlineEntry> {
    let dirs: Vec<Vec<&str>> = paths
        .iter()
        .map(|p| {
            let mut v: Vec<&str> = p.split('/').collect();
            v.pop();
            v
        })
        .collect();
    let common = common_prefix_len(&dirs);
    let mut out = Vec::new();
    let mut prev: &[&str] = &[];
    for (page, dir) in dirs.iter().enumerate() {
        let rel = dir.get(common..).unwrap_or_default();
        if rel == prev {
            continue;
        }
        let shared = prev
            .iter()
            .zip(rel.iter())
            .take_while(|(a, b)| a == b)
            .count();
        for (offset, name) in rel.get(shared..).unwrap_or_default().iter().enumerate() {
            if out.len() >= MAX_OUTLINE {
                return out;
            }
            let title: String = name.trim().chars().take(MAX_TITLE_CHARS).collect();
            if title.is_empty() {
                continue;
            }
            let depth = u8::try_from(shared + offset)
                .unwrap_or(u8::MAX)
                .min(MAX_DEPTH);
            out.push(OutlineEntry { title, page, depth });
        }
        prev = rel;
    }
    if out.len() <= 1 {
        return Vec::new();
    }
    out
}

fn common_prefix_len(dirs: &[Vec<&str>]) -> usize {
    let Some(first) = dirs.first() else {
        return 0;
    };
    let mut len = first.len();
    for dir in dirs.iter().skip(1) {
        len = len.min(dir.len()).min(
            first
                .iter()
                .zip(dir.iter())
                .take_while(|(a, b)| a == b)
                .count(),
        );
    }
    len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_sorts_numbers_and_skips_macos_forks() {
        assert!(is_image_entry("Vol 1/Ch 2/009.webp"));
        assert!(!is_image_entry("__MACOSX/Vol 1/._009.webp"));
        assert!(!is_image_entry("Vol 1/.DS_Store"));
        assert!(!is_image_entry("Vol 1/._001.jpg"));
        assert!(!is_image_entry("../escape.png"));

        let mut names = vec![
            "Ch 10/1.jpg".to_owned(),
            "Ch 2/10.jpg".to_owned(),
            "Ch 2/2.jpg".to_owned(),
            "Ch 1/001.jpg".to_owned(),
        ];
        names.sort_by(|a, b| natural_path_cmp(a, b));
        assert_eq!(
            names,
            ["Ch 1/001.jpg", "Ch 2/2.jpg", "Ch 2/10.jpg", "Ch 10/1.jpg"]
        );
    }

    #[test]
    fn folder_outline_drops_wrapper_root_and_tracks_chapters() {
        let paths = vec![
            "Series/Ch 01/01.jpg".to_owned(),
            "Series/Ch 01/02.jpg".to_owned(),
            "Series/Ch 02/01.jpg".to_owned(),
        ];
        let toc = folder_outline(&paths);
        assert_eq!(toc.len(), 2);
        assert_eq!(
            toc.first().map(|e| (&*e.title, e.page, e.depth)),
            Some(("Ch 01", 0, 0))
        );
        assert_eq!(
            toc.get(1).map(|e| (&*e.title, e.page, e.depth)),
            Some(("Ch 02", 2, 0))
        );
    }
}
