//! Selection and confirmation for Space's notes and bookmarks.

use egui::{Context, Ui};
use mareader_engine::command::Command;
use mareader_engine::study::Action;
use mareader_library::{AiSelectionId, MarkId};

use super::shared::selection::{
    BarPick, MenuPick, MultiSelect, selection_menu, selection_toolbar, two_step_delete_dialog,
};
use crate::icons::Icon;
use crate::modal::{self, Dialog};
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent, UiCommand};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Item {
    Mark(MarkId),
    Ai(AiSelectionId),
}

#[derive(Default)]
pub(super) struct Selection {
    picked: MultiSelect<Item, Item>,
    open: Option<(Item, mareader_library::BookId)>,
    delete: Option<(Vec<Item>, bool)>,
}

impl Selection {
    pub fn begin(&mut self) {
        self.picked.begin();
    }

    pub fn visible(&mut self, id: Item) {
        self.picked.see(id, id);
    }

    pub fn finish(&mut self) {
        self.picked.finish();
    }

    pub fn selected(&self, id: Item) -> bool {
        self.picked.contains(&id)
    }

    pub fn active(&self) -> bool {
        self.picked.active()
    }

    pub fn toggle(&mut self, id: Item) {
        self.picked.toggle(id, id);
    }

    pub fn ask_open(&mut self, id: Item, book: mareader_library::BookId) {
        self.open = Some((id, book));
    }

    pub fn escape(&mut self) -> bool {
        if self.open.take().is_some() || self.delete.take().is_some() {
            return true;
        }
        self.picked.clear()
    }

    fn ask(&mut self, id: Item) {
        let ids = if self.selected(id) {
            self.picked.values()
        } else {
            vec![id]
        };
        self.delete = Some((ids, false));
    }

    pub fn menu(
        &mut self,
        hit: &egui::Response,
        id: Item,
        book: mareader_library::BookId,
        out: &mut Commands,
    ) {
        match selection_menu(hit, self.selected(id), self.active(), true) {
            Some(MenuPick::ShowInBook) => {
                let command = match id {
                    Item::Mark(mark) => UiCommand::OpenSpaceNote { book, mark },
                    Item::Ai(id) => UiCommand::OpenSpaceAi { book, id },
                };
                out.push(Sent::Ui(command));
            }
            Some(MenuPick::Toggle) => self.toggle(id),
            Some(MenuPick::SelectAll) => self.picked.select_all_visible(),
            Some(MenuPick::Clear) => {
                self.picked.clear();
            }
            Some(MenuPick::Delete) => self.ask(id),
            None => {}
        }
    }

    pub fn toolbar(&mut self, ui: &mut Ui, t: &Tokens) {
        match selection_toolbar(ui, self.picked.len(), t) {
            Some(BarPick::Clear) => {
                self.picked.clear();
            }
            Some(BarPick::Delete) => {
                self.delete = Some((self.picked.values(), false));
            }
            None => {}
        }
    }

    pub fn dialog(&mut self, ctx: &Context, t: &Tokens, out: &mut Commands) {
        if let Some((item, book)) = self.open
            && show_in_book(ctx, item, book, t, out)
        {
            self.open = None;
            return;
        }
        if self.open.is_some() {
            return;
        }
        let Some((ids, sure)) = &mut self.delete else {
            return;
        };
        let count = ids.len();
        let (cancel, confirm) = two_step_delete_dialog(
            ctx,
            "space-delete-notes",
            "Delete selected notes?",
            sure,
            t,
            |ui, _| {
                ui.label(format!(
                    "Remove {count} selected highlights, notes, bookmarks or saved AI results from their books?"
                ));
            },
        );
        if confirm {
            let marks: Vec<_> = ids
                .iter()
                .filter_map(|id| match id {
                    Item::Mark(id) => Some(*id),
                    _ => None,
                })
                .collect();
            let ai: Vec<_> = ids
                .iter()
                .filter_map(|id| match id {
                    Item::Ai(id) => Some(*id),
                    _ => None,
                })
                .collect();
            if !marks.is_empty() {
                out.push(Sent::Engine(Command::Study(Action::Remove(marks))));
            }
            if !ai.is_empty() {
                out.push(Sent::Engine(Command::Space(
                    mareader_engine::space::Action::RemoveAiSelections(ai),
                )));
            }
            self.picked.clear();
        }
        if confirm || cancel {
            self.delete = None;
        }
    }
}

fn show_in_book(
    ctx: &Context,
    item: Item,
    book: mareader_library::BookId,
    t: &Tokens,
    out: &mut Commands,
) -> bool {
    let mut show = false;
    let mut cancel = false;
    let dialog = Dialog::new("space-show-note-in-book").show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 64.0).clamp(180.0, 390.0));
        modal::heading(
            ui,
            Some((Icon::Book, t.accent)),
            "Show in book?",
            Some("Open this saved item at its place in the book."),
            t,
        );
        ui.add_space(12.0);
        modal::buttons(ui, |ui| {
            show = modal::primary(ui, "Show in book", t.accent, t).clicked();
            cancel = modal::quiet(ui, "Cancel", t).clicked();
        });
    });
    if dialog.should_close() {
        cancel = true;
    }
    if show {
        out.push(Sent::Ui(match item {
            Item::Mark(mark) => UiCommand::OpenSpaceNote { book, mark },
            Item::Ai(id) => UiCommand::OpenSpaceAi { book, id },
        }));
    }
    show || cancel
}

#[cfg(test)]
mod tests {
    use mareader_library::{BookId, MarkId};

    use super::{Item, Selection};

    #[test]
    fn escape_cancels_show_in_book_without_navigating() {
        let mut selection = Selection::default();
        selection.ask_open(Item::Mark(MarkId(7)), BookId(3));

        assert!(selection.escape());
        assert!(selection.open.is_none());
        assert!(!selection.escape());
    }

    #[test]
    fn escape_cancels_delete_but_keeps_the_selection() {
        let mut selection = Selection::default();
        let item = Item::Mark(MarkId(7));
        selection.toggle(item);
        selection.delete = Some((vec![item], true));

        assert!(selection.escape());
        assert!(selection.delete.is_none());
        assert!(selection.selected(item));
    }
}
