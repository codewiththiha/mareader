//! Writing a PDF's own metadata: an incremental update, so no page ever moves.
//!
//! A new `/Info` and cross-reference section append, the trailer's `/Prev`
//! points back, and no original byte moves: a bad write still opens.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_syntax::Pdf;

use crate::check;
use crate::strings::decode_text;

/// The longest title or author written, in characters.
const MAX_CHARS: usize = 200;
/// How far back the last `startxref` may sit: writers leave a little after it.
const TAIL: usize = 4096;
/// A dictionary nested deeper than this is not one we walk.
const MAX_DEPTH: usize = 32;

/// What a reader may edit in a PDF: its `/Title` and its `/Author`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub title: Option<String>,
    pub author: Option<String>,
}

impl Meta {
    /// Nothing set: a save like this would change nothing.
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.author.is_none()
    }

    /// Whether a title or author is longer than a PDF will hold.
    fn too_long(&self) -> bool {
        let long = |t: &Option<String>| t.as_ref().is_some_and(|t| t.chars().count() > MAX_CHARS);
        long(&self.title) || long(&self.author)
    }
}

/// Why a PDF was left as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    #[error("nothing was changed")]
    Empty,
    #[error("the file isn't a PDF")]
    NotPdf,
    #[error("the PDF is cut short")]
    CutShort,
    #[error("the PDF is damaged")]
    Damaged,
    #[error("the PDF is locked with a password, so it can't be written")]
    Locked,
    #[error("that text is longer than a PDF title will hold")]
    TooLong,
}

/// Reads what a PDF says about itself, without opening a single page.
pub fn read_meta(bytes: &[u8]) -> Option<Meta> {
    let pdf = Pdf::new(Arc::new(bytes.to_vec())).ok()?;
    let meta = pdf.metadata();
    Some(Meta {
        title: meta.title.as_deref().map(decode_text),
        author: meta.author.as_deref().map(decode_text),
    })
}

/// Appends the new metadata, leaving every byte already in `bytes` alone.
pub fn rewrite(bytes: &[u8], meta: &Meta) -> Result<Vec<u8>, WriteError> {
    catch_unwind(AssertUnwindSafe(|| write(bytes, meta))).unwrap_or(Err(WriteError::Damaged))
}

fn write(bytes: &[u8], meta: &Meta) -> Result<Vec<u8>, WriteError> {
    if meta.is_empty() {
        return Err(WriteError::Empty);
    }
    if meta.too_long() {
        return Err(WriteError::TooLong);
    }
    if !check::has_header(bytes) {
        return Err(WriteError::NotPdf);
    }
    if check::cut_short(bytes) {
        return Err(WriteError::CutShort);
    }
    let prev = last_startxref(bytes).ok_or(WriteError::Damaged)?;
    let trailer = trailer_at(bytes, prev).ok_or(WriteError::Damaged)?;
    if trailer.encrypted {
        return Err(WriteError::Locked);
    }
    let kept = trailer
        .info
        .and_then(|(num, generation)| read_object(bytes, num, generation))
        .map(ours_apart)
        .unwrap_or_default();
    Ok(append(bytes, meta, &trailer, prev, &kept))
}

/// The whole file, then the new object, then the new section that finds it.
fn append(
    bytes: &[u8],
    meta: &Meta,
    trailer: &Trailer<'_>,
    prev: usize,
    kept: &[(&[u8], &[u8])],
) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    // The new object takes the number the old section said was free.
    let number = trailer.size;
    let info_at = out.len();
    out.extend_from_slice(format!("{number} 0 obj\n<< ").as_bytes());
    for (key, value) in kept {
        out.extend_from_slice(key);
        out.push(b' ');
        out.extend_from_slice(value);
        out.push(b' ');
    }
    for (key, value) in [("Title", &meta.title), ("Author", &meta.author)] {
        if let Some(text) = value {
            out.extend_from_slice(format!("/{key} ").as_bytes());
            out.extend_from_slice(&text_string(text));
            out.push(b' ');
        }
    }
    out.extend_from_slice(b">>\nendobj\n");
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 1\n0000000000 65535 f\r\n{number} 1\n").as_bytes());
    // An entry is exactly twenty bytes, or a reader loses its place.
    out.extend_from_slice(format!("{info_at:010} 00000 n\r\n").as_bytes());
    let (root_num, root_gen) = trailer.root;
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {root_num} {root_gen} R /Info {number} 0 R /Prev {prev} ",
            number + 1
        )
        .as_bytes(),
    );
    if let Some(id) = trailer.id {
        out.extend_from_slice(b"/ID ");
        out.extend_from_slice(id);
        out.push(b' ');
    }
    out.extend_from_slice(format!(">>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes());
    out
}

/// The old `/Info` entries that are not the two we are about to write.
fn ours_apart<'a>(entries: Vec<(&'a [u8], &'a [u8])>) -> Vec<(&'a [u8], &'a [u8])> {
    entries
        .into_iter()
        .filter(|(key, _)| *key != b"/Title".as_slice() && *key != b"/Author".as_slice())
        .collect()
}

/// What a PDF's trailer says that an update needs.
struct Trailer<'a> {
    /// The number the old section said was free.
    size: u32,
    root: (u32, u16),
    /// The old `/Info` object, if the file had one.
    info: Option<(u32, u16)>,
    /// The file's identity, carried forward so readers still see the same file.
    id: Option<&'a [u8]>,
    encrypted: bool,
}

/// The last `startxref`'s offset: where the newest section begins.
fn last_startxref(bytes: &[u8]) -> Option<usize> {
    let from = bytes.len().saturating_sub(TAIL);
    let tail = bytes.get(from..)?;
    let at = rfind(tail, b"startxref")?;
    let mut cursor = Cursor::at(bytes, from + at + b"startxref".len());
    cursor.ws()?;
    let offset = usize::try_from(cursor.uint()?).ok()?;
    (offset < bytes.len()).then_some(offset)
}

/// The trailer that sits at `offset`, whether written as a table or a stream.
fn trailer_at(bytes: &[u8], offset: usize) -> Option<Trailer<'_>> {
    let mut cursor = Cursor::at(bytes, offset);
    cursor.ws()?;
    let entries = if cursor.eat(b"xref") {
        past_table(&mut cursor)?
    } else {
        stream_dict(&mut cursor)?
    };
    let find = |key: &[u8]| entries.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let size = u32::try_from(as_uint(find(b"/Size")?)?).ok()?;
    let root = as_reference(find(b"/Root")?)?;
    Some(Trailer {
        size,
        root,
        info: find(b"/Info").and_then(as_reference),
        id: find(b"/ID"),
        encrypted: find(b"/Encrypt").is_some(),
    })
}

/// Walks a cross-reference table's subsections to the dictionary after it.
fn past_table<'a>(cursor: &mut Cursor<'a>) -> Option<Vec<(&'a [u8], &'a [u8])>> {
    loop {
        cursor.ws()?;
        if cursor.eat(b"trailer") {
            cursor.ws()?;
            return read_dict(cursor);
        }
        let _first = cursor.uint()?;
        let count = cursor.uint()?;
        // The subsection's own line ends before the first entry begins.
        cursor.ws()?;
        for _ in 0..count {
            cursor.line()?;
        }
    }
}

/// A cross-reference stream carries the trailer's entries in its dictionary.
fn stream_dict<'a>(cursor: &mut Cursor<'a>) -> Option<Vec<(&'a [u8], &'a [u8])>> {
    let _number = cursor.uint()?;
    let _gen = cursor.uint()?;
    cursor.ws()?;
    if !cursor.eat(b"obj") {
        return None;
    }
    cursor.ws()?;
    let entries = read_dict(cursor)?;
    entries
        .iter()
        .any(|(k, _)| *k == b"/Size".as_slice())
        .then_some(entries)
}

/// Every entry in one dictionary, values as the bytes the file has for them.
fn read_dict<'a>(cursor: &mut Cursor<'a>) -> Option<Vec<(&'a [u8], &'a [u8])>> {
    read_dict_at(cursor, 0)
}

fn read_dict_at<'a>(cursor: &mut Cursor<'a>, depth: usize) -> Option<Vec<(&'a [u8], &'a [u8])>> {
    if depth > MAX_DEPTH || !cursor.eat(b"<<") {
        return None;
    }
    let b = cursor.b;
    let mut entries = Vec::new();
    loop {
        cursor.ws()?;
        if cursor.eat(b">>") {
            return Some(entries);
        }
        if cursor.peek()? != b'/' {
            return None;
        }
        let key_at = cursor.at;
        cursor.bump()?;
        cursor.name();
        let key = b.get(key_at..cursor.at)?;
        cursor.ws()?;
        let value_at = cursor.at;
        cursor.value(depth + 1)?;
        let value = b.get(value_at..cursor.at)?;
        entries.push((key, value));
    }
}

/// The dictionary of `num generation obj`, found from the file's end.
fn read_object(bytes: &[u8], num: u32, generation: u16) -> Option<Vec<(&[u8], &[u8])>> {
    let mut end = bytes.len();
    while let Some(at) = rfind(bytes.get(..end)?, b"obj") {
        end = at;
        let before = bytes.get(at.saturating_sub(32)..at)?;
        let text = String::from_utf8_lossy(before);
        let mut parts = text.split_whitespace().rev();
        let found_gen = parts.next().and_then(|g| g.parse::<u16>().ok());
        let found_num = parts.next().and_then(|n| n.parse::<u32>().ok());
        if found_num != Some(num) || found_gen != Some(generation) {
            continue;
        }
        let mut cursor = Cursor::at(bytes, at.saturating_add(3));
        cursor.ws()?;
        return read_dict(&mut cursor);
    }
    None
}

/// Where `needle` last appears in `haystack`.
fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .rev()
        .find(|&at| haystack.get(at..at.saturating_add(needle.len())) == Some(needle))
}

/// A number, however much whitespace sits before it.
fn as_uint(raw: &[u8]) -> Option<u64> {
    std::str::from_utf8(raw).ok()?.trim().parse().ok()
}

/// `12 0 R` as the two numbers it names.
fn as_reference(raw: &[u8]) -> Option<(u32, u16)> {
    let text = std::str::from_utf8(raw).ok()?;
    let mut parts = text.split_whitespace();
    let num = parts.next()?.parse().ok()?;
    let generation = parts.next()?.parse().ok()?;
    (parts.next() == Some("R")).then_some((num, generation))
}

/// A title or author as a PDF text string: literally if plain, else UTF-16BE.
fn text_string(text: &str) -> Vec<u8> {
    let plain = text.chars().all(|c| c.is_ascii() && !c.is_ascii_control());
    let mut out = Vec::with_capacity(text.len().saturating_mul(4).saturating_add(6));
    if plain {
        out.push(b'(');
        for c in text.chars() {
            if matches!(c, '(' | ')' | '\\') {
                out.push(b'\\');
            }
            out.extend_from_slice(&[c as u8]);
        }
        out.push(b')');
        return out;
    }
    out.push(b'<');
    out.extend_from_slice(b"FEFF");
    for unit in text.encode_utf16() {
        out.extend_from_slice(format!("{unit:04X}").as_bytes());
    }
    out.push(b'>');
    out
}

/// A place in the file, and the small moves a PDF's syntax asks for.
struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

/// The characters that end a name, a number or a keyword.
fn is_delimiter(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b'\0')
}

impl<'a> Cursor<'a> {
    fn at(b: &'a [u8], at: usize) -> Self {
        Self { b, at }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.at = self.at.saturating_add(1);
        Some(c)
    }

    /// Whitespace and comments: allowed between any two tokens.
    fn ws(&mut self) -> Option<()> {
        loop {
            match self.peek()? {
                c if is_space(c) => self.at = self.at.saturating_add(1),
                b'%' => {
                    while let Some(c) = self.peek() {
                        if c == b'\r' || c == b'\n' {
                            break;
                        }
                        self.at = self.at.saturating_add(1);
                    }
                }
                _ => return Some(()),
            }
        }
    }

    fn eat(&mut self, tag: &[u8]) -> bool {
        let end = self.at.saturating_add(tag.len());
        if self.b.get(self.at..end) == Some(tag) {
            self.at = end;
            true
        } else {
            false
        }
    }

    /// One unsigned integer.
    fn uint(&mut self) -> Option<u64> {
        self.ws()?;
        let from = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at = self.at.saturating_add(1);
        }
        as_uint(self.b.get(from..self.at)?)
    }

    /// Past the end of one cross-reference entry, and its line ending.
    fn line(&mut self) -> Option<()> {
        while let Some(c) = self.peek() {
            if c == b'\r' || c == b'\n' {
                break;
            }
            self.at = self.at.saturating_add(1);
        }
        if self.bump()? == b'\r' && self.peek() == Some(b'\n') {
            self.at = self.at.saturating_add(1);
        }
        Some(())
    }

    /// Past a `/Name`.
    fn name(&mut self) {
        while let Some(c) = self.peek() {
            if is_space(c) || is_delimiter(c) {
                break;
            }
            self.at = self.at.saturating_add(1);
        }
    }

    /// Past one whole value, whatever shape it takes.
    fn value(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.ws()?;
        match self.peek()? {
            b'<' if self.b.get(self.at..self.at.saturating_add(2)) == Some(b"<<") => {
                read_dict_at(self, depth).map(|_| ())
            }
            b'<' => {
                self.at = self.at.saturating_add(1);
                while let Some(c) = self.bump() {
                    if c == b'>' {
                        return Some(());
                    }
                }
                None
            }
            b'[' => {
                self.at = self.at.saturating_add(1);
                loop {
                    self.ws()?;
                    if self.eat(b"]") {
                        return Some(());
                    }
                    self.value(depth + 1)?;
                }
            }
            b'(' => self.literal(),
            b'/' => {
                self.at = self.at.saturating_add(1);
                self.name();
                Some(())
            }
            _ => {
                let mut digits = true;
                while let Some(c) = self.peek() {
                    if is_space(c) || is_delimiter(c) {
                        break;
                    }
                    digits = digits && c.is_ascii_digit();
                    self.at = self.at.saturating_add(1);
                }
                // `12 0 R` is one value: a reference, not a stray number.
                if digits {
                    let after = self.at;
                    let reference = self
                        .ws()
                        .and_then(|()| self.uint())
                        .and_then(|_| self.ws())
                        .is_some_and(|()| self.eat(b"R"));
                    if !reference {
                        self.at = after;
                    }
                }
                Some(())
            }
        }
    }

    /// Past a `(literal string)`, parentheses and escapes and all.
    fn literal(&mut self) -> Option<()> {
        if self.bump()? != b'(' {
            return None;
        }
        let mut open = 1usize;
        while let Some(c) = self.bump() {
            match c {
                b'\\' => {
                    self.bump();
                }
                b'(' => open = open.saturating_add(1),
                b')' => {
                    open = open.saturating_sub(1);
                    if open == 0 {
                        return Some(());
                    }
                }
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn fields(bytes: &[u8]) -> Option<(Option<String>, Option<String>, usize)> {
        let pdf = Pdf::new(Arc::new(bytes.to_vec())).ok()?;
        let meta = pdf.metadata();
        let title = meta.title.as_deref().map(decode_text);
        let author = meta.author.as_deref().map(decode_text);
        Some((title, author, pdf.pages().len()))
    }

    fn said(title: &str, author: &str) -> Meta {
        Meta {
            title: Some(title.to_owned()),
            author: Some(author.to_owned()),
        }
    }

    #[test]
    fn a_rewritten_pdf_reads_back_with_its_new_metadata() {
        let before = sample::pdf(3, "Sample");
        let after = rewrite(&before, &said("Middlemarch", "George Eliot")).unwrap_or_default();
        // Nothing already in the file moved: the new section is an addition.
        assert!(after.starts_with(&before));
        assert!(after.len() > before.len());
        let read = fields(&after);
        assert_eq!(
            read,
            Some((
                Some("Middlemarch".to_owned()),
                Some("George Eliot".to_owned()),
                3
            ))
        );
        // The producer the file already carried is still there.
        let producer = Pdf::new(Arc::new(after))
            .ok()
            .and_then(|pdf| pdf.metadata().producer.as_deref().map(decode_text));
        assert_eq!(producer.as_deref(), Some("mareader"));
    }

    #[test]
    fn one_field_leaves_the_other_as_it_was() {
        let before = sample::pdf(1, "Sample");
        let title_only = Meta {
            title: Some("Only a title".to_owned()),
            author: None,
        };
        let after = rewrite(&before, &title_only).unwrap_or_default();
        let read = fields(&after);
        assert_eq!(read.map(|f| f.0), Some(Some("Only a title".to_owned())));
        // A second update reads the first update's object, not the original.
        let both = rewrite(&after, &said("Both", "An Author")).unwrap_or_default();
        let read = fields(&both);
        assert_eq!(
            read.as_ref().map(|f| (f.0.clone(), f.1.clone())),
            Some((Some("Both".to_owned()), Some("An Author".to_owned())))
        );
        assert_eq!(read.map(|f| f.2), Some(1));
    }

    #[test]
    fn text_that_could_end_a_string_early_comes_back_whole() {
        let before = sample::pdf(1, "Sample");
        let awkward = said("A (B) \\ C %", "Kaung (Thiha)");
        let after = rewrite(&before, &awkward).unwrap_or_default();
        let read = fields(&after).map(|f| (f.0, f.1));
        assert_eq!(
            read,
            Some((
                Some("A (B) \\ C %".to_owned()),
                Some("Kaung (Thiha)".to_owned())
            ))
        );
    }

    #[test]
    fn a_title_in_another_script_survives() {
        let before = sample::pdf(1, "Sample");
        let burmese = said("မြန်မာစာ", "မောင်မောင်");
        let after = rewrite(&before, &burmese).unwrap_or_default();
        assert_eq!(
            fields(&after).map(|f| (f.0, f.1)),
            Some((burmese.title, burmese.author))
        );
    }

    #[test]
    fn a_locked_pdf_is_refused_not_written() {
        let before = String::from_utf8_lossy(&sample::pdf(1, "Sample")).into_owned();
        let locked = before.replace(
            "/Info 5 0 R >>",
            "/Info 5 0 R /Encrypt << /Filter /Standard /V 1 /R 2 >> >>",
        );
        assert_ne!(locked, before);
        let refused = rewrite(locked.as_bytes(), &said("Title", "Author"));
        assert_eq!(refused.err(), Some(WriteError::Locked));
    }

    #[test]
    fn a_file_that_is_not_a_pdf_is_refused() {
        let html = b"<!DOCTYPE html><html><body>Sign in</body></html>";
        assert_eq!(
            rewrite(html, &said("Title", "Author")).err(),
            Some(WriteError::NotPdf)
        );
        let before = sample::pdf(2, "Sample");
        let half = before.get(..before.len() / 2).unwrap_or_default();
        assert_eq!(
            rewrite(half, &said("Title", "Author")).err(),
            Some(WriteError::CutShort)
        );
        // A file whose section marker is gone has no trailer to read.
        let unmarked = String::from_utf8_lossy(&before).replace("startxref", "startxreX");
        assert_eq!(
            rewrite(unmarked.as_bytes(), &said("Title", "Author")).err(),
            Some(WriteError::Damaged)
        );
    }

    #[test]
    fn an_empty_edit_and_an_overlong_title_are_refused() {
        let before = sample::pdf(1, "Sample");
        assert_eq!(
            rewrite(&before, &Meta::default()).err(),
            Some(WriteError::Empty)
        );
        let long = "x".repeat(MAX_CHARS + 1);
        assert_eq!(
            rewrite(&before, &said(&long, "Author")).err(),
            Some(WriteError::TooLong)
        );
    }

    /// The sample with a cross-reference stream appended as its newest section,
    /// as a PDF 1.5 writer would have left it.
    fn streamed_trailer(before: &[u8]) -> Vec<u8> {
        let prev = last_startxref(before).unwrap_or_default();
        let Some(trailer) = trailer_at(before, prev) else {
            return before.to_vec();
        };
        let number = trailer.size;
        let (root_num, root_gen) = trailer.root;
        let info = trailer
            .info
            .map(|(num, generation)| format!(" /Info {num} {generation} R"))
            .unwrap_or_default();
        let mut out = before.to_vec();
        if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        let at = out.len();
        // One row: type 1, the offset of this very object, generation 0.
        let mut row = vec![1u8];
        row.extend_from_slice(&u32::try_from(at).unwrap_or_default().to_be_bytes());
        row.extend_from_slice(&[0, 0]);
        out.extend_from_slice(
            format!(
                "{number} 0 obj\n<< /Type /XRef /Size {} /W [1 4 2] /Index [{number} 1] \
                 /Root {root_num} {root_gen} R{info} /Prev {prev} /Length {} >>\nstream\n",
                number + 1,
                row.len()
            )
            .as_bytes(),
        );
        out.extend_from_slice(&row);
        out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
        out
    }

    #[test]
    fn a_trailer_written_as_a_stream_is_read_too() {
        let before = sample::pdf(2, "Sample");
        let streamed = streamed_trailer(&before);
        // The fixture still opens: the point is the section, not pages.
        assert_eq!(fields(&streamed).map(|f| f.2), Some(2));
        let after = rewrite(&streamed, &said("Streamed", "An Author")).unwrap_or_default();
        assert!(after.starts_with(&streamed));
        let read = fields(&after).map(|f| (f.0, f.1, f.2));
        assert_eq!(
            read,
            Some((Some("Streamed".to_owned()), Some("An Author".to_owned()), 2))
        );
        let producer = Pdf::new(Arc::new(after))
            .ok()
            .and_then(|pdf| pdf.metadata().producer.as_deref().map(decode_text));
        assert_eq!(producer.as_deref(), Some("mareader"));
    }

    #[test]
    fn what_a_file_says_is_read_back_without_opening_it() {
        let before = sample::pdf(4, "A Long Title");
        assert_eq!(
            read_meta(&before),
            Some(Meta {
                title: Some("A Long Title".to_owned()),
                author: None
            })
        );
        assert_eq!(read_meta(b"not a pdf"), None);
    }
}
