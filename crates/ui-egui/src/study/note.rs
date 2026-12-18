//! Minimalist surface for a highlight or standalone note: read or written.

use egui::{Align, Context, Id, Layout, Margin, Rect, RichText, ScrollArea, Ui};
use mareader_engine::command::Command;
use mareader_engine::study::Action;
use mareader_library::MarkId;

use crate::bubble::{Bubble, Side};
use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};

const WIDTH: f32 = 320.0;

/// What the note surface shows this frame.
pub struct View<'a> {
    pub mark: MarkId,
    /// The saved note, when one already exists.
    pub saved: Option<&'a str>,
    /// The draft, while writing.
    pub draft: Option<&'a mut String>,
    /// The first frame of writing: the field takes focus.
    pub fresh: bool,
    pub at: Rect,
    pub room: Rect,
}

/// Anchors the frameless growing input (or minimal read card) beside its words.
pub fn show(ctx: &Context, view: View<'_>, t: &Tokens, out: &mut Commands) -> Rect {
    let writing = view.draft.is_some();
    let bubble = Bubble {
        id: Id::unique(("study-note", view.mark, writing)),
        at: crate::focus_ring::ring_rect(view.at),
        room: view.room,
        width: WIDTH.min(view.room.width() - 32.0).max(180.0),
        margin: Margin::ZERO,
        snug: false,
        prefer: Side::Above,
    };
    let gap = crate::focus_ring::RING_GAP;
    let shown = bubble.show_bare_with_side(ctx, gap, |ui, cap, _| match view.draft {
        Some(draft) => write(
            ui,
            view.mark,
            view.saved.is_some(),
            view.fresh,
            draft,
            cap,
            out,
        ),
        None => read(ui, view.mark, view.saved.unwrap_or_default(), cap, t, out),
    });
    shown.0
}

/// Minimalist growing input with inline `->`; Cmd/Ctrl+Enter saves.
fn write(
    ui: &mut Ui,
    mark: MarkId,
    had_saved: bool,
    fresh: bool,
    draft: &mut String,
    cap: f32,
    out: &mut Commands,
) {
    let can_save = !draft.trim().is_empty() || had_saved;
    let shown = shared::growing_input(draft, Id::unique(("study-note-field", mark)))
        .hint("Write a note…")
        .send_label("Save")
        .send_shortcut(Some(save_hint()))
        .send_enabled(can_save)
        .enter_sends(false)
        .max_height((cap - 12.0).clamp(64.0, 220.0))
        .show(ui);
    if fresh {
        shown.response.request_focus();
    }
    if shown.submitted {
        out.push(Sent::Engine(Command::Study(Action::SaveNote(mark))));
    }
}

/// Frameless thin-outlined read card with Edit and Delete actions.
fn read(ui: &mut Ui, mark: MarkId, note: &str, cap: f32, t: &Tokens, out: &mut Commands) {
    let id = Id::unique(("study-note-read", mark));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ScrollArea::vertical()
            .max_height((cap - 56.0).max(52.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let text = RichText::new(note).size(t.text).color(t.ink);
                ui.add(egui::Label::new(text).wrap().selectable(true));
            });
        ui.horizontal(|ui| {
            let edit = egui::Button::image_and_text(Icon::Rename.image(ui, 13.0), "Edit")
                .frame(false)
                .image_tint_follows_text_color(true);
            if ui.add(edit).clicked() {
                out.push(Sent::Engine(Command::Study(Action::EditNote)));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if shared::small_icon_button(ui, Icon::Remove, "Delete note").clicked() {
                    out.push(Sent::Engine(Command::Study(Action::DeleteNote(mark))));
                }
            });
        });
    });
}

fn save_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘Enter"
    } else {
        "Ctrl+Enter"
    }
}
