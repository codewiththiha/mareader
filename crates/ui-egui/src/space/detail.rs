//! A vocabulary row growing into its details, while its dictionary answers.

mod content;

use egui::{Align, Color32, Context, Id, Layout, Rect, Sense, Stroke, UiBuilder, vec2};
use mareader_dict::{Entry, Reply, Ticket};
use mareader_engine::space::{History, Row};

use crate::theme::Tokens;
use crate::ui_command::Commands;
use crate::z_order::{self, Tier};

pub(super) struct Detail {
    row: Row,
    history: Vec<History>,
    closing: bool,
    content_height: Option<f32>,
    ticket: Option<Ticket>,
    entries: Option<Vec<Entry>>,
    failure: Option<String>,
}

impl Detail {
    pub fn new(row: Row, history: Vec<History>) -> Self {
        Self {
            row,
            history,
            closing: false,
            content_height: None,
            ticket: None,
            entries: None,
            failure: None,
        }
    }

    pub fn word(&self) -> &str {
        &self.row.lemma
    }

    pub fn ticket(&mut self, ticket: Ticket) {
        self.ticket = Some(ticket);
    }

    pub fn receive(&mut self, reply: &Reply) {
        if self.ticket != Some(reply.ticket) {
            return;
        }
        self.ticket = None;
        self.failure = reply.failed.clone();
        self.entries = Some(
            reply
                .entries
                .iter()
                .filter(|entry| entry.word.to_lowercase() == self.row.lemma.to_lowercase())
                .cloned()
                .collect(),
        );
    }

    pub fn close(&mut self) {
        self.closing = true;
    }

    /// Draws at its final size; dismissals are immediate, with no morph.
    pub fn show(&mut self, ctx: &Context, t: &Tokens, out: &mut Commands) -> bool {
        if self.closing {
            return false;
        }
        let screen = ctx.content_rect();
        let limit = vec2(
            (screen.width() - 32.0).clamp(0.0, 680.0),
            (screen.height() - 32.0).max(0.0),
        );
        let size = vec2(limit.x, self.content_height.unwrap_or(limit.y).min(limit.y));
        let rect = Rect::from_center_size(screen.center(), size);
        let area =
            z_order::area(ctx, Tier::Modal, Id::unique("space-word-detail")).fixed_pos(screen.min);
        ctx.memory_mut(|m| m.set_modal_layer(area.layer()));
        let mut close = false;
        area.show(ctx, |ui| {
            let (back, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            let alpha = if t.dark { 90 } else { 48 };
            ui.painter()
                .rect_filled(back, 0.0, Color32::from_black_alpha(alpha));
            if response.clicked()
                && !rect.contains(response.interact_pointer_pos().unwrap_or_default())
            {
                close = true;
            }
            ui.painter().rect_filled(rect, t.radius_lg, t.card);
            ui.painter().rect_stroke(
                rect,
                t.radius_lg,
                Stroke::new(1.0, t.line),
                egui::StrokeKind::Inside,
            );
            if rect.width() > 40.0 && rect.height() > 40.0 {
                let margin = if screen.width() < 500.0 { 12.0 } else { 20.0 };
                let bottom_margin = if screen.width() < 500.0 { 10.0 } else { 14.0 };
                let inner = Rect::from_min_max(
                    rect.min + vec2(margin, margin),
                    rect.max - vec2(margin, bottom_margin),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_clip_rect(inner);
                        let height_limit = (limit.y - margin - bottom_margin).max(0.0);
                        let shown = content::show(ui, self, t, inner.height(), height_limit, out);
                        close |= shown.close;
                        self.content_height =
                            Some((shown.height + margin + bottom_margin).min(limit.y));
                    },
                );
            }
        });
        if close {
            self.close();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use mareader_library::{LearnedBy, WordId, WordStatus};

    use super::*;

    fn row() -> Row {
        Row {
            key: 1,
            word: WordId(1),
            lemma: "quick".into(),
            pos: None,
            band: 4,
            status: WordStatus::Learning,
            meaning: "fast".into(),
            context: "A quick walk.".into(),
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
        }
    }

    #[test]
    fn history_repeats_book_and_date_only_when_needed() {
        let mut word = row();
        word.books = vec!["One".into()];
        word.seen = 1_792_225_800_000;
        let run = History {
            book: "One".into(),
            when: word.seen,
            answers: Vec::new(),
        };
        let mut detail = Detail::new(word, vec![run.clone()]);
        assert_eq!(content::session_title(&detail, &run), "");
        detail.history.push(run.clone());
        assert_eq!(content::session_title(&detail, &run), "Oct 17, 2026");
        detail.row.books.push("Two".into());
        assert_eq!(content::session_title(&detail, &run), "One · Oct 17, 2026");
    }

    #[test]
    fn closing_is_immediate_and_stale_replies_are_ignored() {
        let mut detail = Detail::new(row(), Vec::new());
        detail.ticket(Ticket(7));
        detail.receive(&Reply {
            ticket: Ticket(6),
            ..Reply::default()
        });
        assert!(detail.entries.is_none());
        detail.receive(&Reply {
            ticket: Ticket(7),
            ..Reply::default()
        });
        assert!(detail.entries.is_some());
        detail.close();
        assert!(detail.closing);
    }
}
