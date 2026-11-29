//! Made-up studied words in the first books, so shots and tests fill Space.

use mareader_library::{BookId, LearnedBy, Library, MeaningBy, NewWord, RecallAnswer, WordStatus};

const DAY_MS: u64 = 86_400_000;
/// Taken in turn, so every tab has words.
const STATUSES: [WordStatus; 3] = [
    WordStatus::Memorized,
    WordStatus::Learning,
    WordStatus::Missed,
];

/// Lemma, class, band, the book's sentence and the meaning.
const WORDS: [(&str, &str, u8, &str, &str); 8] = [
    (
        "lintel",
        "noun",
        5,
        "He ducked beneath the lintel of the low door.",
        "a beam across the top of a door or window",
    ),
    (
        "gaunt",
        "adjective",
        4,
        "The gaunt hound watched from the porch, its ears raised toward the distant road, where the last light of evening fell across the fields and the wind carried the sound of a cart making its slow way home; even after the bells had faded, it remained there patiently, waiting for a familiar footstep at the gate.",
        "very thin, as from hunger or age",
    ),
    (
        "ponder",
        "verb",
        3,
        "She paused to ponder the letter once more.",
        "to think about something carefully",
    ),
    (
        "arcane",
        "adjective",
        6,
        "The rules of the guild were arcane to outsiders.",
        "known or understood by very few",
    ),
    (
        "brusquely",
        "adverb",
        5,
        "He answered brusquely and turned away.",
        "in a short, abrupt and rude way",
    ),
    (
        "tenuous",
        "adjective",
        5,
        "Their claim to the house was tenuous at best.",
        "very weak or slight",
    ),
    (
        "forage",
        "verb",
        4,
        "Crows forage along the river after rain.",
        "to search widely for food",
    ),
    (
        "reverie",
        "noun",
        6,
        "A knock on the door broke her reverie.",
        "a state of pleasant, dreamy thought",
    ),
];

/// Who wrote the meanings, in turn; older rows don't say.
const ARCANE_SYNONYMS: [&str; 12] = [
    "obscure",
    "esoteric",
    "mysterious",
    "enigmatic",
    "recondite",
    "abstruse",
    "specialized",
    "cryptic",
    "secretive",
    "opaque",
    "mystifying",
    "little-known",
];
const WRITERS: [Option<MeaningBy>; 3] = [Some(MeaningBy::Dictionary), Some(MeaningBy::Ai), None];

/// Terms with varied labels and definition lengths for masonry screenshots.
const MASONRY_WORDS: [(&str, &str, u8, &str); 24] = [
    (
        "counterproductive",
        "adjective",
        6,
        "Having the opposite of the desired effect; an action that makes a problem harder to solve rather than bringing the intended result.",
    ),
    (
        "petrichor",
        "noun",
        6,
        "The pleasant earthy smell after rain falls on dry ground.",
    ),
    (
        "serendipity",
        "noun",
        6,
        "The chance occurrence of useful or delightful discoveries while looking for something else, often through curiosity and good fortune.",
    ),
    (
        "meticulous",
        "adjective",
        5,
        "Showing great care about small details and accuracy.",
    ),
    (
        "ephemeral",
        "adjective",
        5,
        "Lasting for a very short time; fleeting, like a brief color in the evening sky.",
    ),
    (
        "quixotic",
        "adjective",
        6,
        "Extremely idealistic in a way that is unrealistic or unlikely to succeed.",
    ),
    (
        "luminous",
        "adjective",
        4,
        "Giving off or reflecting a soft, steady light.",
    ),
    (
        "obfuscate",
        "verb",
        6,
        "To make an idea or statement difficult to understand, especially by using unnecessarily complicated language.",
    ),
    (
        "resilient",
        "adjective",
        5,
        "Able to recover after difficulty, pressure, or change.",
    ),
    (
        "mellifluous",
        "adjective",
        6,
        "Pleasantly smooth and musical to hear, especially when describing a voice or a carefully phrased sentence.",
    ),
    (
        "taciturn",
        "adjective",
        6,
        "Quiet and reserved, often speaking only when there is something important to say.",
    ),
    (
        "ubiquitous",
        "adjective",
        6,
        "Present or found in many places at once; seemingly encountered wherever one goes.",
    ),
    (
        "sonder",
        "noun",
        6,
        "The awareness that every stranger has a life as vivid and complicated as one's own.",
    ),
    (
        "ambivalent",
        "adjective",
        6,
        "Having mixed feelings that pull in different directions about the same choice or person.",
    ),
    (
        "halcyon",
        "adjective",
        6,
        "Calm, happy, and peaceful, often remembered as a time before later difficulties arrived.",
    ),
    ("lucid", "adjective", 4, "Clear and easy to understand."),
    (
        "juxtapose",
        "verb",
        6,
        "To place two things close together so their differences or similarities become easier to notice.",
    ),
    (
        "ineffable",
        "adjective",
        6,
        "Too remarkable, powerful, or beautiful to be fully expressed in ordinary words.",
    ),
    (
        "pragmatic",
        "adjective",
        5,
        "Focused on practical results and workable choices rather than abstract ideals.",
    ),
    (
        "resplendent",
        "adjective",
        6,
        "Impressive and brilliant in appearance, often because of rich colors or reflected light.",
    ),
    (
        "voracious",
        "adjective",
        6,
        "Eager to consume a great amount, especially food, books, or information.",
    ),
    (
        "disparate",
        "adjective",
        6,
        "Made up of very different kinds of things that do not naturally belong together.",
    ),
    (
        "equanimity",
        "noun",
        6,
        "A calm and even state of mind maintained through pressure, uncertainty, or sudden change.",
    ),
    (
        "whimsical",
        "adjective",
        5,
        "Playfully unusual or imaginative, as if guided by a sudden and charming idea.",
    ),
];

/// Studies the words in the first three books; how many were kept.
///
/// Statuses take turns, every other word was recalled, and the first two
/// are met again in a second book, so every tab, scope and stat has rows.
/// With no book there is nowhere to keep them.
pub(crate) fn seed(model: &mut Library, now_ms: u64) -> usize {
    let books: Vec<BookId> = model.books().take(3).map(|b| b.id).collect();
    let mut kept = 0;
    for (i, &(lemma, pos, band, context, meaning)) in WORDS.iter().enumerate() {
        let recalled = i % 2 == 1;
        let new = NewWord {
            lemma: lemma.to_owned(),
            pos: Some(pos.to_owned()),
            band,
            form: lemma.to_owned(),
            context: context.to_owned(),
            spot: None,
            meaning: meaning.to_owned(),
            meaning_by: WRITERS.get(i % WRITERS.len()).copied().flatten(),
            by: if recalled {
                LearnedBy::Reactive
            } else {
                LearnedBy::Proactive
            },
            status: STATUSES
                .get(i % STATUSES.len())
                .copied()
                .unwrap_or_default(),
            tries: if lemma == "gaunt" {
                3
            } else if recalled {
                1 + (i % 3) as u8
            } else {
                0
            },
            first_try: recalled && i.is_multiple_of(3),
            answers: match lemma {
                "arcane" => vec![RecallAnswer {
                    text: "known by very few".into(),
                    verdict: "Correct".into(),
                    feedback: "That fits the sentence.".into(),
                }],
                "gaunt" => vec![
                    RecallAnswer {
                        text: "hungry".into(),
                        verdict: "Wrong".into(),
                        feedback: "That describes a cause, not the appearance.".into(),
                    },
                    RecallAnswer {
                        text: "very thin".into(),
                        verdict: "Close".into(),
                        feedback: "Thin and worn in appearance.".into(),
                    },
                    RecallAnswer {
                        text: "thin and worn".into(),
                        verdict: "Correct".into(),
                        feedback: "Yes, that captures the appearance.".into(),
                    },
                ],
                _ => Vec::new(),
            },
            synonyms: match lemma {
                "arcane" => ARCANE_SYNONYMS.iter().map(|word| (*word).into()).collect(),
                "gaunt" => vec!["haggard".into(), "lean".into()],
                _ => Vec::new(),
            },
            usages: match lemma {
                "arcane" => vec!["An arcane custom.".into()],
                "gaunt" => vec!["His face looked gaunt after the journey.".into()],
                _ => Vec::new(),
            },
        };
        let at = now_ms.saturating_sub(i as u64 * 9 * DAY_MS);
        let nth = |n: usize| books.get(n % books.len().max(1)).copied();
        let again = if i < 2 { nth(i + 1) } else { None };
        for book in [nth(i), again].into_iter().flatten() {
            kept += usize::from(model.record_word(book, new.clone(), at).is_some());
        }
    }
    kept
}
/// Adds varied card content to every seeded book for dense layout shots.
pub(crate) fn seed_masonry(model: &mut Library, now_ms: u64) -> usize {
    let books: Vec<BookId> = model.books().map(|book| book.id).collect();
    let mut kept = 0;
    for (book_index, book) in books.iter().enumerate() {
        for (index, &(lemma, pos, band, meaning)) in MASONRY_WORDS.iter().enumerate() {
            let reactive = index % 2 == 1;
            let status = STATUSES
                .get(index % STATUSES.len())
                .copied()
                .unwrap_or_default();
            let context = format!(
                "The word {lemma} appeared in a passage about change and discovery. {meaning}"
            );
            let word = NewWord {
                lemma: lemma.to_owned(),
                pos: Some(pos.to_owned()),
                band,
                form: lemma.to_owned(),
                context,
                spot: None,
                meaning: meaning.to_owned(),
                meaning_by: WRITERS.get(index % WRITERS.len()).copied().flatten(),
                by: if reactive {
                    LearnedBy::Reactive
                } else {
                    LearnedBy::Proactive
                },
                status,
                tries: if reactive { 1 + (index % 4) as u8 } else { 0 },
                first_try: reactive && index % 5 == 1,
                answers: Vec::new(),
                synonyms: Vec::new(),
                usages: Vec::new(),
            };
            let days = (book_index * 3 + index) as u64;
            let at = now_ms.saturating_sub(days.saturating_mul(DAY_MS));
            kept += usize::from(model.record_word(*book, word, at).is_some());
        }
    }
    kept
}
