//! The service over fixture packs: cards, bridges, searches, start.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mareader_dict::{Dictionaries, Pack, Pair, Query, Reply, Saved, State, WordMatch, db_file};

use crate::common::{ask, fixture, pack, russian_shelf, shelf};

fn look_up(word: &str, to: Option<&str>) -> Query {
    Query::LookUp {
        word: word.into(),
        to: to.map(Into::into),
    }
}

/// Polls until `done` holds, or fails after a few seconds.
fn wait(dicts: &mut Dictionaries, done: impl Fn(&Dictionaries) -> bool) {
    let start = Instant::now();
    while !done(dicts) {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        dicts.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn converted_packs_are_ready_at_start() {
    let (_dir, dicts) = shelf();
    assert!(dicts.attached());
    let ready: Vec<_> = dicts.ready().iter().map(|p| p.id).collect();
    assert_eq!(ready, ["mcfnlp-en-my", "wiktionary-en-fr"]);
    assert_eq!(*dicts.state(pack("jmdict-en-jp")), State::Absent);
}

#[test]
fn a_card_answers_in_the_first_other_language_without_repeats() {
    let (_dir, mut dicts) = shelf();
    let reply = ask(&mut dicts, look_up("Run", None));
    assert_eq!(
        (reply.from.as_deref(), reply.to.as_deref()),
        (Some("en"), Some("my"))
    );
    let answers: Vec<_> = reply
        .entries
        .iter()
        .map(|e| (e.pos.as_deref(), e.answer()))
        .collect();
    assert_eq!(answers, [(Some("v"), "ပြေးသည်"), (Some("n"), "ပြေးခြင်း")]);
    assert_eq!(reply.ready, 2);
}

#[test]
fn a_card_can_answer_in_a_chosen_language() {
    let (_dir, mut dicts) = shelf();
    let reply = ask(&mut dicts, look_up("light", Some("fr")));
    let answers: Vec<_> = reply.entries.iter().map(|e| e.answer()).collect();
    assert_eq!(answers, ["lumière", "clair"]);
    assert!(reply.entries.iter().all(|e| e.fit == WordMatch::Exact));
}

#[test]
fn burmese_reaches_french_through_english() {
    let (_dir, mut dicts) = shelf();
    let reply = ask(&mut dicts, look_up("အလင်း", Some("fr")));
    assert_eq!(reply.from.as_deref(), Some("my"));
    let answers: Vec<_> = reply
        .entries
        .iter()
        .map(|e| (e.answer(), e.via.as_deref()))
        .collect();
    assert_eq!(
        answers,
        [("lumière", Some("light")), ("clair", Some("light"))]
    );
}

#[test]
fn a_near_miss_is_marked_as_one() {
    let (_dir, mut dicts) = shelf();
    let reply = ask(&mut dicts, look_up("colur", Some("my")));
    assert_eq!(reply.entries.len(), 1);
    assert_eq!(reply.entries[0].word, "colour");
    assert_eq!(reply.entries[0].fit, WordMatch::Fuzzy);
}

#[test]
fn a_search_from_french_answers_with_the_headword() {
    let (_dir, mut dicts) = shelf();
    let pair = Pair {
        from: Some("fr".into()),
        to: Some("en".into()),
    };
    let query = Query::Search {
        text: "clair".into(),
        pair: Some(pair),
        pack: None,
    };
    let reply = ask(&mut dicts, query);
    assert_eq!(reply.entries.len(), 1);
    assert!(reply.entries[0].flipped);
    assert_eq!(reply.entries[0].answer(), "light");
}

#[test]
fn a_search_without_a_pair_spans_packs_or_keeps_to_one() {
    let (_dir, mut dicts) = shelf();
    let all = Query::Search {
        text: "ight".into(),
        pair: None,
        pack: None,
    };
    let reply = ask(&mut dicts, all);
    assert_eq!(reply.entries.len(), 4);
    let one = Query::Search {
        text: "ight".into(),
        pair: None,
        pack: Some("wiktionary-en-fr".into()),
    };
    let reply = ask(&mut dicts, one);
    assert!(reply.entries.iter().all(|e| e.pack == "wiktionary-en-fr"));
    assert_eq!(reply.entries.len(), 2);
    let blank = Query::Search {
        text: "  ".into(),
        pair: None,
        pack: None,
    };
    assert!(ask(&mut dicts, blank).entries.is_empty());
}

#[test]
fn asks_on_the_worker_come_back_by_ticket() {
    let (_dir, mut dicts) = shelf();
    dicts.set_inline(false);
    let ticket = dicts.ask(look_up("quick", Some("fr")));
    let start = Instant::now();
    let reply = loop {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        if let Some(r) = dicts.poll().1.pop() {
            break r;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(reply.ticket, ticket);
    assert_eq!(reply.entries[0].answer(), "rapide");
}

#[test]
fn removing_a_pack_deletes_it() {
    let (dir, mut dicts) = shelf();
    let fr = pack("wiktionary-en-fr");
    dicts.remove(fr);
    assert_eq!(*dicts.state(fr), State::Absent);
    let db = db_file(dir.path(), fr);
    let start = Instant::now();
    while db.exists() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    let reply = ask(&mut dicts, look_up("light", Some("fr")));
    assert_eq!(reply.to.as_deref(), Some("my"));
}

#[test]
fn a_whole_download_converts_and_a_partial_one_waits() {
    let dir = tempfile::tempdir().unwrap();
    let fr = pack("wiktionary-en-fr");
    let my = pack("mcfnlp-en-my");
    let part = |p: &Pack| dir.path().join(format!("{}.parquet.part", p.id));
    std::fs::copy(fixture("en-fr.parquet"), part(fr)).unwrap();
    std::fs::write(part(my), b"PAR1 and then nothing").unwrap();
    let mut dicts = Dictionaries::default();
    dicts
        .attach(dir.path().to_owned(), Arc::new(|| {}))
        .unwrap();
    assert_eq!(
        *dicts.state(my),
        State::Paused {
            got: 21,
            total: None
        }
    );
    wait(&mut dicts, |d| *d.state(fr) != State::Converting);
    assert_eq!(*dicts.state(fr), State::Ready);
    assert!(!part(fr).exists());
}

#[test]
fn a_russian_pack_answers_with_its_romanization_and_gender() {
    let (_dir, mut dicts) = russian_shelf();
    let reply = ask(&mut dicts, look_up("water", Some("ru")));
    assert_eq!(reply.to.as_deref(), Some("ru"));
    let first = reply.entries.first().expect("an answer");
    let answered = (first.answer(), first.romanization.as_deref());
    assert_eq!(answered, ("вода́", Some("vodá")));
    let sense = first.sense.as_deref().expect("a sense line");
    assert!(sense.ends_with("feminine"), "sense {sense:?}");
}

#[test]
fn a_cyrillic_word_is_read_as_russian_and_answers_english() {
    let (_dir, mut dicts) = russian_shelf();
    let reply = ask(&mut dicts, look_up("вода́", Some("en")));
    assert_eq!(
        (reply.from.as_deref(), reply.to.as_deref()),
        (Some("ru"), Some("en"))
    );
    let answers: Vec<&str> = reply.entries.iter().map(|e| e.answer()).collect();
    assert!(answers.contains(&"water"), "answers {answers:?}");
}

/// The fixture's rows are the pack's own, so these are the shapes the
/// download really holds: the stress drawn as a mark, nulls, headwords
/// with spaces and marks in them.
#[test]
fn every_field_of_the_russian_pack_lands_where_the_card_reads_it() {
    let (_dir, mut dicts) = russian_shelf();
    let words = |dicts: &mut Dictionaries, word: &str| {
        let reply = ask(dicts, look_up(word, Some("ru")));
        reply
            .entries
            .into_iter()
            .map(|e| (e.word, e.pos, e.definition, e.romanization, e.sense))
            .collect::<Vec<_>>()
    };
    let water = words(&mut dicts, "water");
    let said = water.first().expect("an answer").clone();
    assert_eq!(said.0, "water");
    assert_eq!(said.1.as_deref(), Some("noun"));
    assert!(said.2.contains('\u{301}'), "a stressed answer {:?}", said.2);
    assert_eq!(said.3.as_deref(), Some("vodá"));
    assert_eq!(said.4.as_deref(), Some("inorganic compound H₂O; feminine"));
    // A headword with a space, an apostrophe and hyphens stays one word.
    let place = words(&mut dicts, "'s-Hertogenbosch");
    assert_eq!(place.first().map(|r| r.2.as_str()), Some("Хертогенбос"));
    let spelled = words(&mut dicts, "99 percent");
    assert_eq!(spelled.len(), 1, "a spaced headword {spelled:?}");
    // A pack row may leave the romanization out; the sense still shows.
    let abandon = words(&mut dicts, "abandon");
    assert_eq!(
        abandon.first().map(|r| (r.3.as_deref(), r.4.is_some())),
        Some((None, true))
    );
    // And one may leave the sense out, as the proverbs do.
    let proverb = words(&mut dicts, "a drowning man will clutch at a straw");
    assert_eq!(
        proverb.first().map(|r| (r.1.as_deref(), r.4.as_deref())),
        Some((Some("proverb"), None))
    );
}

/// Russian writes the stress over the vowel; a reader typing the word
/// never does, and the word asked must still be the word found.
#[test]
fn an_unstressed_russian_word_finds_the_stressed_entry() {
    let (_dir, mut dicts) = russian_shelf();
    let reply = ask(&mut dicts, look_up("вода", Some("en")));
    let fits: Vec<_> = reply.entries.iter().map(|e| (e.answer(), e.fit)).collect();
    assert!(fits.iter().any(|(a, _)| *a == "water"), "{fits:?}");
    assert!(
        fits.iter().all(|(_, fit)| *fit == WordMatch::Exact),
        "typed plain, found exactly: {fits:?}"
    );
}

#[test]
fn unattached_dictionaries_answer_nothing() {
    let mut dicts = Dictionaries::default();
    assert!(!dicts.attached());
    assert!(dicts.ready().is_empty());
    let reply = ask(&mut dicts, look_up("run", None));
    assert!(reply.entries.is_empty());
    assert_eq!(reply.ready, 0);
}

#[test]
fn a_word_list_asks_each_word_in_each_language_in_order() {
    let (_dir, mut dicts) = shelf();
    let query = Query::Words {
        words: vec!["light".into(), "runs".into()],
        to: vec!["fr".into(), "xx".into(), "my".into()],
        near: true,
    };
    let reply = ask(&mut dicts, query);
    let asked: Vec<_> = (reply.found.iter())
        .map(|f| (f.word.as_str(), f.to.as_str()))
        .collect();
    let want = [
        ("light", "fr"),
        ("runs", "fr"),
        ("light", "my"),
        ("runs", "my"),
    ];
    assert_eq!(asked, want, "a language without a pack is skipped");
    let light = reply.found.first().unwrap();
    let answers: Vec<_> = light.own.iter().map(|e| e.answer()).collect();
    assert_eq!(answers, ["lumière", "clair"]);
    let runs = reply.found.get(3).unwrap();
    assert!(runs.own.is_empty(), "no row for the word itself");
    assert!(runs.near.iter().any(|e| e.word == "run"), "{:?}", runs.near);
}

#[test]
fn a_word_list_without_near_keeps_to_the_word() {
    let (_dir, mut dicts) = shelf();
    let query = Query::Words {
        words: vec!["runs".into()],
        to: vec!["my".into()],
        near: false,
    };
    let reply = ask(&mut dicts, query);
    let found = reply.found.first().unwrap();
    assert!(found.own.is_empty() && found.near.is_empty());
}

fn remember(saved: Vec<Saved>, replace: bool) -> Query {
    Query::Remember { saved, replace }
}

fn meaning(pos: &str, lang: &str, said: &str) -> Saved {
    Saved {
        word: "book".into(),
        pos: pos.into(),
        lang: lang.into(),
        meaning: said.into(),
        ..Saved::default()
    }
}

#[test]
fn ai_meanings_are_kept_on_disk_and_asked_by_word() {
    let (dir, mut dicts) = shelf();
    let noun = meaning("noun", "en", "pages bound together");
    let verb = meaning("verb", "en", "reserve a place");
    let saved = vec![noun.clone(), verb];
    let reply = ask(&mut dicts, remember(saved, false));
    assert!(reply.failed.is_none() && reply.saved.is_empty());
    assert!(dir.path().join("ai.sqlite").is_file());
    let other = meaning("noun", "en", "a list of bets");
    let saved = vec![other.clone(), noun.clone()];
    let reply = ask(&mut dicts, remember(saved, false));
    assert_eq!(reply.saved, [noun], "only the differing one stayed");
    let words = vec!["Book".to_owned()];
    let lang = "en".to_owned();
    let query = Query::Remembered { words, lang };
    let reply = ask(&mut dicts, query.clone());
    let mut said: Vec<&str> = reply.saved.iter().map(|s| s.meaning.as_str()).collect();
    said.sort_unstable();
    assert_eq!(said, ["pages bound together", "reserve a place"]);
    ask(&mut dicts, remember(vec![other], true));
    let reply = ask(&mut dicts, query);
    let nouns = reply.saved.iter().filter(|s| s.pos == "noun");
    let said: Vec<&str> = nouns.map(|s| s.meaning.as_str()).collect();
    assert_eq!(said, ["a list of bets"], "replaced on asking");
    let japanese = Query::Remembered {
        words: vec!["book".into()],
        lang: "ja".into(),
    };
    assert!(ask(&mut dicts, japanese).saved.is_empty());
}

fn run(lang: &str, said: &str) -> Saved {
    let word = "run".to_owned();
    Saved {
        word,
        ..meaning("verb", lang, said)
    }
}

#[test]
fn a_card_shows_ai_meanings_after_the_packs_and_an_english_one_alone() {
    let (_dir, mut dicts) = shelf();
    let saved = vec![run("my", "ပြေး"), run("en", "move fast on foot")];
    ask(&mut dicts, remember(saved, false));
    let reply = ask(&mut dicts, look_up("Run", None));
    let packs: Vec<&str> = reply.entries.iter().map(|e| e.pack).collect();
    let my = "mcfnlp-en-my";
    assert_eq!(packs, [my, my, mareader_dict::AI_PACK]);
    assert!(reply.saved.is_empty(), "no other language offered");
    assert_eq!(dicts.ai_languages(), ["en", "my"]);
    let reply = ask(&mut dicts, look_up("run", Some("en")));
    let said: Vec<&str> = reply.entries.iter().map(|e| e.answer()).collect();
    assert_eq!(said, ["move fast on foot"]);
    assert_eq!(reply.to.as_deref(), Some("en"));
    let ai = reply.entries[0].ai.as_deref();
    assert_eq!(ai.map(|s| s.pos.as_str()), Some("verb"));
}

#[test]
fn a_language_only_the_ai_dictionary_keeps_is_asked_like_a_packs() {
    let (dir, mut dicts) = shelf();
    ask(&mut dicts, remember(vec![run("ru", "бежать")], false));
    assert_eq!(dicts.ai_languages(), ["ru"]);
    let reply = ask(&mut dicts, look_up("run", Some("ru")));
    let said: Vec<&str> = reply.entries.iter().map(|e| e.answer()).collect();
    assert_eq!(said, ["бежать"]);
    assert_eq!(reply.ready, 3, "the AI dictionary counts");
    let mut again = Dictionaries::default();
    let attached = again.attach(dir.path().to_owned(), Arc::new(|| {}));
    attached.unwrap();
    assert_eq!(again.ai_languages(), ["ru"], "read at start");
    let reply = ask(&mut dicts, look_up("walk", Some("ru")));
    assert_eq!(reply.to.as_deref(), Some("ru"), "kept, with no entry");
    assert!(reply.entries.is_empty());
    let reply = ask(&mut dicts, look_up("walk", Some("de")));
    assert_eq!(reply.to.as_deref(), Some("my"), "a language none has");
}

#[test]
fn a_word_list_reads_the_ai_dictionary_after_the_packs() {
    let (_dir, mut dicts) = shelf();
    let saved = vec![run("my", "ပြေး"), run("ru", "бежать")];
    ask(&mut dicts, remember(saved, false));
    let to = vec!["my".to_owned(), "ru".to_owned(), "de".to_owned()];
    let query = Query::Words {
        words: vec!["run".into()],
        to,
        near: false,
    };
    let reply = ask(&mut dicts, query);
    let langs: Vec<&str> = reply.found.iter().map(|f| f.to.as_str()).collect();
    assert_eq!(langs, ["my", "ru"], "no German anywhere");
    let packs: Vec<&str> = reply.found[0].own.iter().map(|e| e.pack).collect();
    let my = "mcfnlp-en-my";
    assert_eq!(packs, [my, my, mareader_dict::AI_PACK]);
    let ru: Vec<&str> = reply.found[1].own.iter().map(|e| e.answer()).collect();
    assert_eq!(ru, ["бежать"]);
}

#[test]
fn ai_rows_lead_only_when_asked() {
    let (_dir, mut dicts) = shelf();
    ask(&mut dicts, remember(vec![run("my", "ပြေး")], false));
    let first = |r: &Reply| r.entries.first().map(|e| e.ai.is_some());
    let card = ask(&mut dicts, look_up("run", Some("my")));
    assert_eq!(first(&card), Some(false), "the packs' rows lead");
    dicts.set_ai_first(true);
    let card = ask(&mut dicts, look_up("run", Some("my")));
    assert_eq!(first(&card), Some(true), "the AI dictionary's lead");
    let words = Query::Words {
        words: vec!["run".into()],
        to: vec!["my".into()],
        near: false,
    };
    let list = ask(&mut dicts, words);
    let own = list.found.first().and_then(|f| f.own.first());
    assert!(own.is_some_and(|e| e.ai.is_some()), "in a word list too");
}

fn search(text: &str, pair: Option<Pair>, pack: Option<&str>) -> Query {
    Query::Search {
        text: text.into(),
        pair,
        pack: pack.map(Into::into),
    }
}

#[test]
fn a_search_reads_the_ai_dictionary_after_the_packs() {
    let (_dir, mut dicts) = shelf();
    let saved = vec![run("my", "ပြေး"), run("ru", "бежать")];
    ask(&mut dicts, remember(saved, false));
    let all = ask(&mut dicts, search("run", None, None));
    assert_eq!(all.entries.iter().filter(|e| e.ai.is_some()).count(), 2);
    let ai = mareader_dict::AI_PACK;
    let only = ask(&mut dicts, search("ru", None, Some(ai)));
    assert_eq!(only.entries.len(), 2);
    assert!(only.entries.iter().all(|e| e.pack == ai));
    let to = Pair {
        from: None,
        to: Some("ru".into()),
    };
    let ru = ask(&mut dicts, search("run", Some(to), None));
    let said: Vec<&str> = ru.entries.iter().map(|e| e.answer()).collect();
    assert_eq!(said, ["бежать"], "an AI-only language pairs with English");
    let back = Pair {
        from: Some("ru".into()),
        to: Some("en".into()),
    };
    let back = ask(&mut dicts, search("бежать", Some(back), None));
    assert_eq!(back.entries.first().map(|e| e.answer()), Some("run"));
}

/// The AI meanings among `reply`'s rows.
fn ai_said(reply: &Reply) -> Vec<&str> {
    let ai = reply.entries.iter().filter(|e| e.ai.is_some());
    ai.map(|e| e.answer()).collect()
}

#[test]
fn a_search_in_a_language_reads_its_ai_rows_too() {
    let (_dir, mut dicts) = shelf();
    let saved = vec![run("my", "ပြေး"), run("ru", "бежать")];
    ask(&mut dicts, remember(saved, false));
    let my = ask(&mut dicts, search("run", None, Some("mcfnlp-en-my")));
    assert_eq!(ai_said(&my), ["ပြေး"], "the pack's language, extended");
    let pack_rows = my.entries.iter().any(|e| e.ai.is_none());
    assert!(pack_rows, "and the pack's rows");
    let fr = ask(&mut dicts, search("run", None, Some("wiktionary-en-fr")));
    assert!(ai_said(&fr).is_empty(), "no AI meaning in French");
    let to_my = Pair {
        from: None,
        to: Some("my".into()),
    };
    let pair = ask(&mut dicts, search("run", Some(to_my), None));
    assert_eq!(ai_said(&pair), ["ပြေး"], "a pair into Burmese, extended");
    assert!(pair.entries.iter().any(|e| e.ai.is_none()));
}
