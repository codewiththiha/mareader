//! A vocabulary row growing into its details, while its dictionary answers.

mod content;

use egui::Context;
use mareader_dict::{Entry, Reply, Ticket};
use mareader_engine::space::{History, Row};

use crate::theme::Tokens;
use crate::ui_command::Commands;

pub(super) struct Detail {
    row: Row,
    history: Vec<History>,
    closing: bool,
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

    /// The measured dialog: height hugs content, scrolling at the limit.
    pub fn show(&mut self, ctx: &Context, t: &Tokens, out: &mut Commands) -> bool {
        if self.closing {
            return false;
        }
        let margin: i8 = if ctx.content_rect().width() < 500.0 {
            12
        } else {
            20
        };
        let mut close = false;
        let modal = crate::modal::Dialog::new("space-word-detail")
            .margin(margin)
            .instant()
            .width(640.0)
            .show(ctx, |ui| {
                close = content::show(ui, self, t, f32::from(margin), out);
            });
        close |= modal.should_close();
        if close {
            self.close();
        }
        !self.closing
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
