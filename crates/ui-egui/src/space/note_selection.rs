//! Selection and confirmation for Space's notes and bookmarks.

use crate::icons::Icon;
use crate::modal::{self, Dialog};
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent, UiCommand};
use crate::widgets;
use egui::{Context, RichText, Ui};
use mareader_engine::command::Command;
use mareader_engine::study::Action;
use mareader_library::{AiSelectionId, MarkId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Item {
    Mark(MarkId),
    Ai(AiSelectionId),
}
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Selection {
    picked: BTreeSet<Item>,
    visible: Vec<Item>,
    all: bool,
    open: Option<(Item, mareader_library::BookId)>,
    delete: Option<(Vec<Item>, bool)>,
}

impl Selection {
    pub fn begin(&mut self) {
        self.visible.clear();
        self.all = false;
    }
    pub fn visible(&mut self, id: Item) {
        self.visible.push(id);
    }
    pub fn finish(&mut self) {
        if self.all {
            self.picked.extend(self.visible.iter().copied());
        }
    }
    pub fn selected(&self, id: Item) -> bool {
        self.picked.contains(&id)
    }
    pub fn active(&self) -> bool {
        !self.picked.is_empty()
    }
    pub fn toggle(&mut self, id: Item) {
        if !self.picked.remove(&id) {
            self.picked.insert(id);
        }
    }
    pub fn ask_open(&mut self, id: Item, book: mareader_library::BookId) {
        self.open = Some((id, book));
    }
    pub fn escape(&mut self) -> bool {
        if self.open.take().is_some() || self.delete.take().is_some() {
            return true;
        }
        if self.picked.is_empty() {
            false
        } else {
            self.picked.clear();
            true
        }
    }
    fn ask(&mut self, id: Item) {
        let ids = if self.selected(id) {
            self.picked.iter().copied().collect()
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
        widgets::context_menu(hit, |ui| {
            if widgets::menu_row(ui, Icon::Book, "Show in book", None, false).clicked() {
                let command = match id {
                    Item::Mark(mark) => UiCommand::OpenSpaceNote { book, mark },
                    Item::Ai(id) => UiCommand::OpenSpaceAi { book, id },
                };
                out.push(Sent::Ui(command));
            }
            let label = if self.selected(id) {
                "Deselect"
            } else {
                "Select"
            };
            if widgets::menu_row(ui, Icon::Check, label, None, false).clicked() {
                self.toggle(id);
            }
            if widgets::menu_row(ui, Icon::List, "Select all visible", None, false).clicked() {
                self.all = true;
            }
            if self.active()
                && widgets::menu_row(ui, Icon::Close, "Clear selection", None, false).clicked()
            {
                self.picked.clear();
            }
            widgets::menu_rule(ui);
            if widgets::menu_row_danger(ui, Icon::Remove, "Delete…").clicked() {
                self.ask(id);
            }
        });
    }
    pub fn toolbar(&mut self, ui: &mut Ui, t: &Tokens) {
        if self.picked.is_empty() {
            return;
        }
        egui::Frame::new()
            .fill(t.accent_soft)
            .corner_radius(t.radius)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} selected", self.picked.len())).color(t.ink));
                    if super::look::text_button(
                        ui,
                        (Icon::Close, "Clear"),
                        "Clear selection",
                        t.ink,
                    )
                    .clicked()
                    {
                        self.picked.clear();
                    }
                    if super::look::text_button(
                        ui,
                        (Icon::Remove, "Delete selected"),
                        "Delete selected…",
                        t.danger,
                    )
                    .clicked()
                    {
                        self.delete = Some((self.picked.iter().copied().collect(), false));
                    }
                });
            });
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
        let (cancel, confirm) = draw_delete(ctx, ids.len(), sure, t);
        if confirm {
            let marks = ids
                .iter()
                .filter_map(|id| match id {
                    Item::Mark(id) => Some(*id),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let ai = ids
                .iter()
                .filter_map(|id| match id {
                    Item::Ai(id) => Some(*id),
                    _ => None,
                })
                .collect::<Vec<_>>();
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

fn draw_delete(ctx: &Context, count: usize, sure: &mut bool, t: &Tokens) -> (bool, bool) {
    let mut confirm = false;
    let mut cancel = false;
    let dialog = Dialog::new("space-delete-notes").show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 64.0).clamp(180.0, 390.0));
        modal::heading(
            ui,
            Some((Icon::Alert, t.danger)),
            "Delete selected notes?",
            None,
            t,
        );
        ui.add_space(10.0);
        ui.label(format!(
            "Remove {count} selected highlights, notes, bookmarks or saved AI results from their books?"
        ));
        ui.add_space(12.0);
        modal::buttons(ui, |ui| {
            let label = if *sure { "Are you sure?" } else { "Delete" };
            if modal::primary(ui, label, t.danger, t).clicked() {
                if *sure { confirm = true } else { *sure = true }
            }
            cancel = modal::quiet(ui, "Cancel", t).clicked();
        });
    });
    if dialog.should_close() {
        cancel = true;
    }
    (cancel, confirm)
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
        selection.picked.insert(item);
        selection.delete = Some((vec![item], true));

        assert!(selection.escape());
        assert!(selection.delete.is_none());
        assert!(selection.selected(item));
    }
}
