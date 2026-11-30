//! Selection and the confirmation for removing studied occurrences.

use egui::{Context, Ui};
use mareader_engine::command::Command;
use mareader_engine::space::{self, Action, Row, Scope};
use mareader_library::Library;

use super::shared::selection::{
    BarPick, MenuPick, MultiSelect, selection_menu, selection_toolbar, two_step_delete_dialog,
};
use crate::modal;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent, UiCommand};

#[derive(Default)]
pub(super) struct Selection {
    selected: MultiSelect<u128, Row>,
    delete: Option<Delete>,
}

struct Delete {
    rows: Vec<Row>,
    merged: bool,
    ai: bool,
    sure: bool,
}

impl Selection {
    pub fn begin(&mut self) {
        self.selected.begin();
    }

    pub fn visible(&mut self, row: &Row) {
        self.selected.see(row.key, row.clone());
    }

    pub fn finish(&mut self) {
        self.selected.finish();
    }

    pub fn is_selected(&self, row: &Row) -> bool {
        self.selected.contains(&row.key)
    }

    pub fn active(&self) -> bool {
        self.selected.active()
    }

    pub fn deleting(&self) -> bool {
        self.delete.is_some()
    }

    pub fn toggle(&mut self, row: &Row) {
        self.selected.toggle(row.key, row.clone());
    }

    /// Escape clears word picks before the Space route can navigate away.
    pub fn escape(&mut self) -> bool {
        if self.delete.take().is_some() {
            return true;
        }
        self.selected.clear()
    }

    pub fn ask_delete(&mut self, row: &Row, scope: Scope) {
        let rows = if self.is_selected(row) {
            self.selected.values()
        } else {
            vec![row.clone()]
        };
        self.delete = Some(Delete {
            rows,
            merged: scope == Scope::Merged,
            ai: false,
            sure: false,
        });
    }

    pub fn menu(&mut self, hit: &egui::Response, row: &Row, scope: Scope, out: &mut Commands) {
        let can_open = !row.book_ids.is_empty();
        match selection_menu(hit, self.is_selected(row), self.active(), can_open) {
            Some(MenuPick::ShowInBook) => {
                if let Some(book) = row.book_ids.first().copied() {
                    out.push(Sent::Ui(UiCommand::FindVocabInBook {
                        book,
                        word: row.word,
                        row: row.key,
                    }));
                }
            }
            Some(MenuPick::Toggle) => self.toggle(row),
            Some(MenuPick::SelectAll) => self.selected.select_all_visible(),
            Some(MenuPick::Clear) => {
                self.selected.clear();
            }
            Some(MenuPick::Delete) => self.ask_delete(row, scope),
            None => {}
        }
    }

    pub fn toolbar(&mut self, ui: &mut Ui, scope: Scope, t: &Tokens) {
        match selection_toolbar(ui, self.selected.len(), t) {
            Some(BarPick::Clear) => {
                self.selected.clear();
            }
            Some(BarPick::Delete) => {
                self.delete = Some(Delete {
                    rows: self.selected.values(),
                    merged: scope == Scope::Merged,
                    ai: false,
                    sure: false,
                });
            }
            None => {}
        }
    }

    pub fn dialog(
        &mut self,
        ctx: &Context,
        lib: &Library,
        t: &Tokens,
        out: &mut Commands,
    ) -> Option<Vec<(String, Option<String>)>> {
        let Some(delete) = &mut self.delete else {
            return None;
        };
        let (cancel, confirm) = draw_delete(ctx, delete, t);
        if cancel {
            self.delete = None;
            return None;
        }
        if !confirm {
            return None;
        }
        let delete = self.delete.take()?;
        let mut targets = Vec::new();
        for row in &delete.rows {
            let ids = if delete.merged {
                space::detail_row(lib, row.clone()).book_ids
            } else {
                row.book_ids.clone()
            };
            for book in ids {
                if !targets.contains(&(book, row.word)) {
                    targets.push((book, row.word));
                }
            }
        }
        out.push(Sent::Engine(Command::Space(Action::RemoveOccurrences(
            targets,
        ))));
        self.selected.clear();
        delete
            .ai
            .then(|| delete.rows.into_iter().map(|r| (r.lemma, r.pos)).collect())
    }
}

fn draw_delete(ctx: &Context, delete: &mut Delete, t: &Tokens) -> (bool, bool) {
    let mut sure = delete.sure;
    let subject = match delete.rows.as_slice() {
        [row] => format!("“{}”", row.lemma),
        rows => format!("{} selected items", rows.len()),
    };
    let scope = match (delete.merged, delete.rows.as_slice()) {
        (true, _) => "all linked books".to_owned(),
        (false, [row]) => row
            .books
            .first()
            .cloned()
            .unwrap_or_else(|| "the selected book".to_owned()),
        (false, _) => "the selected books".to_owned(),
    };
    let mut ai = delete.ai;
    let out = two_step_delete_dialog(
        ctx,
        "space-delete-words",
        "Delete studied words?",
        &mut sure,
        t,
        |ui, sure| {
            ui.add(
                egui::Label::new(format!(
                    "Remove {subject} and its study history from {scope}? This cannot be undone."
                ))
                .wrap(),
            );
            ui.add_space(10.0);
            let before = ai;
            modal::switch_card(
                ui,
                &mut ai,
                "Also delete from AI dictionary",
                "Removes matching meanings in all languages, even if another book uses them.",
                Some(t.danger),
                t,
            );
            if before != ai {
                *sure = false;
            }
        },
    );
    delete.ai = ai;
    delete.sure = sure;
    out
}

#[cfg(test)]
mod tests {
    use mareader_library::{LearnedBy, WordId, WordStatus};

    use super::*;

    #[test]
    fn escape_clears_word_picks_before_navigation() {
        let mut selection = Selection::default();
        selection.toggle(&Row {
            key: 1,
            word: WordId(1),
            lemma: "quick".into(),
            pos: None,
            band: 4,
            status: WordStatus::Learning,
            meaning: "fast".into(),
            context: String::new(),
            form: "quick".into(),
            books: Vec::new(),
            book_ids: Vec::new(),
            met_at: None,
            seen: 0,
            tries: 1,
            by: LearnedBy::Reactive,
            first_try: true,
            synonyms: Vec::new(),
            usages: Vec::new(),
        });
        assert!(selection.escape());
        assert!(!selection.active());
        assert!(!selection.escape());
    }
}
