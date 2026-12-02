//! A large mixed shelf and long saved AI inputs for Notes stress tests.

use mareader_library::{Format, Library, NewAiSelection, NewMark, Pen, Spot};

/// Adds eight marks and four long AI answers to every existing book.
pub(crate) fn seed_notes_stress(lib: &mut Library, now: u64) {
    let books: Vec<_> = lib
        .books()
        .map(|book| (book.id, book.format, book.title.value.clone()))
        .collect();
    let source = "A long selected passage for stress-testing list truncation, search, and the AI detail flow. ".repeat(16);
    let answer = "The passage's argument develops across several connected ideas. Keep the whole response readable in its controlled presentation. ".repeat(28);
    let note = "A detailed reader note with enough text to exercise wrapping, clipping, and list-to-detail transitions. ".repeat(8);

    for (book_index, (book, format, title)) in books.into_iter().enumerate() {
        let title = format!("Stress Book {:02} · {title}", book_index + 1);
        let _ = lib.rename_book(book, &title, now + book_index as u64);
        for index in 0..8 {
            let spot = mark_spot(format, book_index, index);
            let mark = if index == 7 {
                NewMark::bookmark(format!("Chapter {} · stress", index + 1), spot)
            } else {
                NewMark::highlight(
                    format!(
                        "Stress passage {:02}-{:02}: a representative quotation from this book",
                        book_index + 1,
                        index + 1
                    ),
                    spot,
                    match index % 3 {
                        0 => Pen::Full,
                        1 => Pen::Half,
                        _ => Pen::Underline,
                    },
                    None,
                )
            };
            let at = now.saturating_add((book_index * 16 + index) as u64);
            if let Some(id) = lib.add_mark(book, mark, at)
                && index % 2 == 0
            {
                lib.set_note(id, Some(note.clone()), at + 1);
            }
        }

        for index in 0..4 {
            let item = NewAiSelection {
                skill: "simplify".into(),
                name: format!("Deep read {:02}", index + 1),
                spot: ai_spot(format, book_index, index),
                source: format!(
                    "Input {:02} for book {:02}. {source}",
                    index + 1,
                    book_index + 1
                ),
                language: Some("en".into()),
                result: format!(
                    "Answer {:02} for book {:02}. {answer}",
                    index + 1,
                    book_index + 1
                ),
                pending: false,
                by: "Stress fixture".into(),
            };
            let _ = lib.add_ai_selection(book, item, now + 1_000 + (book_index * 4 + index) as u64);
        }
    }
}

fn mark_spot(format: Format, book: usize, index: usize) -> Spot {
    match format {
        Format::Pdf | Format::Cbz | Format::Cb7 | Format::Cbr => Spot::Page {
            page: book * 11 + index + 1,
            rect: [0.08 + index as f32 * 0.01, 0.2, 0.75, 0.04],
        },
        _ => Spot::Text {
            block: book * 20 + index,
            start: 0,
            end: 48,
        },
    }
}

fn ai_spot(format: Format, book: usize, index: usize) -> Spot {
    match format {
        Format::Pdf | Format::Cbz | Format::Cb7 | Format::Cbr => Spot::Page {
            page: book * 11 + 60 + index,
            rect: [0.12, 0.24 + index as f32 * 0.02, 0.7, 0.05],
        },
        _ => Spot::Blocks {
            from: [book * 20 + 30 + index, 0],
            to: [book * 20 + 30 + index, 84],
        },
    }
}
