//! Converts study and Explain answers into AI-dictionary entries.
//!
//! Existing meanings require explicit replacement; book-only terms and
//! non-Latin Explain words are excluded from English lookup.

use std::collections::HashMap;

use mareader_dict::{Reply, Saved, Ticket, language_code};
use mareader_study::Pos;
use mareader_study::mode::{Wanted, Written};

use crate::study::asking::Said;
use crate::study::state::Key;

/// Explain filings whose replies are awaited at most.
const AWAITED: usize = 16;

/// A deck card's back as the AI dictionary keeps it, under its lemma.
pub fn of_back(wanted: &Wanted, back: &Written, (by, language): (&str, &str)) -> Option<Saved> {
    let pos = back.pos.or(wanted.key.pos)?;
    let usages = Some(back.usage.trim()).filter(|u| !u.is_empty());
    let saved = Saved {
        synonyms: back.synonyms.clone(),
        usages: usages.into_iter().map(str::to_owned).collect(),
        model: by.to_owned(),
        ..entry(&wanted.key.lemma, pos, language, &back.meaning)?
    };
    (!back.book_only).then_some(saved)
}

/// An Explain answer as the AI dictionary keeps it, under the word asked;
/// none for a word lookups wouldn't read as English.
pub fn of_said(said: &Said, language: &str) -> Option<Saved> {
    if !mareader_dict::is_latin(&said.word) {
        return None;
    }
    let info = &said.info;
    let pos = Pos::read(&info.pos)?;
    let saved = Saved {
        synonyms: info.synonyms.clone(),
        usages: info.usages.clone(),
        model: said.by.clone(),
        ..entry(&said.word, pos, language, &info.meaning)?
    };
    (!info.book_only).then_some(saved)
}

/// The keyed part of an entry; none without a word or a meaning.
fn entry(word: &str, pos: Pos, language: &str, meaning: &str) -> Option<Saved> {
    let (word, meaning) = (word.trim(), meaning.trim());
    if word.is_empty() || meaning.is_empty() {
        return None;
    }
    Some(Saved {
        word: word.to_owned(),
        pos: pos.name().to_owned(),
        lang: language_code(language),
        meaning: meaning.to_owned(),
        added: crate::library::wall_ms(),
        ..Saved::default()
    })
}

/// A kept meaning that differs from a new answer; the reader may swap.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub new: Saved,
    pub kept: Saved,
}

/// Explain answers sent to the AI dictionary, and the offers raised.
#[derive(Default)]
pub struct Filing {
    sent: Vec<(Ticket, Key, Saved)>,
    offers: HashMap<Key, Offer>,
}

impl Filing {
    /// Waits for `ticket`'s reply; a newer answer drops the card's offer.
    pub fn sent(&mut self, ticket: Ticket, key: Key, saved: Saved) {
        self.offers.remove(&key);
        self.sent.retain(|(_, k, _)| *k != key);
        if self.sent.len() >= AWAITED {
            self.sent.remove(0);
        }
        self.sent.push((ticket, key, saved));
    }

    /// Takes in the replies `take` has; true when one raised an offer.
    pub fn collect(&mut self, mut take: impl FnMut(Ticket) -> Option<Reply>) -> bool {
        let mut raised = false;
        for (ticket, key, new) in std::mem::take(&mut self.sent) {
            let Some(reply) = take(ticket) else {
                self.sent.push((ticket, key, new));
                continue;
            };
            if let Some(kept) = reply.saved.into_iter().next() {
                self.offers.insert(key, Offer { new, kept });
                raised = true;
            }
        }
        raised
    }

    pub fn offer(&self, key: Key) -> Option<&Offer> {
        self.offers.get(&key)
    }

    pub fn take_offer(&mut self, key: Key) -> Option<Offer> {
        self.offers.remove(&key)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use mareader_study::WordInfo;
    use mareader_study::mode::Key as CardKey;

    use super::*;

    fn back(meaning: &str, pos: Option<Pos>) -> Written {
        Written {
            pos,
            meaning: meaning.into(),
            synonyms: vec!["quick".into()],
            usage: " A brisk walk. ".into(),
            book_only: false,
        }
    }

    fn wanted(pos: Option<Pos>) -> Wanted {
        Wanted {
            key: CardKey::new("brisk", pos),
            form: "brisker".into(),
            sentence: "The air was brisker.".into(),
            sense: None,
        }
    }

    #[test]
    fn a_back_is_kept_under_its_lemma_and_the_ai_class() {
        let who = ("Model", "Japanese");
        let written = back("lively", Some(Pos::Adjective));
        let saved = of_back(&wanted(Some(Pos::Verb)), &written, who).unwrap();
        assert_eq!(saved.word, "brisk", "the lemma, not the form read");
        assert_eq!(saved.pos, "adjective", "the AI's class wins");
        assert_eq!(saved.lang, "jp", "the packs' code");
        assert_eq!(saved.usages, ["A brisk walk."]);
        assert_eq!(saved.model, "Model");
        let tagged = of_back(&wanted(Some(Pos::Verb)), &back("x", None), who);
        assert_eq!(tagged.unwrap().pos, "verb", "else the card's own");
    }

    #[test]
    fn book_words_and_classless_or_empty_backs_stay_out() {
        let who = ("Model", "English");
        let named = Written {
            book_only: true,
            ..back("a character", Some(Pos::Noun))
        };
        assert_eq!(of_back(&wanted(None), &named, who), None);
        assert_eq!(of_back(&wanted(None), &back("lively", None), who), None);
        let blank = back("  ", Some(Pos::Noun));
        assert_eq!(of_back(&wanted(None), &blank, who), None);
    }

    fn said(pos: &str, book_only: bool) -> Said {
        let info = WordInfo {
            pos: pos.into(),
            meaning: "moving quickly".into(),
            book_only,
            ..WordInfo::default()
        };
        Said {
            info,
            by: "Model".into(),
            word: "Brisk".into(),
        }
    }

    #[test]
    fn an_explain_answer_is_kept_under_the_word_asked() {
        let saved = of_said(&said("Adjective", false), "English").unwrap();
        assert_eq!(saved.word, "Brisk");
        assert_eq!(saved.pos, "adjective");
        assert_eq!(saved.lang, "en");
        assert_eq!(of_said(&said("adjective", true), "English"), None);
        assert_eq!(of_said(&said("", false), "English"), None, "no class");
    }

    #[test]
    fn only_an_english_word_is_kept_though_its_card_shows_any() {
        let japanese = Said {
            word: "速い".into(),
            ..said("adjective", false)
        };
        assert_eq!(of_said(&japanese, "Burmese"), None, "lookups never read it");
        let accented = Said {
            word: "café".into(),
            ..said("noun", false)
        };
        assert!(of_said(&accented, "Burmese").is_some(), "Latin letters");
    }

    fn reply(saved: Vec<Saved>) -> Reply {
        Reply {
            saved,
            ..Reply::default()
        }
    }

    #[test]
    fn a_differing_kept_meaning_raises_an_offer_until_taken() {
        let mut filing = Filing::default();
        let new = of_said(&said("adjective", false), "English").unwrap();
        let kept = Saved {
            meaning: "cold and fresh".into(),
            ..new.clone()
        };
        let (key, ticket) = (Key::Loose(1), Ticket(7));
        filing.sent(ticket, key, new.clone());
        assert!(!filing.collect(|_| None), "no reply yet");
        let raised = filing.collect(|t| (t == ticket).then(|| reply(vec![kept.clone()])));
        assert!(raised);
        assert_eq!(filing.offer(key).unwrap().kept, kept);
        filing.sent(Ticket(8), key, new.clone());
        assert!(filing.offer(key).is_none(), "a newer answer drops it");
        let quiet = filing.collect(|_| Some(reply(Vec::new())));
        assert!(!quiet, "saved, no offer");
        assert!(filing.take_offer(key).is_none());
    }
}
