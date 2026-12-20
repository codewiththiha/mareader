//! Putting a pack's extras back onto the book they came from.

use mareader_library::{
    AiPage, AiSelection, BookId, Library, Mark, MarkId, NewAiPage, NewAiSelection, NewMark,
};

use crate::Extras;

/// What came back, for the toast that follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    pub marks: usize,
    pub notes: usize,
    pub ai: usize,
}

impl Restored {
    /// Everything put back, however counted.
    pub fn total(self) -> usize {
        self.marks
            .saturating_add(self.notes)
            .saturating_add(self.ai)
    }
}

/// Adds what `extras` holds to `book`, leaving what it already has alone.
///
/// A mark the book already carries comes back as the same mark: `add_mark`
/// folds a repeat of the same word and place into the one it has.
pub fn restore(library: &mut Library, book: BookId, extras: &Extras, wall_ms: u64) -> Restored {
    let mut done = Restored::default();
    for mark in &extras.marks {
        let Some(id) = library.add_mark(book, new_mark(mark), wall_ms) else {
            continue;
        };
        done.marks = done.marks.saturating_add(1);
        if answer_of(library, id, mark, wall_ms) {
            done.notes = done.notes.saturating_add(1);
        }
    }
    for page in &extras.ai_pages {
        if has_page(library, book, page) {
            continue;
        }
        if library.add_ai_page(book, new_page(page), wall_ms).is_some() {
            done.ai = done.ai.saturating_add(1);
        }
    }
    for pick in &extras.ai_selections {
        if has_selection(library, book, pick) {
            continue;
        }
        if library
            .add_ai_selection(book, new_selection(pick), wall_ms)
            .is_some()
        {
            done.ai = done.ai.saturating_add(1);
        }
    }
    done
}

/// A mark's answer, restyle and note; whether a note came back.
fn answer_of(library: &mut Library, id: MarkId, mark: &Mark, wall_ms: u64) -> bool {
    if let Some(gloss) = mark.gloss.value.clone() {
        library.set_gloss(id, Some(gloss), wall_ms);
    }
    if let Some(style) = mark.style.value {
        library.set_style(id, style, wall_ms);
    }
    match mark.note.value.clone() {
        Some(note) => library.set_note(id, Some(note), wall_ms),
        None => false,
    }
}

fn new_mark(mark: &Mark) -> NewMark {
    NewMark {
        kind: mark.kind,
        pen: mark.pen,
        color: mark.color,
        word: mark.word.clone(),
        context: mark.context.clone(),
        spot: mark.spot,
    }
}

fn new_page(page: &AiPage) -> NewAiPage {
    NewAiPage {
        task: page.task.clone(),
        span: page.span.clone(),
        source: page.source.clone(),
        result: page.result.clone(),
        by: page.by.clone(),
    }
}

fn new_selection(pick: &AiSelection) -> NewAiSelection {
    NewAiSelection {
        skill: pick.skill.clone(),
        name: pick.name.clone(),
        spot: pick.spot,
        source: pick.source.clone(),
        language: pick.language.clone(),
        result: pick.result.clone(),
        pending: pick.pending,
        by: pick.by.clone(),
    }
}

/// Whether this page already holds the same answer for the same text.
fn has_page(library: &Library, book: BookId, page: &AiPage) -> bool {
    library
        .ai_pages(book)
        .into_iter()
        .any(|had| had.source == page.source && had.result == page.result)
}

/// Whether this selection already holds the same answer for the same text.
fn has_selection(library: &Library, book: BookId, pick: &AiSelection) -> bool {
    library.ai_selections(book).into_iter().any(|had| {
        had.skill == pick.skill && had.source == pick.source && had.result == pick.result
    })
}
