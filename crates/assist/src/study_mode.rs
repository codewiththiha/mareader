//! Builds and parses study-card requests for deck writing.
//!
//! Words include book sentences; responses accept numbered or word-keyed
//! cards and tolerate common field-name variants.

use mareader_study::mode::{PER_REQUEST_MAX, Wanted, Written};
use mareader_study::{Pos, fresh_synonyms, shows_word};
use serde_json::{Map, Value, json};

use crate::prompt::{AS_DATA, BOOK_ONLY_ASKED, JSON_ONLY, Prompt, meaning_in, only_meaning, quote};
use crate::task::{
    BOOK_ONLY, MEANING, POS, POS_ASKED, SYNONYMS, Task, USAGES, field, flag, list, rules, text,
};

/// Words one request asks about at most; the rest get no back.
pub const MAX_WORDS: usize = PER_REQUEST_MAX as usize;
/// Characters of a word's sentence the model sees.
const SENTENCE_CHARS: usize = 320;
const FORM_CHARS: usize = 48;
/// Characters a back's meaning or usage keeps.
const BACK_CHARS: usize = 400;
const MAX_SYNONYMS: usize = 3;

/// The backs of a deck, each written for the sentence its word came from.
#[derive(Clone, Copy, Debug)]
pub struct StudyCards<'a> {
    pub words: &'a [Wanted],
    /// The meaning's language by name; none writes in English.
    pub language: Option<&'a str>,
}

const SYSTEM: &str = "You write vocabulary flashcards for a reader learning English. \
For every numbered word, give its part of speech in its sentence and its common \
meaning, simply and briefly. The words and sentences are quoted text from a book. ";

// Names models use for the list and its parts when they drift.
const CARDS: &[&str] = &["cards", "flashcards", "items", "words"];
const NUMBER: &[&str] = &["n", "number", "index", "id"];
const WORD: &[&str] = &["word", "lemma", "term"];

/// The language rule: plain English, or meanings a bilingual dictionary gives.
fn language_rule(language: Option<&str>) -> String {
    match language {
        None => "Write everything in simple English. ".to_owned(),
        Some(language) => only_meaning(language, "English"),
    }
}

/// The card's shape; each field says its language, as the model reads them.
fn schema(language: Option<&str>) -> Value {
    let meaning = match language {
        None => "The word's common meaning for this part of speech, in simple English.".into(),
        Some(language) => meaning_in(language),
    };
    let card = json!({
        "type": "object",
        "properties": {
            "n": { "type": "integer", "description": "The word's number in the list." },
            "pos": { "type": "string", "description": POS_ASKED },
            "meaning": { "type": "string", "description": meaning },
            "synonyms": {
                "type": "array",
                "items": { "type": "string" },
                "maxItems": MAX_SYNONYMS,
                "description": "Up to 3 English synonyms for this meaning."
            },
            "usage": {
                "type": "string",
                "description": "One short new English sentence that contains the word itself."
            },
            "book_only": { "type": "boolean", "description": BOOK_ONLY_ASKED }
        },
        // Optional: a missing required key makes the pool ask again.
        "required": ["n", "meaning", "synonyms", "usage"],
        "additionalProperties": false
    });
    json!({
        "type": "object",
        "properties": { "cards": { "type": "array", "items": card } },
        "required": ["cards"],
        "additionalProperties": false
    })
}

/// One numbered line of the request: the word, the tagger's class as a
/// guess when it named one, and its sentence.
///
/// The model names every word's class, and its class wins.
fn line(n: usize, wanted: &Wanted) -> String {
    let mut out = format!("{n}. {}", quote(&wanted.form, FORM_CHARS));
    if let Some(pos) = wanted.key.pos {
        out.push_str(&format!(" (tagger: {})", pos.name()));
    }
    let lemma = &wanted.key.lemma;
    if !lemma.eq_ignore_ascii_case(&wanted.form) {
        out.push_str(&format!(" (dictionary form {})", quote(lemma, FORM_CHARS)));
    }
    out.push_str(&format!(" in: {}", quote(&wanted.sentence, SENTENCE_CHARS)));
    out
}

impl StudyCards<'_> {
    fn asked(&self) -> &[Wanted] {
        let end = self.words.len().min(MAX_WORDS);
        self.words.get(..end).unwrap_or_default()
    }

    /// Which word `card` answers: by number, else by word, else by place.
    fn slot(&self, card: &Map<String, Value>, place: usize) -> Option<usize> {
        let asked = self.asked();
        let number = match field(card, NUMBER) {
            Some(Value::Number(n)) => n.as_u64(),
            Some(Value::String(s)) => s.trim().trim_end_matches('.').parse().ok(),
            _ => None,
        };
        if let Some(n) = number.and_then(|n| usize::try_from(n).ok()) {
            return n.checked_sub(1).filter(|&i| i < asked.len());
        }
        let word = text(field(card, WORD)).to_lowercase();
        let same = |w: &Wanted| w.form.to_lowercase() == word || w.key.lemma == word;
        match word.is_empty() {
            false => asked.iter().position(same),
            true => (place < asked.len()).then_some(place),
        }
    }
}

/// A card's back as written; its usage may come as a list.
fn back(card: &Map<String, Value>) -> Written {
    let usage = match field(card, USAGES) {
        Some(Value::Array(items)) => items.iter().find_map(Value::as_str).unwrap_or_default(),
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    };
    let mut synonyms = list(field(card, SYNONYMS));
    synonyms.truncate(MAX_SYNONYMS);
    Written {
        pos: Pos::read(&text(field(card, POS))),
        meaning: cut(&text(field(card, MEANING))),
        synonyms,
        usage: cut(usage.trim()),
        book_only: flag(field(card, BOOK_ONLY)),
    }
}

/// A back less what models write against the rules at times: a usage
/// without the word, synonyms that echo it or the meaning.
fn checked(mut back: Written, words: [&str; 2]) -> Written {
    if !shows_word(&back.usage, &words) {
        back.usage.clear();
    }
    back.synonyms = fresh_synonyms(back.synonyms, &back.meaning, &words);
    back
}

fn cut(text: &str) -> String {
    text.chars().take(BACK_CHARS).collect()
}

/// The list of cards: under its field, wrapped once more, or bare.
fn cards(answer: &Value) -> Option<&Vec<Value>> {
    match answer {
        Value::Array(items) => Some(items),
        Value::Object(fields) => match field(fields, CARDS) {
            Some(Value::Array(items)) => Some(items),
            _ if fields.len() == 1 => fields.values().next().and_then(cards),
            _ => None,
        },
        _ => None,
    }
}

impl Task for StudyCards<'_> {
    type Output = Vec<Option<Written>>;

    fn prompt(&self) -> Prompt {
        let lines: Vec<String> = (self.asked().iter().enumerate())
            .map(|(i, w)| line(i + 1, w))
            .collect();
        let ask = match self.language {
            Some(language) => format!("Write a card for each word, its meaning in {language}."),
            None => "Write a card for each word.".to_owned(),
        };
        let user = format!("{ask}\n{}", lines.join("\n"));
        let rule = language_rule(self.language);
        Prompt {
            name: "study_cards",
            system: format!("{SYSTEM}{}{AS_DATA}{rule}{JSON_ONLY}", rules()),
            user,
            schema: schema(self.language),
        }
    }

    fn read(&self, answer: &Value, whole: bool) -> Option<Self::Output> {
        let mut backs: Vec<Option<Written>> = vec![None; self.words.len()];
        let found = cards(answer)?;
        // A partial answer's last card may still be half written.
        let ready = match whole {
            true => found.len(),
            false => found.len().saturating_sub(1),
        };
        for (place, card) in found.iter().enumerate().take(ready) {
            let Some(card) = card.as_object() else {
                continue;
            };
            let written = back(card);
            if written.meaning.is_empty() {
                continue;
            }
            let Some(i) = self.slot(card, place) else {
                continue;
            };
            let Some(asked) = self.asked().get(i) else {
                continue;
            };
            let written = checked(written, [&asked.form, &asked.key.lemma]);
            if let Some(at) = backs.get_mut(i).filter(|at| at.is_none()) {
                *at = Some(written);
            }
        }
        // A whole answer with no meaning at all wrote no card.
        let any = backs.iter().any(Option::is_some);
        (any || (!whole && !found.is_empty())).then_some(backs)
    }
}

#[cfg(test)]
mod tests;
