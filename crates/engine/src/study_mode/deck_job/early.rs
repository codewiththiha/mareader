//! Publishes an AI deck once half its back-writing requests finish.
//!
//! Early cards use AI and tagger classes; the complete deck later fills gaps
//! in the open run.

use mareader_study::mode::Classes;

use super::classes::settled;
use super::{Built, DeckJob, Stage};
use crate::study_mode::backs::Shown;

impl DeckJob {
    /// The cards written so far, once at least half of them are and some
    /// requests are still out; only ever once.
    pub fn early(&mut self) -> Option<Built> {
        let Stage::Writing { jobs, .. } = &self.stage else {
            return None;
        };
        let done = self.written.iter().flatten().count();
        let half = self.written.len().div_ceil(2);
        if self.handed || jobs.is_empty() || done < half.max(1) {
            return None;
        }
        self.handed = true;
        let pairs = self.deck.cards.iter().zip(&self.written);
        let heard = pairs.filter_map(|(card, back)| {
            let back = back.clone()?;
            let classes = Classes {
                tagger: card.key.pos,
                ai: back.pos,
                dictionary: None,
            };
            Some((Shown::written(card.clone(), Some(back)), classes))
        });
        let (cards, known) = settled(heard.collect(), &self.known);
        Some(Built {
            cards,
            found: self.deck.found,
            skipped_known: self.deck.skipped_known.saturating_add(known),
            via: self.via,
        })
    }
}
